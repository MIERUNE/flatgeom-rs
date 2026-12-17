use alloc::vec::Vec;
use core::ops::Range;

use super::{
    Coord, OffsetError,
    offsets::{extend_ring_dedup_closing, offsets_with_capacity, validate_offsets, validate_view},
    polygon::{Polygon, PolygonRef, PolygonView},
};

#[cfg(feature = "serde")]
use super::offsets::offsets_from_lengths;

#[cfg(feature = "serde-bytes")]
pub mod bytes;

/// Computer-friendly MultiPolygon
#[derive(Debug, Clone, PartialEq)]
pub struct MultiPolygon<T: Coord> {
    /// All coordinates of all polygons
    ///
    /// e.g. `[x0, y0, z0, x1, y1, z1, ...]`
    coords: Vec<T>,

    /// A sequence of offsets into coords from which each ring starts.
    ///
    /// The first offset is always 0, and the last offset is always coords.len().
    ring_offsets: Vec<u32>,

    /// A sequence of offsets into ring_offsets from which each polygon starts.
    ///
    /// The first offset is always 0, and the last offset is always the ring count.
    polygon_offsets: Vec<u32>,
}

pub type MultiPolygon2<C = f64> = MultiPolygon<[C; 2]>;
pub type MultiPolygon3<C = f64> = MultiPolygon<[C; 3]>;

/// Read-only borrowed view of a MultiPolygon.
#[derive(Debug, Clone, Copy)]
pub struct MultiPolygonView<'a, T: Coord> {
    coords: &'a [T],
    ring_offsets: &'a [u32],
    polygon_offsets: &'a [u32],
}

// Compare only the selected geometry, independent of its position in the parent.
impl<T: Coord> PartialEq for MultiPolygonView<'_, T> {
    fn eq(&self, other: &Self) -> bool {
        self.polygon_ring_counts().eq(other.polygon_ring_counts())
            && self.ring_lengths().eq(other.ring_lengths())
            && self.coords() == other.coords()
    }
}

pub type MultiPolygonView2<'a, C = f64> = MultiPolygonView<'a, [C; 2]>;
pub type MultiPolygonView3<'a, C = f64> = MultiPolygonView<'a, [C; 3]>;

fn selected_ring_offsets<'a>(rings: &'a [u32], polygons: &[u32]) -> &'a [u32] {
    match (polygons.first(), polygons.last()) {
        (Some(&first), Some(&last)) => rings
            .get(first as usize..=last as usize)
            .unwrap_or_default(),
        _ => &[],
    }
}

/// Read-only abstraction over [`MultiPolygon`] and [`MultiPolygonView`].
pub trait MultiPolygonRef<T: Coord> {
    super::bounds::bounds_methods!(self, self.coords());

    /// Replace the output with transformed coordinates, reusing its buffers.
    fn transform_into<U: Coord>(&self, out: &mut MultiPolygon<U>, f: impl FnMut(&T) -> U) {
        out.clear();
        self.extend_transformed(out, f);
    }

    /// Append the selected polygons, mapping each stored coordinate once.
    /// Empty polygons, holes and explicit closing vertices are preserved.
    /// Panics before mapping if the coordinate or ring count would exceed `u32::MAX`.
    fn extend_transformed<U: Coord>(&self, out: &mut MultiPolygon<U>, f: impl FnMut(&T) -> U) {
        let polygons = self.polygon_offsets();
        if polygons.len() <= 1 {
            return;
        }
        let rings = selected_ring_offsets(self.ring_offsets(), polygons);
        let ring_ends = super::offsets::appended_ends(&mut out.ring_offsets, rings);
        let polygon_ends = super::offsets::appended_ends(&mut out.polygon_offsets, polygons);
        super::offsets::extend_coords(&mut out.coords, self.coords(), f);
        out.ring_offsets.extend(ring_ends);
        out.polygon_offsets.extend(polygon_ends);
    }

    /// Full parent buffer, indexed by absolute offsets. Use `coords()` for just this geometry.
    fn coord_buffer(&self) -> &[T];
    /// All ring offsets in the parent. Use `ring_ranges()` for the selected rings.
    fn ring_offsets(&self) -> &[u32];
    fn polygon_offsets(&self) -> &[u32];

    /// Range of the selected polygons in `coord_buffer()`, in vertex units.
    fn coord_range(&self) -> Range<usize> {
        super::offsets::coord_range(selected_ring_offsets(
            self.ring_offsets(),
            self.polygon_offsets(),
        ))
    }

