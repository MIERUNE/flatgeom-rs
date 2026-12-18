use alloc::vec::Vec;
use core::ops::Range;

use super::{
    Coord, Coord2d, MultiPolygonView, OffsetError,
    line_string::{LineStringRef, LineStringView},
    offsets::{offsets_with_capacity, rebase_offsets, validate_offsets, validate_view},
};

#[cfg(feature = "serde")]
use super::offsets::{OffsetLengths, offsets_from_lengths};

/// Computer-friendly MultiLineString
#[derive(Debug, Clone, PartialEq)]
pub struct MultiLineString<T: Coord> {
    /// All coordinates of all LineStrings
    ///
    /// e.g. `[x0, y0, z0, x1, y1, z1, ...]`
    coords: Vec<T>,

    /// A sequence of offsets into coords from which each LineString starts.
    ///
    /// The first offset is always 0, and the last offset is always coords.len().
    line_offsets: Vec<u32>,
}

pub type MultiLineString2<C = f64> = MultiLineString<[C; 2]>;
pub type MultiLineString3<C = f64> = MultiLineString<[C; 3]>;

/// Read-only borrowed view of a MultiLineString.
#[derive(Debug, Clone, Copy)]
pub struct MultiLineStringView<'a, T: Coord> {
    coords: &'a [T],
    line_offsets: &'a [u32],
}

// Compare only the selected geometry, independent of its position in the parent.
impl<T: Coord> PartialEq for MultiLineStringView<'_, T> {
    fn eq(&self, other: &Self) -> bool {
        self.line_lengths().eq(other.line_lengths()) && self.coords() == other.coords()
    }
}

pub type MultiLineStringView2<'a, C = f64> = MultiLineStringView<'a, [C; 2]>;
pub type MultiLineStringView3<'a, C = f64> = MultiLineStringView<'a, [C; 3]>;

/// Read-only abstraction over [`MultiLineString`] and [`MultiLineStringView`].
pub trait MultiLineStringRef<T: Coord> {
    super::bounds::bounds_methods!(self, self.coords());

    /// Full parent buffer, indexed by absolute offsets. Use `coords()` for just this geometry.
    fn coord_buffer(&self) -> &[T];
    fn line_offsets(&self) -> &[u32];

    /// Range of the selected coordinates in `coord_buffer()`, in vertex units.
    fn coord_range(&self) -> Range<usize> {
        super::offsets::coord_range(self.line_offsets())
    }