    /// Ranges into `coord_buffer()` for all rings of the selected polygons, in order.
    /// An empty ring yields an empty range. An empty polygon yields no ranges.
    fn ring_ranges(
        &self,
    ) -> impl DoubleEndedIterator<Item = Range<usize>> + ExactSizeIterator + Clone + '_ {
        super::offsets::ranges(selected_ring_offsets(
            self.ring_offsets(),
            self.polygon_offsets(),
        ))
    }

    /// Coordinate slice covered by the selected offsets.
    fn coords(&self) -> &[T] {
        &self.coord_buffer()[self.coord_range()]
    }
    /// Returns per-polygon ring counts, derived as deltas of consecutive polygon offsets.
    fn polygon_ring_counts(&self) -> impl Clone + ExactSizeIterator<Item = u32> + '_ {
        self.polygon_offsets()
            .windows(2)
            .map(|window| window[1] - window[0])
    }
    /// Returns ring vertex counts for this multipolygon, derived as deltas of ring offsets.
    fn ring_lengths(&self) -> impl Clone + ExactSizeIterator<Item = u32> + '_ {
        selected_ring_offsets(self.ring_offsets(), self.polygon_offsets())
            .windows(2)
            .map(|window| window[1] - window[0])
    }
    fn len(&self) -> usize {
        self.polygon_offsets().len().saturating_sub(1)
    }
    fn is_empty(&self) -> bool {
        self.len() == 0
    }
    fn iter<'a>(&'a self) -> Iter<'a, T>
    where
        T: 'a,
    {
        let r_prev = self.polygon_offsets().first().copied().unwrap_or(0);
        Iter {
            coords: self.coord_buffer(),
            ring_offsets: self.ring_offsets(),
            polygon_offsets: self.polygon_offsets(),
            pos: 0,
            end: self.len(),
            r_prev,
        }
    }
    /// Borrow a range of parts in constant time, keeping absolute offsets.
    /// Returns `None` for a reversed or out-of-bounds range. An empty range
    /// retains its boundary. The source must have valid offsets.
    fn slice(&self, range: Range<usize>) -> Option<MultiPolygonView<'_, T>> {
        if range.start > range.end || range.end > self.len() {
            return None;
        }
        let offsets = self.polygon_offsets().get(range.start..=range.end)?;
        Some(MultiPolygonView::from_raw_unchecked(
            self.coord_buffer(),
            self.ring_offsets(),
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
        let r_prev = self
            .polygon_offsets()
            .get(range.start)
            .copied()
            .unwrap_or(0);
        Iter {
            coords: self.coord_buffer(),
            ring_offsets: self.ring_offsets(),
            polygon_offsets: self.polygon_offsets(),
            pos: range.start,
            end: range.end,
            r_prev,
        }
    }
    /// Return the polygon at `index`, or `None` if it is out of bounds.
    fn get(&self, index: usize) -> Option<PolygonView<'_, T>> {
        if index >= self.len() {
            return None;
        }
        let polygon_offsets = self.polygon_offsets();
        let r_start = polygon_offsets[index] as usize;
        let r_end = polygon_offsets[index + 1] as usize;
        Some(PolygonView::from_raw_unchecked(
            self.coord_buffer(),
            &self.ring_offsets()[r_start..=r_end],
        ))
    }
}

impl<T: Coord> MultiPolygonRef<T> for MultiPolygon<T> {
    fn coord_buffer(&self) -> &[T] {
        &self.coords
    }
    fn ring_offsets(&self) -> &[u32] {
        &self.ring_offsets
    }
    fn polygon_offsets(&self) -> &[u32] {
        &self.polygon_offsets
    }
}

impl<T: Coord> MultiPolygonRef<T> for MultiPolygonView<'_, T> {
    fn coord_buffer(&self) -> &[T] {
        self.coords
    }
    fn ring_offsets(&self) -> &[u32] {
        self.ring_offsets
    }
    fn polygon_offsets(&self) -> &[u32] {
        self.polygon_offsets
    }
}

impl<T: Coord, R: MultiPolygonRef<T> + ?Sized> MultiPolygonRef<T> for &R {
    fn coord_buffer(&self) -> &[T] {
        (**self).coord_buffer()
    }
    fn ring_offsets(&self) -> &[u32] {
        (**self).ring_offsets()
    }
    fn polygon_offsets(&self) -> &[u32] {
        (**self).polygon_offsets()
    }
}

#[cfg(feature = "serde")]
impl<T> serde::Serialize for MultiPolygon<T>
where
    T: Coord + serde::Serialize,
{
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serialize_multi_polygon(self, self.coords(), serializer)
    }
}

#[cfg(feature = "serde")]
impl<T> serde::Serialize for MultiPolygonView<'_, T>
where
    T: Coord + serde::Serialize,
{
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serialize_multi_polygon(self, self.coords(), serializer)
    }
}

#[cfg(feature = "serde")]
impl<'de, T> serde::Deserialize<'de> for MultiPolygon<T>
where
    T: Coord + serde::Deserialize<'de>,
{
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = MultiPolygonSerde::<Vec<T>>::deserialize(deserializer)?;
        from_topology(value.coords, &value.topology)
    }
}

#[cfg(feature = "serde")]
#[derive(serde::Deserialize)]
struct MultiPolygonSerde<C> {
    coords: C,
    topology: Vec<u32>,
}

#[cfg(feature = "serde")]
fn serialize_multi_polygon<T, M, S>(
    multi_polygon: &M,
    coords: &(impl serde::Serialize + ?Sized),
    serializer: S,
) -> Result<S::Ok, S::Error>
where
    T: Coord,
    M: MultiPolygonRef<T> + ?Sized,
    S: serde::Serializer,
{
    use serde::ser::SerializeStruct;

    let mut s = serializer.serialize_struct("MultiPolygon", 2)?;
    s.serialize_field("coords", coords)?;
    s.serialize_field(
        "topology",
        &MultiPolygonTopology {
            polygon_count: multi_polygon.len(),
            polygon_ring_counts: multi_polygon.polygon_ring_counts(),
            ring_lengths: multi_polygon.ring_lengths(),
        },
    )?;
    s.end()
}

#[cfg(feature = "serde")]
struct MultiPolygonTopology<P, R> {
    polygon_count: usize,
    polygon_ring_counts: P,
    ring_lengths: R,
}

#[cfg(feature = "serde")]
impl<P, R> serde::Serialize for MultiPolygonTopology<P, R>
where
    P: Clone + ExactSizeIterator<Item = u32>,
    R: Clone + ExactSizeIterator<Item = u32>,
{
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeSeq;

        let polygon_ring_counts = self.polygon_ring_counts.clone();
        let ring_lengths = self.ring_lengths.clone();
        let mut seq =
            serializer.serialize_seq(Some(1 + polygon_ring_counts.len() + ring_lengths.len()))?;

        seq.serialize_element(
            &u32::try_from(self.polygon_count).map_err(serde::ser::Error::custom)?,
        )?;
        for count in polygon_ring_counts {
            seq.serialize_element(&count)?;
        }
        for len in ring_lengths {
            seq.serialize_element(&len)?;
        }
        seq.end()
    }
}

#[cfg(feature = "serde")]
fn from_topology<T: Coord, E: serde::de::Error>(
    coords: Vec<T>,
    topology: &[u32],
) -> Result<MultiPolygon<T>, E> {
    let (&polygon_count, lengths) = topology
        .split_first()
        .ok_or_else(|| E::custom("topology must contain polygon count"))?;
    let (ring_counts, ring_lengths) = lengths
        .split_at_checked(polygon_count as usize)
        .ok_or_else(|| E::custom("topology is shorter than polygon ring counts"))?;
    let polygon_offsets =
        offsets_from_lengths::<E>(ring_counts, ring_lengths.len(), "polygon ring counts")?;
    let ring_offsets = offsets_from_lengths::<E>(ring_lengths, coords.len(), "ring lengths")?;
    Ok(MultiPolygon::from_raw_unchecked(
        coords,
        ring_offsets,
        polygon_offsets,
    ))
}

impl<'a, T: Coord> MultiPolygonView<'a, T> {
    /// Checks non-decreasing absolute offsets within the parent buffers.
    /// Equal adjacent offsets represent empty parts. No data is copied.
    pub fn try_from_raw(
        coords: &'a [T],
        ring_offsets: &'a [u32],
        polygon_offsets: &'a [u32],
    ) -> Result<Self, OffsetError> {
        validate_view(coords.len(), ring_offsets, "ring_offsets")?;
        validate_view(ring_offsets.len() - 1, polygon_offsets, "polygon_offsets")?;
        Ok(Self::from_raw_unchecked(
            coords,
            ring_offsets,
            polygon_offsets,
        ))
    }

    /// Borrow a view with absolute offsets into the parent buffers.
    ///
    /// # Panics
    /// Panics on invalid offsets. Use [`Self::try_from_raw`] for untrusted input.
    pub fn from_raw(coords: &'a [T], ring_offsets: &'a [u32], polygon_offsets: &'a [u32]) -> Self {
        Self::try_from_raw(coords, ring_offsets, polygon_offsets).unwrap_or_else(|e| panic!("{e}"))
    }