    /// One range into `coord_buffer()` per line, including empty lines.
    fn line_ranges(
        &self,
    ) -> impl DoubleEndedIterator<Item = Range<usize>> + ExactSizeIterator + Clone + '_ {
        super::offsets::ranges(self.line_offsets())
    }

    /// Coordinate slice covered by the selected offsets.
    fn coords(&self) -> &[T] {
        &self.coord_buffer()[self.coord_range()]
    }
    /// Borrows each line as a slice, including empty lines.
    fn iter_paths<'a>(&'a self) -> impl ExactSizeIterator<Item = &'a [T]> + 'a
    where
        T: 'a,
    {
        let coords = self.coord_buffer();
        self.line_ranges().map(move |range| &coords[range])
    }

    /// Groups consecutive 2D rings into polygons. The first ring sets the
    /// exterior winding. Each ring with that winding starts another polygon,
    /// and opposite-winding rings are holes in the preceding polygon.
    ///
    /// Reuses `polygon_offsets` and borrows the original coordinates and line
    /// offsets. The input must already be in exterior-then-holes order.
    /// This checks winding only, with no containment test or reordering.
    ///
    /// Returns `None` and clears `polygon_offsets` if any signed area is zero
    /// or non-finite, or the ring count exceeds `u32::MAX`. An empty input
    /// produces an empty view with one boundary at zero.
    fn group_rings_by_winding<'a>(
        &'a self,
        polygon_offsets: &'a mut Vec<u32>,
    ) -> Option<MultiPolygonView<'a, T>>
    where
        T: Coord2d,
    {
        polygon_offsets.clear();
        let count = u32::try_from(self.len()).ok()?;
        let mut exterior = None;
        for (i, ring) in self.iter().enumerate() {
            let area = ring.signed_ring_area();
            if area == 0.0 || !area.is_finite() {
                polygon_offsets.clear();
                return None;
            }
            let ccw = area > 0.0;
            if *exterior.get_or_insert(ccw) == ccw {
                polygon_offsets.push(i as u32);
            }
        }
        polygon_offsets.push(count);
        Some(MultiPolygonView::from_raw_unchecked(
            self.coord_buffer(),
            self.line_offsets(),
            polygon_offsets,
        ))
    }

    /// Transforms only this view's coordinates, reusing both output buffers.
    /// Absolute offsets in a parent buffer become zero-based in the result.
    ///
    /// ```
    /// use flatgeom::{MultiLineString, MultiLineStringRef, MultiLineStringView};
    /// let coords = [[0, 0], [1, 1], [9, 9], [5, 5], [6, 6]];
    /// let offsets = [0, 2, 3, 5];
    /// let feature = MultiLineStringView::try_from_raw(&coords, &offsets[2..=3])?;
    /// let mut out = MultiLineString::new();
    /// feature.transform_into(&mut out, |[x, y]| [x * 2, y * 2]);
    /// assert_eq!(out.coords(), &[[10, 10], [12, 12]]);
    /// assert_eq!(out.line_offsets(), &[0, 2]);
    /// # Ok::<(), flatgeom::OffsetError>(())
    /// ```
    fn transform_into<U: Coord>(&self, out: &mut MultiLineString<U>, f: impl FnMut(&T) -> U) {
        out.clear();
        self.extend_transformed(out, f);
    }

    /// Append the selected lines, including empty lines, after mapping each vertex.
    /// Panics before mapping if the resulting coordinate count would exceed `u32::MAX`.
    ///
    /// ```
    /// use flatgeom::{MultiLineString, MultiLineStringRef, MultiLineStringView};
    ///
    /// let coords = [[-1, -1], [1, 2], [3, 4]];
    /// let paths = MultiLineStringView::from_raw(&coords, &[1, 1, 3]);
    /// let mut out = MultiLineString::new();
    /// out.push_line_string([[0., 0.]]);
    /// paths.extend_transformed(&mut out, |&[x, y]| [x as f64, y as f64]);
    /// assert_eq!(out.line_offsets(), &[0, 1, 1, 3]);
    /// assert_eq!(out.coords(), &[[0., 0.], [1., 2.], [3., 4.]]);
    /// ```
    fn extend_transformed<U: Coord>(&self, out: &mut MultiLineString<U>, f: impl FnMut(&T) -> U) {
        let lines = super::offsets::appended_ends(&mut out.line_offsets, self.line_offsets());
        super::offsets::extend_coords(&mut out.coords, self.coords(), f);
        out.line_offsets.extend(lines);
    }

    /// Returns line vertex counts, derived as deltas of consecutive line offsets.
    fn line_lengths(&self) -> impl Clone + ExactSizeIterator<Item = u32> + '_ {
        self.line_offsets()
            .windows(2)
            .map(|window| window[1] - window[0])
    }
    fn len(&self) -> usize {
        self.line_offsets().len().saturating_sub(1)
    }
    fn is_empty(&self) -> bool {
        self.len() == 0
    }
    fn iter<'a>(&'a self) -> Iter<'a, T>
    where
        T: 'a,
    {
        Iter {
            coords: self.coord_buffer(),
            offsets: self.line_offsets(),
            pos: 0,
            end: self.len(),
        }
    }
    /// Borrow a range of parts in constant time, keeping absolute offsets.
    /// Returns `None` for a reversed or out-of-bounds range. An empty range
    /// retains its boundary. The source must have valid offsets.
    fn slice(&self, range: Range<usize>) -> Option<MultiLineStringView<'_, T>> {
        if range.start > range.end || range.end > self.len() {
            return None;
        }
        let offsets = self.line_offsets().get(range.start..=range.end)?;
        Some(MultiLineStringView::from_raw_unchecked(
            self.coord_buffer(),
            offsets,
        ))
    }

    /// Iterate over a half-open range of parts.
    ///
    /// # Panics
    /// Panics for a reversed range or an end beyond `len()`.
    fn iter_range<'a>(&'a self, range: Range<usize>) -> Iter<'a, T>
    where
        T: 'a,
    {
        assert!(
            range.start <= range.end && range.end <= self.len(),
            "invalid geometry range"
        );
        Iter {
            coords: self.coord_buffer(),
            offsets: self.line_offsets(),
            pos: range.start,
            end: range.end,
        }
    }
    fn get(&self, index: usize) -> Option<LineStringView<'_, T>> {
        let offsets = self.line_offsets();
        if index >= self.len() {
            return None;
        }
        Some(LineStringView::from_raw(
            &self.coord_buffer()[offsets[index] as usize..offsets[index + 1] as usize],
        ))
    }
}