    /// Borrows raw buffers without checking their offsets.
    pub const fn from_raw_unchecked(
        coords: &'a [T],
        ring_offsets: &'a [u32],
        polygon_offsets: &'a [u32],
    ) -> Self {
        Self {
            coords,
            ring_offsets,
            polygon_offsets,
        }
    }

    /// Materializes a self-contained owned `MultiPolygon` (rebases both
    /// `polygon_offsets` and `ring_offsets` to 0-based and copies just this
    /// multi's coords).
    pub fn to_owned(&self) -> MultiPolygon<T> {
        let po = self.polygon_offsets;
        let ro = self.ring_offsets;
        if po.len() < 2 {
            return MultiPolygon::new();
        }
        let p_base = po.first().copied().unwrap_or(0);
        let p_last = po.last().copied().unwrap_or(0);
        let r_start = ro.get(p_base as usize).copied().unwrap_or(0);
        let r_end = ro.get(p_last as usize).copied().unwrap_or(0);
        let coords = self.coords[r_start as usize..r_end as usize].to_vec();
        let ring_offsets: Vec<u32> = ro[p_base as usize..=p_last as usize]
            .iter()
            .map(|o| o - r_start)
            .collect();
        let polygon_offsets: Vec<u32> = po.iter().map(|o| o - p_base).collect();
        MultiPolygon::from_raw_unchecked(coords, ring_offsets, polygon_offsets)
    }
}

impl<T: Coord> Default for MultiPolygon<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: Coord> MultiPolygon<T> {
    /// Creates an empty MultiPolygon.
    pub fn new() -> Self {
        Self::with_capacity(0, 0, 0)
    }

    /// Creates an empty MultiPolygon with space for the given total numbers
    /// of coordinates, rings (including exteriors), and polygons.
    ///
    /// ```
    /// use flatgeom::MultiPolygon;
    ///
    /// let mut shapes = MultiPolygon::with_capacity(6, 2, 1);
    /// shapes.push_exterior([[0, 0], [6, 0], [0, 6]]);
    /// shapes.push_interior([[1, 1], [1, 2], [2, 1]]);
    /// shapes.coords_mut()[1] = [7, 0];
    ///
    /// let (coords, rings, polygons) = shapes.into_raw();
    /// assert_eq!(coords[1], [7, 0]);
    /// assert_eq!(rings, [0, 3, 6]);
    /// assert_eq!(polygons, [0, 2]);
    /// ```
    pub fn with_capacity(coords: usize, rings: usize, polygons: usize) -> Self {
        Self {
            coords: Vec::with_capacity(coords),
            ring_offsets: offsets_with_capacity(rings),
            polygon_offsets: offsets_with_capacity(polygons),
        }
    }

    /// Reserves space for additional coordinates, rings, and polygons.
    pub fn reserve(
        &mut self,
        additional_coords: usize,
        additional_rings: usize,
        additional_polygons: usize,
    ) {
        self.coords.reserve(additional_coords);
        self.ring_offsets.reserve(additional_rings);
        self.polygon_offsets.reserve(additional_polygons);
    }

    /// Create a new multipolygon from the given raw data, checking for validity.
    pub fn from_raw(coords: Vec<T>, ring_offsets: Vec<u32>, polygon_offsets: Vec<u32>) -> Self {
        Self::try_from_raw(coords, ring_offsets, polygon_offsets).unwrap_or_else(|e| panic!("{e}"))
    }

    /// Returns `(coords, ring_offsets, polygon_offsets)` without copying the buffers.
    pub fn into_raw(self) -> (Vec<T>, Vec<u32>, Vec<u32>) {
        (self.coords, self.ring_offsets, self.polygon_offsets)
    }

    /// Borrows all coordinates for in-place editing, keeping ring and polygon offsets fixed.
    /// If a ring stores its closing vertex, edit both copies together.
    pub fn coords_mut(&mut self) -> &mut [T] {
        &mut self.coords
    }

    /// Takes ownership of the buffers after checking that offsets start at zero,
    /// never decrease and cover the entire corresponding buffer.
    pub fn try_from_raw(
        coords: Vec<T>,
        ring_offsets: Vec<u32>,
        polygon_offsets: Vec<u32>,
    ) -> Result<Self, OffsetError> {
        validate_offsets(coords.len(), &ring_offsets, "ring_offsets")?;
        validate_offsets(ring_offsets.len() - 1, &polygon_offsets, "polygon_offsets")?;
        Ok(Self::from_raw_unchecked(
            coords,
            ring_offsets,
            polygon_offsets,
        ))
    }

    /// Creates a new multipolygon from the given raw data, without validity check.
    pub fn from_raw_unchecked(
        coords: Vec<T>,
        ring_offsets: Vec<u32>,
        polygon_offsets: Vec<u32>,
    ) -> Self {
        Self {
            coords,
            ring_offsets,
            polygon_offsets,
        }
    }

    /// Clears the multipolygon, removing all polygons.
    pub fn clear(&mut self) {
        self.coords.clear();
        self.ring_offsets.clear();
        self.ring_offsets.push(0);
        self.polygon_offsets.clear();
        self.polygon_offsets.push(0);
    }

    /// Copy a polygon exactly, preserving empty polygons and explicit closing vertices.
    /// Panics if the destination would exceed the u32 offset limit.
    pub fn push(&mut self, poly: &Polygon<T>) {
        self.try_push(poly)
            .expect("invalid polygon or offset overflow");
    }

    /// Append a polygon or borrowed view without rebuilding individual rings.
    /// Invalid offsets and overflow leave the destination unchanged.
    pub fn try_push(&mut self, poly: &impl PolygonRef<T>) -> Result<(), OffsetError> {
        let offsets = poly.ring_offsets();
        let coords = poly.coord_buffer();
        validate_view(coords.len(), offsets, "ring_offsets")?;
        let first = offsets[0];
        let last = offsets[offsets.len() - 1];
        let base = *self.ring_offsets.last().unwrap();
        base.checked_add(last - first)
            .ok_or_else(|| OffsetError::new("ring_offsets", "exceeds u32"))?;
        let count = u32::try_from(offsets.len() - 1)
            .ok()
            .and_then(|n| self.polygon_offsets.last()?.checked_add(n))
            .ok_or_else(|| OffsetError::new("polygon_offsets", "exceeds u32"))?;
        self.coords
            .extend_from_slice(&coords[first as usize..last as usize]);
        self.ring_offsets
            .extend(offsets[1..].iter().map(|&end| base + (end - first)));
        self.polygon_offsets.push(count);
        Ok(())
    }

    /// Adds a polygon with the given exterior ring.
    /// Panics if a coordinate or ring offset would exceed `u32::MAX`.
    pub fn push_exterior<I: IntoIterator<Item = T>>(&mut self, iter: I) {
        let end = self.next_ring_offset(1);
        self.push_ring(iter);
        self.polygon_offsets.push(end);
    }

    /// Adds an interior ring to the last polygon.
    /// If there is no polygon or the last polygon has no rings, inserts an empty exterior.
    /// Panics if a coordinate or ring offset would exceed `u32::MAX`.
    pub fn push_interior<I: IntoIterator<Item = T>>(&mut self, iter: I) {
        let needs_exterior = self
            .polygon_offsets
            .last_chunk::<2>()
            .is_none_or(|[start, end]| start == end);
        let end = self.next_ring_offset(if needs_exterior { 2 } else { 1 });
        let boundary = self.ring_offsets.len();
        self.push_ring(iter);
        if needs_exterior {
            self.ring_offsets
                .insert(boundary, self.ring_offsets[boundary - 1]);
        }
        if self.is_empty() {
            self.polygon_offsets.push(end);
        } else {
            *self.polygon_offsets.last_mut().unwrap() = end;
        }
    }

    fn next_ring_offset(&self, count: u32) -> u32 {
        self.polygon_offsets
            .last()
            .unwrap()
            .checked_add(count)
            .expect("ring offset exceeds u32")
    }

    /// Create a new MultiPolygon by applying the given transformation to all coordinates.
    pub fn transform<T2: Coord>(&self, f: impl FnMut(&T) -> T2) -> MultiPolygon<T2> {
        MultiPolygon {
            coords: self.coords.iter().map(f).collect(),
            ring_offsets: self.ring_offsets.clone(),
            polygon_offsets: self.polygon_offsets.clone(),
        }
    }

    /// Replace the output with transformed coordinates, reusing its buffers.
    pub fn transform_into<U: Coord>(&self, out: &mut MultiPolygon<U>, f: impl FnMut(&T) -> U) {
        MultiPolygonRef::transform_into(self, out, f);
    }

    /// Applies the given transformation to all coordinates in the MultiPolygon.
    pub fn transform_in_place(&mut self, mut f: impl FnMut(&T) -> T) {
        self.coords.iter_mut().for_each(|c| {
            *c = f(c);
        });
    }

    fn push_ring<I: IntoIterator<Item = T>>(&mut self, iter: I) {
        extend_ring_dedup_closing(&mut self.coords, &mut self.ring_offsets, iter);
    }
}

impl<'a, T: Coord> IntoIterator for &'a MultiPolygon<T> {
    type Item = PolygonView<'a, T>;
    type IntoIter = Iter<'a, T>;