impl<T: Coord> MultiLineStringRef<T> for MultiLineString<T> {
    fn coord_buffer(&self) -> &[T] {
        &self.coords
    }
    fn line_offsets(&self) -> &[u32] {
        &self.line_offsets
    }
}

impl<T: Coord> MultiLineStringRef<T> for MultiLineStringView<'_, T> {
    fn coord_buffer(&self) -> &[T] {
        self.coords
    }
    fn line_offsets(&self) -> &[u32] {
        self.line_offsets
    }
}

impl<T: Coord, R: MultiLineStringRef<T> + ?Sized> MultiLineStringRef<T> for &R {
    fn coord_buffer(&self) -> &[T] {
        (**self).coord_buffer()
    }
    fn line_offsets(&self) -> &[u32] {
        (**self).line_offsets()
    }
}

#[cfg(feature = "serde")]
impl<T> serde::Serialize for MultiLineString<T>
where
    T: Coord + serde::Serialize,
{
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serialize_multi_line_string(self, serializer)
    }
}

#[cfg(feature = "serde")]
impl<T> serde::Serialize for MultiLineStringView<'_, T>
where
    T: Coord + serde::Serialize,
{
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serialize_multi_line_string(self, serializer)
    }
}

#[cfg(feature = "serde")]
impl<'de, T> serde::Deserialize<'de> for MultiLineString<T>
where
    T: Coord + serde::Deserialize<'de>,
{
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(serde::Deserialize)]
        struct MultiLineStringSerde<T> {
            coords: Vec<T>,
            topology: Vec<u32>,
        }

        let value = MultiLineStringSerde::deserialize(deserializer)?;
        let line_offsets =
            offsets_from_lengths::<D::Error>(&value.topology, value.coords.len(), "topology")?;
        Ok(MultiLineString::from_raw_unchecked(
            value.coords,
            line_offsets,
        ))
    }
}

#[cfg(feature = "serde")]
fn serialize_multi_line_string<T, M, S>(
    multi_line_string: &M,
    serializer: S,
) -> Result<S::Ok, S::Error>
where
    T: Coord + serde::Serialize,
    M: MultiLineStringRef<T> + ?Sized,
    S: serde::Serializer,
{
    use serde::ser::SerializeStruct;

    let mut s = serializer.serialize_struct("MultiLineString", 2)?;
    s.serialize_field("coords", multi_line_string.coords())?;
    s.serialize_field("topology", &OffsetLengths(multi_line_string.line_lengths()))?;
    s.end()
}

impl<'a, T: Coord> MultiLineStringView<'a, T> {
    /// Iterate a complete coordinate buffer with optional single-path offsets.
    /// Empty offsets mean one path for nonempty coordinates and no paths otherwise.
    /// Explicit offsets must span the whole buffer. Repeated boundaries preserve empty paths.
    ///
    /// ```
    /// use flatgeom::MultiLineStringView;
    /// let points = [[1, 2], [3, 4]];
    /// let mut paths = MultiLineStringView::try_iter_compact_paths(&points, &[])?;
    /// assert_eq!(paths.next(), Some(&points[..]));
    /// assert_eq!(paths.next(), None);
    /// # Ok::<(), flatgeom::OffsetError>(())
    /// ```
    pub fn try_iter_compact_paths(
        coords: &'a [T],
        offsets: &'a [u32],
    ) -> Result<impl ExactSizeIterator<Item = &'a [T]> + 'a, OffsetError> {
        Ok(super::CompactPathsView::try_from_raw(coords, offsets)?.iter())
    }