    fn into_iter(self) -> Self::IntoIter {
        <MultiPolygon<T> as MultiPolygonRef<T>>::iter(self)
    }
}

impl<'a, T: Coord> IntoIterator for &MultiPolygonView<'a, T> {
    type Item = PolygonView<'a, T>;
    type IntoIter = Iter<'a, T>;

    fn into_iter(self) -> Self::IntoIter {
        let r_prev = self.polygon_offsets.first().copied().unwrap_or(0);
        Iter {
            coords: self.coords,
            ring_offsets: self.ring_offsets,
            polygon_offsets: self.polygon_offsets,
            pos: 0,
            end: self.polygon_offsets.len().saturating_sub(1),
            r_prev,
        }
    }
}

pub struct Iter<'a, T: Coord> {
    coords: &'a [T],
    ring_offsets: &'a [u32],
    polygon_offsets: &'a [u32],
    pos: usize,
    end: usize,
    r_prev: u32,
}

impl<'a, T: Coord> Iterator for Iter<'a, T> {
    type Item = PolygonView<'a, T>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.pos >= self.end {
            return None;
        }
        let r_next = self.polygon_offsets[self.pos + 1];
        let view = PolygonView::from_raw_unchecked(
            self.coords,
            &self.ring_offsets[self.r_prev as usize..=r_next as usize],
        );
        self.r_prev = r_next;
        self.pos += 1;
        Some(view)
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let n = self.end.saturating_sub(self.pos);
        (n, Some(n))
    }
}

impl<'a, T: Coord> ExactSizeIterator for Iter<'a, T> {}

#[cfg(test)]
mod tests {
    use super::{super::polygon::Polygon2, *};
    use crate::geometry::line_string::LineStringRef;
    use alloc::vec::Vec;

    #[test]
    fn test_mpoly_add() {
        let mut mpoly = MultiPolygon2::new();
        assert_eq!(mpoly.len(), 0);
        assert!(mpoly.is_empty());
        assert_eq!(mpoly.iter().count(), 0);

        // 1st polygon
        let mut poly1 = Polygon2::new();
        poly1.push_ring([[0., 0.], [5., 0.], [5., 5.], [0., 5.]]); // exterior
        poly1.push_ring([[1., 1.], [2., 1.], [2., 2.], [1., 2.]]); // interior
        poly1.push_ring([[3., 3.], [4., 3.], [4., 4.], [3., 4.]]); // interior
        mpoly.push(&poly1);
        assert!(!mpoly.is_empty());
        assert_eq!(mpoly.len(), 1);

        // 2nd polygon
        let mut poly2 = Polygon2::new();
        poly2.push_ring([[4., 0.], [7., 0.], [7., 3.], [4., 3.]]); // exterior
        poly2.push_ring([[5., 1.], [6., 1.], [6., 2.], [5., 2.]]); // interior
        mpoly.push(&poly2);
        assert_eq!(mpoly.len(), 2);

        // 3rd polygon
        let mut poly3 = Polygon2::new();
        poly3.push_ring([[4., 0.], [7., 0.], [7., 3.], [4., 3.]]); // exterior
        mpoly.push(&poly3);
        assert_eq!(mpoly.len(), 3);

        for (i, poly) in mpoly.iter().enumerate() {
            match i {
                0 => {
                    assert_eq!(
                        poly.exterior().iter().collect::<Vec<_>>(),
                        [[0., 0.], [5., 0.], [5., 5.], [0., 5.]]
                    );
                    assert_eq!(poly.interiors().count(), 2);
                    assert_eq!(
                        poly.interiors()
                            .map(|r| r.iter().collect::<Vec<_>>())
                            .collect::<Vec<_>>(),
                        [
                            [[1., 1.], [2., 1.], [2., 2.], [1., 2.]],
                            [[3., 3.], [4., 3.], [4., 4.], [3., 4.]],
                        ]
                    );
                }
                1 => {
                    assert_eq!(
                        poly.exterior().iter().collect::<Vec<_>>(),
                        [[4., 0.], [7., 0.], [7., 3.], [4., 3.]]
                    );
                    assert_eq!(poly.interiors().count(), 1);
                    assert_eq!(
                        poly.interiors()
                            .map(|r| r.iter().collect::<Vec<_>>())
                            .collect::<Vec<_>>(),
                        [[[5., 1.], [6., 1.], [6., 2.], [5., 2.]]]
                    );
                }
                2 => {
                    assert_eq!(
                        poly.exterior().iter().collect::<Vec<_>>(),
                        [[4., 0.], [7., 0.], [7., 3.], [4., 3.]]
                    );
                    assert_eq!(poly.interiors().count(), 0);
                }
                _ => unreachable!(),
            }
        }
    }