    #[deprecated(since = "0.2.0", note = "renamed to `try_iter_compact_paths`")]
    pub fn try_compact_paths(
        coords: &'a [T],
        offsets: &'a [u32],
    ) -> Result<impl ExactSizeIterator<Item = &'a [T]> + 'a, OffsetError> {
        Self::try_iter_compact_paths(coords, offsets)
    }

    /// Checks non-decreasing absolute offsets within the parent buffers.
    /// Equal adjacent offsets represent empty parts. No data is copied.
    pub fn try_from_raw(coords: &'a [T], line_offsets: &'a [u32]) -> Result<Self, OffsetError> {
        validate_view(coords.len(), line_offsets, "line_offsets")?;
        Ok(Self::from_raw_unchecked(coords, line_offsets))
    }

    /// Borrow a view with absolute offsets into the parent buffers.
    ///
    /// # Panics
    /// Panics on invalid offsets. Use [`Self::try_from_raw`] for untrusted input.
    pub fn from_raw(coords: &'a [T], line_offsets: &'a [u32]) -> Self {
        Self::try_from_raw(coords, line_offsets).unwrap_or_else(|e| panic!("{e}"))
    }

    /// Borrows raw buffers without checking their offsets.
    pub const fn from_raw_unchecked(coords: &'a [T], line_offsets: &'a [u32]) -> Self {
        Self {
            coords,
            line_offsets,
        }
    }

    /// Materializes a self-contained owned `MultiLineString` (rebases
    /// line_offsets to 0-based and copies just this multi's coords).
    pub fn to_owned(&self) -> MultiLineString<T> {
        let (coords, line_offsets) = rebase_offsets(self.coords, self.line_offsets);
        MultiLineString::from_raw_unchecked(coords, line_offsets)
    }
}

impl<T: Coord> Default for MultiLineString<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: Coord> MultiLineString<T> {
    /// Creates an empty MultiLineString.
    pub fn new() -> Self {
        Self::with_capacity(0, 0)
    }

    /// Creates an empty MultiLineString with space for `coords` coordinates
    /// across `lines` lines. Empty lines count towards `lines`.
    pub fn with_capacity(coords: usize, lines: usize) -> Self {
        Self {
            coords: Vec::with_capacity(coords),
            line_offsets: offsets_with_capacity(lines),
        }
    }

    /// Reserves space for additional coordinates and lines.
    pub fn reserve(&mut self, additional_coords: usize, additional_lines: usize) {
        self.coords.reserve(additional_coords);
        self.line_offsets.reserve(additional_lines);
    }

    /// Takes ownership of the buffers. Panics if the offsets are invalid.
    /// See [`Self::try_from_raw`] for a fallible alternative.
    pub fn from_raw(coords: Vec<T>, line_offsets: Vec<u32>) -> Self {
        Self::try_from_raw(coords, line_offsets).unwrap_or_else(|e| panic!("{e}"))
    }

    /// Returns `(coords, line_offsets)` without copying the buffers.
    pub fn into_raw(self) -> (Vec<T>, Vec<u32>) {
        (self.coords, self.line_offsets)
    }

    /// Borrows all coordinates for in-place editing, keeping line offsets fixed.
    pub fn coords_mut(&mut self) -> &mut [T] {
        &mut self.coords
    }

    /// Takes ownership of the buffers after checking that offsets start at zero,
    /// never decrease and cover the entire corresponding buffer.
    pub fn try_from_raw(coords: Vec<T>, line_offsets: Vec<u32>) -> Result<Self, OffsetError> {
        validate_offsets(coords.len(), &line_offsets, "line_offsets")?;
        Ok(Self::from_raw_unchecked(coords, line_offsets))
    }

    pub fn from_raw_unchecked(coords: Vec<T>, line_offsets: Vec<u32>) -> Self {
        Self {
            coords,
            line_offsets,
        }
    }

    /// Removes all linestrings.
    pub fn clear(&mut self) {
        self.coords.clear();
        self.line_offsets.clear();
        self.line_offsets.push(0);
    }

    /// Add a linestring to the MultiLineString.
    /// Panics if the coordinate offset would exceed `u32::MAX`.
    pub fn push_line_string<I: IntoIterator<Item = T>>(&mut self, iter: I) {
        let head = self.coords.len();
        super::offsets::extend_guarded(&mut self.coords, iter);
        super::offsets::finish_part(&mut self.coords, &mut self.line_offsets, head);
    }

    /// Create a new MultiLineString by applying the given transformation to all coordinates.
    pub fn transform<T2: Coord>(&self, f: impl FnMut(&T) -> T2) -> MultiLineString<T2> {
        let mut out = MultiLineString::new();
        self.transform_into(&mut out, f);
        out
    }

    /// Reuses both buffers in `out`. See [`MultiLineStringRef::transform_into`].
    pub fn transform_into<U: Coord>(&self, out: &mut MultiLineString<U>, f: impl FnMut(&T) -> U) {
        MultiLineStringRef::transform_into(self, out, f);
    }

    /// Applies the given transformation to all coordinates in the MultiLineString.
    pub fn transform_in_place(&mut self, mut f: impl FnMut(&T) -> T) {
        self.coords.iter_mut().for_each(|c| {
            *c = f(c);
        });
    }
}

impl<'a, T: Coord> IntoIterator for &'a MultiLineString<T> {
    type Item = LineStringView<'a, T>;
    type IntoIter = Iter<'a, T>;

    fn into_iter(self) -> Self::IntoIter {
        <MultiLineString<T> as MultiLineStringRef<T>>::iter(self)
    }
}

impl<'a, T: Coord> IntoIterator for &MultiLineStringView<'a, T> {
    type Item = LineStringView<'a, T>;
    type IntoIter = Iter<'a, T>;

    fn into_iter(self) -> Self::IntoIter {
        Iter {
            coords: self.coords,
            offsets: self.line_offsets,
            pos: 0,
            end: self.line_offsets.len().saturating_sub(1),
        }
    }
}

pub struct Iter<'a, T: Coord> {
    coords: &'a [T],
    offsets: &'a [u32],
    pos: usize,
    end: usize,
}

impl<'a, T: Coord> Iterator for Iter<'a, T> {
    type Item = LineStringView<'a, T>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.pos < self.end {
            let start = self.offsets[self.pos] as usize;
            let end = self.offsets[self.pos + 1] as usize;
            self.pos += 1;
            Some(LineStringView::from_raw(&self.coords[start..end]))
        } else {
            None
        }
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let n = self.end.saturating_sub(self.pos);
        (n, Some(n))
    }
}

impl<'a, T: Coord> ExactSizeIterator for Iter<'a, T> {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::line_string::LineStringRef;
    use alloc::vec;
    use alloc::vec::Vec;

    #[test]
    fn test_mline_basic() {
        let mut mline = MultiLineString2::from_raw(
            (0..7)
                .map(|v| [(v * 2) as f64, (v * 2 + 1) as f64])
                .collect::<Vec<_>>(),
            vec![0, 3, 5, 7],
        );
        assert_eq!(mline.len(), 3);
        assert_eq!(mline.iter().count(), 3);
        for (i, line) in mline.iter().enumerate() {
            match i {
                0 => assert_eq!(line.coords(), &[[0., 1.], [2., 3.], [4., 5.]]),
                1 => assert_eq!(line.coords(), &[[6., 7.], [8., 9.]]),
                2 => assert_eq!(line.coords(), &[[10., 11.], [12., 13.]]),
                _ => unreachable!(),
            }
        }
        mline.clear();
        assert_eq!(mline.len(), 0);
    }