    #[test]
    fn test_mpoly_append() {
        let mut mpoly = MultiPolygon2::new();
        assert_eq!(mpoly.len(), 0);
        assert!(mpoly.is_empty());
        assert_eq!(mpoly.iter().count(), 0);

        // 1st polygon
        mpoly.push_exterior([[0., 0.], [5., 0.], [5., 5.], [0., 5.], [0., 0.]]);
        assert_eq!(mpoly.len(), 1);
        mpoly.push_interior([[1., 1.], [2., 1.], [2., 2.], [1., 2.], [1., 1.]]);
        assert_eq!(mpoly.len(), 1);
        mpoly.push_interior([[3., 3.], [4., 3.], [4., 4.], [3., 4.], [3., 3.]]);
        assert_eq!(mpoly.len(), 1);
        assert!(!mpoly.is_empty());
        for (i, poly) in mpoly.iter().enumerate() {
            match i {
                0 => assert_eq!(poly.exterior().len(), 4),
                _ => unreachable!(),
            }
        }

        // 2nd polygon
        mpoly.push_exterior([[4., 0.], [7., 0.], [7., 3.], [4., 3.], [4., 0.]]);
        assert_eq!(mpoly.len(), 2);
        mpoly.push_interior([[5., 1.], [6., 1.], [6., 2.], [5., 2.], [5., 1.]]);
        assert_eq!(mpoly.len(), 2);

        // 3rd polygon
        mpoly.push_exterior([[4., 0.], [7., 0.], [7., 3.], [4., 3.], [4., 0.]]);
        assert_eq!(mpoly.len(), 3);

        for (i, poly) in mpoly.iter().enumerate() {
            match i {
                0 => assert_eq!(poly.interiors().count(), 2),
                1 => assert_eq!(poly.interiors().count(), 1),
                2 => assert_eq!(poly.interiors().count(), 0),
                _ => unreachable!(),
            }
        }

        for (i, poly) in mpoly.iter_range(0..1).enumerate() {
            match i {
                0 => assert_eq!(poly.interiors().count(), 2),
                _ => unreachable!(),
            }
        }

        for (i, poly) in mpoly.iter_range(1..2).enumerate() {
            match i {
                0 => assert_eq!(poly.interiors().count(), 1),
                _ => unreachable!(),
            }
        }

        let mut found = false;
        for (i, poly) in mpoly.iter_range(2..3).enumerate() {
            match i {
                0 => {
                    assert_eq!(poly.interiors().count(), 0);
                    found = true;
                }
                _ => unreachable!(),
            }
        }
        assert!(found);

        mpoly.clear();
        assert_eq!(mpoly.len(), 0);
        assert!(mpoly.is_empty());
    }

    #[test]
    fn interior_after_empty_polygon_inserts_an_empty_exterior() {
        let mut polygons = MultiPolygon::new();
        polygons.push_exterior([0, 1, 2]);
        polygons.push(&Polygon::new());
        polygons.push_interior([3, 4, 5]);
        assert_eq!(polygons.polygon_offsets(), &[0, 1, 3]);
        assert_eq!(polygons.ring_offsets(), &[0, 3, 3, 6]);
    }

    #[test]
    fn test_mpoly_empty_exterior() {
        let mut mpoly = MultiPolygon2::new();

        // Start the 1st polygon with an empty exterior
        mpoly.push_interior([[5., 1.], [6., 1.], [6., 2.], [5., 2.], [5., 1.]]);
        assert_eq!(mpoly.get(0).unwrap().exterior().len(), 0);
        assert_eq!(mpoly.len(), 1);
        // Start the 2nd polygon
        mpoly.push_exterior([[4., 0.], [7., 0.], [7., 3.], [4., 3.], [4., 0.]]);
        assert_eq!(mpoly.len(), 2);
    }

    #[test]
    fn test_from_raw_valid() {
        // checked
        let _mpoly = MultiPolygon2::from_raw(
            [
                [0.0, 0.0],
                [5.0, 0.0],
                [5.0, 5.0],
                [0.0, 5.0],
                [1.0, 1.0],
                [2.0, 1.0],
                [2.0, 2.0],
                [1.0, 2.0],
                [3.0, 3.0],
                [4.0, 3.0],
                [4.0, 4.0],
                [3.0, 4.0],
                [4.0, 0.0],
                [7.0, 0.0],
                [7.0, 3.0],
                [4.0, 3.0],
                [5.0, 1.0],
                [6.0, 1.0],
                [6.0, 2.0],
                [5.0, 2.0],
                [4.0, 0.0],
                [7.0, 0.0],
                [7.0, 3.0],
                [4.0, 3.0],
                [5.0, 1.0],
                [6.0, 1.0],
                [6.0, 2.0],
                [5.0, 2.0],
            ]
            .to_vec(),
            [0, 4, 8, 12, 16, 20, 24, 28].to_vec(),
            [0, 3, 5, 7].to_vec(),
        );

        // unchecked
        let _mpoly = MultiPolygon2::from_raw_unchecked(
            [
                [0.0, 0.0],
                [5.0, 0.0],
                [5.0, 5.0],
                [0.0, 5.0],
                [1.0, 1.0],
                [2.0, 1.0],
                [2.0, 2.0],
                [1.0, 2.0],
                [3.0, 3.0],
                [4.0, 3.0],
                [4.0, 4.0],
                [3.0, 4.0],
                [4.0, 0.0],
                [7.0, 0.0],
                [7.0, 3.0],
                [4.0, 3.0],
                [5.0, 1.0],
                [6.0, 1.0],
                [6.0, 2.0],
                [5.0, 2.0],
                [4.0, 0.0],
                [7.0, 0.0],
                [7.0, 3.0],
                [4.0, 3.0],
                [5.0, 1.0],
                [6.0, 1.0],
                [6.0, 2.0],
                [5.0, 2.0],
            ]
            .to_vec(),
            [0, 4, 8, 12, 16, 20, 24, 28].to_vec(),
            [0, 3, 5, 7].to_vec(),
        );
    }

    #[test]
    fn test_transform() {
        {
            let mut mpoly = MultiPolygon2::new();
            mpoly.push_exterior([[0., 0.], [5., 0.], [5., 5.], [0., 5.]]);
            let new_mpoly = mpoly.transform(|[x, y]| [x + 2., y + 1.]);
            assert_eq!(
                new_mpoly.get(0).unwrap().coords(),
                [[2., 1.], [7., 1.], [7., 6.], [2., 6.]]
            );
        }

        {
            let mut mpoly = MultiPolygon2::new();
            mpoly.push_exterior([[0., 0.], [5., 0.], [5., 5.], [0., 5.]]);
            mpoly.transform_in_place(|[x, y]| [x + 2., y + 1.]);
            assert_eq!(
                mpoly.get(0).unwrap().coords(),
                [[2., 1.], [7., 1.], [7., 6.], [2., 6.]]
            );
        }
    }

    #[test]
    #[should_panic]
    fn test_from_raw_invalid_1() {
        let _mpoly = MultiPolygon2::from_raw(
            [[0.0, 0.0], [5.0, 0.0], [5.0, 5.0], [0.0, 1.0]].to_vec(),
            [0, 1, 99].to_vec(), // invalid
            [0, 2].to_vec(),
        );
    }

    #[test]
    #[should_panic]
    fn test_from_raw_invalid_2() {
        let _mpoly = MultiPolygon2::from_raw(
            [[0.0, 0.0], [5.0, 0.0], [5.0, 5.0], [0.0, 1.0]].to_vec(),
            [0, 4].to_vec(),
            [0, 99].to_vec(), // invalid
        );
    }

    #[test]
    #[should_panic]
    fn test_from_raw_invalid_3() {
        let _mpoly = MultiPolygon2::from_raw(
            [[0.0, 0.0], [5.0, 0.0], [5.0, 5.0], [0.0, 1.0]].to_vec(),
            [1, 4].to_vec(), // invalid
            [0, 1].to_vec(),
        );
    }

    #[test]
    #[should_panic]
    fn test_from_raw_invalid_4() {
        // checked
        let _mpoly = MultiPolygon2::from_raw(
            [[0.0, 0.0], [5.0, 0.0], [5.0, 5.0], [0.0, 1.0]].to_vec(),
            [].to_vec(), // missing sentinel
            [0].to_vec(),
        );
    }

    #[test]
    #[should_panic]
    fn test_from_raw_invalid_5() {
        // checked
        let _mpoly = MultiPolygon2::from_raw(
            [[0.0, 0.0], [5.0, 0.0], [5.0, 5.0], [0.0, 1.0]].to_vec(),
            [0, 3, 2, 4].to_vec(), // not increasing
            [0, 3].to_vec(),
        );
    }

    #[test]
    #[should_panic]
    fn test_from_raw_invalid_6() {
        // checked
        let _mpoly = MultiPolygon2::from_raw(
            [[0., 0.], [1., 1.], [2., 2.], [3., 3.], [4., 4.], [5., 5.]].to_vec(),
            [0, 2, 4, 6].to_vec(),
            [0, 3, 1].to_vec(), // not increasing
        );
    }
}