    #[test]
    fn test_mline_one_linestring() {
        let mline = MultiLineString2::from_raw_unchecked(vec![[1., 2.], [3., 4.]], vec![0, 2]);
        assert_eq!(mline.len(), 1);
        assert!(!mline.is_empty());
        for (i, _line) in mline.iter().enumerate() {
            match i {
                0 => assert_eq!(_line.coords(), &[[1., 2.], [3., 4.]]),
                _ => unreachable!(),
            }
        }
    }

    #[test]
    fn test_mline_empty() {
        let mline = MultiLineString2::<f64>::new();
        assert_eq!(mline.len(), 0);
        assert!(mline.is_empty());
        assert_eq!(mline.iter().count(), 0);
    }

    #[test]
    fn test_mline_add_linestring() {
        let mut mline = MultiLineString2::new();
        assert_eq!(mline.len(), 0);

        mline.push_line_string(vec![[0., 0.], [1., 1.], [2., 2.]]);
        assert_eq!(mline.len(), 1);

        mline.push_line_string(vec![[3., 3.], [4., 4.], [5., 5.]]);
        assert_eq!(mline.len(), 2);

        mline.push_line_string(vec![[6., 6.], [7., 7.], [8., 8.], [9., 9.]]);
        assert_eq!(mline.len(), 3);

        mline.push_line_string(vec![[1., 1.], [2., 2.], [3., 3.], [4., 4.]]);
        assert_eq!(mline.len(), 4);

        for (i, line) in mline.iter().enumerate() {
            match i {
                0 => assert_eq!(line.coords(), &[[0., 0.], [1., 1.], [2., 2.]]),
                1 => assert_eq!(line.coords(), &[[3., 3.], [4., 4.], [5., 5.]]),
                2 => assert_eq!(line.coords(), &[[6., 6.], [7., 7.], [8., 8.], [9., 9.]]),
                3 => assert_eq!(line.coords(), &[[1., 1.], [2., 2.], [3., 3.], [4., 4.]]),
                _ => unreachable!(),
            }
        }

        for (i, line) in mline.iter_range(1..3).enumerate() {
            match i {
                0 => assert_eq!(line.coords(), &[[3., 3.], [4., 4.], [5., 5.]]),
                1 => assert_eq!(line.coords(), &[[6., 6.], [7., 7.], [8., 8.], [9., 9.]]),
                _ => unreachable!(),
            }
        }
    }

    #[test]
    fn test_transform() {
        {
            let mut mlines: MultiLineString2 = MultiLineString2::new();
            mlines.push_line_string([[0., 0.], [5., 0.], [5., 5.], [0., 5.]]);
            let new_mlines = mlines.transform(|[x, y]| [x + 2., y + 1.]);
            assert_eq!(
                new_mlines.iter().next().unwrap().coords(),
                [[2., 1.], [7., 1.], [7., 6.], [2., 6.]]
            );
        }

        {
            let mut mlines = MultiLineString2::new();
            mlines.push_line_string([[0., 0.], [5., 0.], [5., 5.], [0., 5.]]);
            mlines.transform_in_place(|[x, y]| [x + 2., y + 1.]);
            assert_eq!(
                mlines.iter().next().unwrap().coords(),
                [[2., 1.], [7., 1.], [7., 6.], [2., 6.]]
            );
        }
    }

    #[test]
    #[should_panic]
    fn test_mline_invalid_line_offsets_1() {
        let coords: Vec<[f64; 2]> = (0..=2).map(|i| [i as f64, i as f64]).collect();
        let line_offsets: Vec<u32> = vec![0, 99]; // out of `coords` range
        let _polygon: MultiLineString2<f64> = MultiLineString2::from_raw(coords, line_offsets);
    }

    #[test]
    #[should_panic]
    fn test_mline_invalid_line_offsets_2() {
        let coords: Vec<[f64; 2]> = vec![];
        let line_offsets: Vec<u32> = vec![]; // missing sentinel
        let _polygon: MultiLineString2<f64> = MultiLineString2::from_raw(coords, line_offsets);
    }
}
