use crate::Coord2d;
use alloc::vec::Vec;
use core::ops::Range;

use super::{
    Coord, OffsetError,
    line_string::{LineStringRef, LineStringView},
    offsets::{
        extend_ring_dedup_closing, offsets_with_capacity, rebase_offsets, validate_offsets,
        validate_view,
    },
};

#[cfg(feature = "serde")]
use super::offsets::{OffsetLengths, offsets_from_lengths};

/// Computer-friendly Polygon
#[derive(Debug, Clone, PartialEq)]
pub struct Polygon<T: Coord> {
    /// Coordinates
    coords: Vec<T>,

    /// A sequence of offsets into coords from which each ring starts.
    ///
    /// The first offset is always 0, and the last offset is always coords.len().
    ring_offsets: Vec<u32>,
}

pub type Polygon3<C = f64> = Polygon<[C; 3]>;
pub type Polygon2<C = f64> = Polygon<[C; 2]>;

/// Read-only borrowed view of a Polygon (may use absolute offsets into a parent buffer).
#[derive(Debug, Clone, Copy)]
pub struct PolygonView<'a, T: Coord> {
    coords: &'a [T],
    ring_offsets: &'a [u32],
}

// Compare only the selected geometry, independent of its position in the parent.
impl<T: Coord> PartialEq for PolygonView<'_, T> {
    fn eq(&self, other: &Self) -> bool {
        self.ring_lengths().eq(other.ring_lengths()) && self.coords() == other.coords()
    }
}

#[cfg(feature = "serde")]
impl<T> serde::Serialize for Polygon<T>
where
    T: Coord + serde::Serialize,
{
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serialize_polygon(self, serializer)
    }
}

#[cfg(feature = "serde")]
impl<T> serde::Serialize for PolygonView<'_, T>
where
    T: Coord + serde::Serialize,
{
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serialize_polygon(self, serializer)
    }
}

#[cfg(feature = "serde")]
impl<'de, T> serde::Deserialize<'de> for Polygon<T>
where
    T: Coord + serde::Deserialize<'de>,
{
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(serde::Deserialize)]
        struct PolygonSerde<T> {
            coords: Vec<T>,
            topology: Vec<u32>,
        }

        let value = PolygonSerde::deserialize(deserializer)?;
        let ring_offsets =
            offsets_from_lengths::<D::Error>(&value.topology, value.coords.len(), "topology")?;
        Ok(Polygon::from_raw_unchecked(value.coords, ring_offsets))
    }
}

#[cfg(feature = "serde")]
fn serialize_polygon<T, P, S>(polygon: &P, serializer: S) -> Result<S::Ok, S::Error>
where
    T: Coord + serde::Serialize,
    P: PolygonRef<T> + ?Sized,
    S: serde::Serializer,
{
    use serde::ser::SerializeStruct;

    let mut s = serializer.serialize_struct("Polygon", 2)?;
    s.serialize_field("coords", polygon.coords())?;
    s.serialize_field("topology", &OffsetLengths(polygon.ring_lengths()))?;
    s.end()
}

pub type PolygonView2<'a, C = f64> = PolygonView<'a, [C; 2]>;
pub type PolygonView3<'a, C = f64> = PolygonView<'a, [C; 3]>;

/// Read-only abstraction over [`Polygon`] and [`PolygonView`].
///
/// Ring offsets index `coord_buffer()`. For a polygon borrowed from a
/// `MultiPolygon`, the first offset may be nonzero.
pub trait PolygonRef<T: Coord> {
    super::bounds::bounds_methods!(self, self.coords());

    /// Replace the output with transformed coordinates, reusing its buffers.
    fn transform_into<U: Coord>(&self, out: &mut Polygon<U>, f: impl FnMut(&T) -> U) {
        out.clear();
        self.extend_transformed(out, f);
    }

    /// Append rings as stored, preserving empty rings and explicit closing vertices.
    /// When `out` already has an exterior, all appended rings become interiors.
    /// Use a `MultiPolygon` to keep separate exteriors.
    /// Panics before mapping if the resulting coordinate count would exceed `u32::MAX`.
    fn extend_transformed<U: Coord>(&self, out: &mut Polygon<U>, f: impl FnMut(&T) -> U) {
        let rings = super::offsets::appended_ends(&mut out.ring_offsets, self.ring_offsets());
        super::offsets::extend_coords(&mut out.coords, self.coords(), f);
        out.ring_offsets.extend(rings);
    }

    /// Full parent buffer, indexed by absolute offsets. Use `coords()` for just this geometry.
    fn coord_buffer(&self) -> &[T];
    fn ring_offsets(&self) -> &[u32];

    fn len(&self) -> usize {
        self.ring_offsets().len().saturating_sub(1)
    }
    fn is_empty(&self) -> bool {
        self.len() == 0
    }
    /// Range of this polygon in `coord_buffer()`, in vertex units.
    fn coord_range(&self) -> Range<usize> {
        super::offsets::coord_range(self.ring_offsets())
    }

    /// Ranges into `coord_buffer()` for the exterior and each hole, including empty rings.
    fn ring_ranges(
        &self,
    ) -> impl DoubleEndedIterator<Item = Range<usize>> + ExactSizeIterator + Clone + '_ {
        super::offsets::ranges(self.ring_offsets())
    }

    /// Coordinate slice covered by the selected offsets.
    fn coords(&self) -> &[T] {
        &self.coord_buffer()[self.coord_range()]
    }
    /// Returns ring vertex counts, derived as deltas of consecutive ring offsets.
    fn ring_lengths(&self) -> impl Clone + ExactSizeIterator<Item = u32> + '_ {
        self.ring_offsets()
            .windows(2)
            .map(|window| window[1] - window[0])
    }
    fn exterior(&self) -> LineStringView<'_, T> {
        if self.is_empty() {
            LineStringView::from_raw(&[])
        } else {
            let r = self.ring_offsets();
            LineStringView::from_raw(&self.coord_buffer()[r[0] as usize..r[1] as usize])
        }
    }
    fn interiors<'a>(&'a self) -> impl Iterator<Item = LineStringView<'a, T>> + 'a
    where
        T: 'a,
    {
        self.rings().skip(1)
    }
    fn rings<'a>(&'a self) -> impl Iterator<Item = LineStringView<'a, T>> + 'a
    where
        T: 'a,
    {
        let coords = self.coord_buffer();
        self.ring_ranges()
            .map(move |range| LineStringView::from_raw(&coords[range]))
    }
    fn ring(&self, index: usize) -> Option<LineStringView<'_, T>> {
        let r = self.ring_offsets();
        if index >= self.len() {
            return None;
        }
        Some(LineStringView::from_raw(
            &self.coord_buffer()[r[index] as usize..r[index + 1] as usize],
        ))
    }
    /// Earcut-compatible polygon-local hole start indices (in vertex units).
    fn hole_indices(&self) -> impl Iterator<Item = u32> + '_ {
        let r = self.ring_offsets();
        let base = r.first().copied().unwrap_or(0);
        r.iter()
            .copied()
            .skip(1)
            .take(self.len().saturating_sub(1))
            .map(move |o| o - base)
    }
    fn area(&self) -> f64
    where
        T: Coord2d,
    {
        let mut area = self.exterior().ring_area();
        for interior in self.interiors() {
            area -= interior.ring_area();
        }
        area
    }
}

impl<T: Coord> PolygonRef<T> for Polygon<T> {
    fn coord_buffer(&self) -> &[T] {
        &self.coords
    }
    fn ring_offsets(&self) -> &[u32] {
        &self.ring_offsets
    }
}

impl<T: Coord> PolygonRef<T> for PolygonView<'_, T> {
    fn coord_buffer(&self) -> &[T] {
        self.coords
    }
    fn ring_offsets(&self) -> &[u32] {
        self.ring_offsets
    }
}

impl<T: Coord, R: PolygonRef<T> + ?Sized> PolygonRef<T> for &R {
    fn coord_buffer(&self) -> &[T] {
        (**self).coord_buffer()
    }
    fn ring_offsets(&self) -> &[u32] {
        (**self).ring_offsets()
    }
}

impl<'a, T: Coord> PolygonView<'a, T> {
    /// Checks non-decreasing absolute offsets within the parent buffers.
    /// Equal adjacent offsets represent empty parts. No data is copied.
    pub fn try_from_raw(coords: &'a [T], ring_offsets: &'a [u32]) -> Result<Self, OffsetError> {
        validate_view(coords.len(), ring_offsets, "ring_offsets")?;
        Ok(Self::from_raw_unchecked(coords, ring_offsets))
    }

    /// Borrow a view with absolute offsets into the parent buffers.
    ///
    /// # Panics
    /// Panics on invalid offsets. Use [`Self::try_from_raw`] for untrusted input.
    pub fn from_raw(coords: &'a [T], ring_offsets: &'a [u32]) -> Self {
        Self::try_from_raw(coords, ring_offsets).unwrap_or_else(|e| panic!("{e}"))
    }

    /// Borrows raw buffers without checking their offsets.
    pub const fn from_raw_unchecked(coords: &'a [T], ring_offsets: &'a [u32]) -> Self {
        Self {
            coords,
            ring_offsets,
        }
    }

    /// Materializes a self-contained owned `Polygon` (rebases ring_offsets to
    /// 0-based and copies just this polygon's coords) from this view.
    pub fn to_owned(&self) -> Polygon<T> {
        let (coords, ring_offsets) = rebase_offsets(self.coords, self.ring_offsets);
        Polygon::from_raw_unchecked(coords, ring_offsets)
    }
}

impl<T: Coord> Default for Polygon<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: Coord> Polygon<T> {
    /// Creates an empty Polygon.
    pub fn new() -> Self {
        Self::with_capacity(0, 0)
    }

    /// Creates an empty polygon with space for `coords` coordinates across
    /// `rings` rings, including the exterior.
    pub fn with_capacity(coords: usize, rings: usize) -> Self {
        Self {
            coords: Vec::with_capacity(coords),
            ring_offsets: offsets_with_capacity(rings),
        }
    }

    /// Reserves space for additional coordinates and rings.
    pub fn reserve(&mut self, additional_coords: usize, additional_rings: usize) {
        self.coords.reserve(additional_coords);
        self.ring_offsets.reserve(additional_rings);
    }

    /// Takes ownership of the buffers. Panics if the offsets are invalid.
    /// See [`Self::try_from_raw`] for a fallible alternative.
    pub fn from_raw(coords: Vec<T>, ring_offsets: Vec<u32>) -> Self {
        Self::try_from_raw(coords, ring_offsets).unwrap_or_else(|e| panic!("{e}"))
    }

    /// Returns `(coords, ring_offsets)` without copying the buffers.
    pub fn into_raw(self) -> (Vec<T>, Vec<u32>) {
        (self.coords, self.ring_offsets)
    }

    /// Borrows all coordinates for in-place editing, keeping ring offsets fixed.
    /// If a ring stores its closing vertex, edit both copies together.
    pub fn coords_mut(&mut self) -> &mut [T] {
        &mut self.coords
    }

    /// Takes ownership of the buffers after checking that offsets start at zero,
    /// never decrease and cover the entire corresponding buffer.
    pub fn try_from_raw(coords: Vec<T>, ring_offsets: Vec<u32>) -> Result<Self, OffsetError> {
        validate_offsets(coords.len(), &ring_offsets, "ring_offsets")?;
        Ok(Self::from_raw_unchecked(coords, ring_offsets))
    }

    pub fn from_raw_unchecked(coords: Vec<T>, ring_offsets: Vec<u32>) -> Self {
        Self {
            coords,
            ring_offsets,
        }
    }

    /// Remove all rings from the polygon.
    pub fn clear(&mut self) {
        self.coords.clear();
        self.ring_offsets.clear();
        self.ring_offsets.push(0);
    }

    /// Adds an exterior or interior ring to the polygon.
    /// Panics if the coordinate offset would exceed `u32::MAX`.
    pub fn push_ring<I: IntoIterator<Item = T>>(&mut self, iter: I) {
        extend_ring_dedup_closing(&mut self.coords, &mut self.ring_offsets, iter);
    }

    /// Create a new Polygon by applying the given transformation to all coordinates.
    pub fn transform<T2: Coord>(&self, f: impl FnMut(&T) -> T2) -> Polygon<T2> {
        Polygon {
            coords: self.coords.iter().map(f).collect(),
            ring_offsets: self.ring_offsets.clone(),
        }
    }

    /// Replace the output with transformed coordinates, reusing its buffers.
    pub fn transform_into<U: Coord>(&self, out: &mut Polygon<U>, f: impl FnMut(&T) -> U) {
        PolygonRef::transform_into(self, out, f);
    }

    /// Applies the given transformation to all coordinates in the Polygon.
    pub fn transform_in_place(&mut self, mut f: impl FnMut(&T) -> T) {
        self.coords.iter_mut().for_each(|c| {
            *c = f(c);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;
    use alloc::vec::Vec;

    #[test]
    fn test_polygon_empty() {
        let polygon = Polygon2::<f64>::new();
        assert_eq!(polygon.exterior().len(), 0);
        assert_eq!(polygon.interiors().count(), 0);
    }

    #[test]
    fn test_polygon_no_interior() {
        let coords: Vec<_> = (0..=10).map(|i| [i as f64, i as f64]).collect();
        let ring_offsets: Vec<u32> = vec![0, 11];
        let polygon: Polygon2<f64> = Polygon2::from_raw_unchecked(coords, ring_offsets);

        assert_eq!(polygon.exterior().len(), 11);
        assert_eq!(polygon.interiors().count(), 0);
    }

    #[test]
    fn test_polygon_one_interior() {
        let coords: Vec<_> = (0..=10).map(|i| [i as f64, i as f64]).collect();
        let ring_offsets: Vec<u32> = vec![0, 4, 11];
        let polygon: Polygon2<f64> = Polygon2::from_raw_unchecked(coords, ring_offsets);

        assert_eq!(polygon.exterior().len(), 4);
        assert_eq!(polygon.interiors().count(), 1);
        for (i, interior) in polygon.interiors().enumerate() {
            match i {
                0 => assert_eq!(interior.len(), 7),
                _ => unreachable!(),
            }
        }
    }

    #[test]
    fn test_polygon_multiple_interiors() {
        let coords: Vec<_> = (0..=10).map(|i| [i as f64, i as f64]).collect();
        let ring_offsets: Vec<u32> = vec![0, 4, 7, 11];
        let polygon: Polygon2<f64> = Polygon2::from_raw_unchecked(coords, ring_offsets);

        assert_eq!(polygon.exterior().len(), 4);
        assert_eq!(polygon.interiors().count(), 2);
        for (i, interior) in polygon.interiors().enumerate() {
            match i {
                0 => assert_eq!(interior.len(), 3),
                1 => assert_eq!(interior.len(), 4),
                _ => unreachable!(),
            }
        }
    }

    #[test]
    fn test_polygon_clear() {
        let coords: Vec<_> = (0..=10).map(|i| [i as f64, i as f64]).collect();
        let ring_offsets: Vec<u32> = vec![0, 4, 7, 11];
        let mut polygon: Polygon2<f64> = Polygon2::from_raw_unchecked(coords, ring_offsets);

        assert_eq!(polygon.exterior().len(), 4);
        assert_eq!(polygon.interiors().count(), 2);

        polygon.clear();
        assert_eq!(polygon.exterior().len(), 0);
        assert_eq!(polygon.interiors().count(), 0);
    }

    #[test]
    fn test_polygon_add_ring() {
        let mut polygon = Polygon2::new();
        assert_eq!(polygon.exterior().len(), 0);
        assert_eq!(polygon.interiors().count(), 0);
        polygon.push_ring([[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]]);
        assert_eq!(polygon.exterior().len(), 3);
        assert_eq!(polygon.interiors().count(), 0);
        polygon.push_ring([[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]]);
        assert_eq!(polygon.exterior().len(), 3);
        assert_eq!(polygon.interiors().count(), 1);

        let mut polygon = Polygon2::new();
        polygon.push_ring([[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [0.0, 0.0]]);
        assert_eq!(polygon.exterior().len(), 3);
        assert_eq!(polygon.interiors().count(), 0);
    }

    #[test]
    fn test_transform() {
        {
            let mut poly: Polygon2 = Polygon2::new();
            poly.push_ring([[0., 0.], [5., 0.], [5., 5.], [0., 5.]]);
            let new_poly = poly.transform(|[x, y]| [x + 2., y + 1.]);
            assert_eq!(
                new_poly.exterior().coords(),
                [[2., 1.], [7., 1.], [7., 6.], [2., 6.]]
            );
        }

        {
            let mut poly = Polygon2::new();
            poly.push_ring([[0., 0.], [5., 0.], [5., 5.], [0., 5.]]);
            poly.transform_in_place(|[x, y]| [x + 2., y + 1.]);
            assert_eq!(
                poly.exterior().coords(),
                [[2., 1.], [7., 1.], [7., 6.], [2., 6.]]
            );
        }
    }

    /// Currently, it does not check whether the exterior is valid (have at least three vertices) or not
    #[test]
    fn test_polygon_invalid_exterior() {
        let coords: Vec<_> = (0..1).map(|i| [i as f64, i as f64]).collect();
        let ring_offsets: Vec<u32> = vec![0, 1];
        let polygon: Polygon2<f64> = Polygon2::from_raw(coords, ring_offsets);

        assert_eq!(polygon.exterior().len(), 1); // only one vertex
        assert_eq!(polygon.interiors().count(), 0);
    }

    /// Currently, it does not check whether the interior is valid (have at least three vertices) or not
    /// (It could be a "Steiner point", as we see in earcut)
    #[test]
    fn test_polygon_invalid_interior() {
        let coords: Vec<_> = (0..=10).map(|i| [i as f64, i as f64]).collect();
        let ring_offsets: Vec<u32> = vec![0, 10, 11]; // only one vertex
        let polygon: Polygon2<f64> = Polygon2::from_raw(coords, ring_offsets);

        assert_eq!(polygon.exterior().len(), 10);
        assert_eq!(polygon.interiors().count(), 1);
        for (i, interior) in polygon.interiors().enumerate() {
            match i {
                0 => assert_eq!(interior.len(), 1), // only one vertex
                _ => unreachable!(),
            }
        }
    }

    #[test]
    #[should_panic]
    fn test_polygon_invalid_ring_offsets_1() {
        let coords: Vec<_> = (0..=2).map(|i| [i as f64, i as f64]).collect();
        let ring_offsets: Vec<u32> = vec![0, 99]; // out of `coords` range
        let _polygon: Polygon2<f64> = Polygon2::from_raw(coords, ring_offsets);
    }

    #[test]
    #[should_panic]
    fn test_polygon_invalid_ring_offsets_2() {
        let coords: Vec<_> = (0..15).map(|i| [i as f64, i as f64]).collect();
        let ring_offsets: Vec<u32> = vec![0, 6, 3, 15]; // not monotonically increasing
        let _polygon: Polygon2<f64> = Polygon2::from_raw(coords, ring_offsets);
    }

    #[test]
    fn test_area() {
        let mut polygon = Polygon2::new();
        assert_eq!(polygon.area(), 0.0);
        polygon.push_ring([[0.0, 0.0], [3.0, 0.0], [3.0, 3.0], [0.0, 3.0]]);
        assert_eq!(polygon.area(), 9.0);
        polygon.push_ring([[1.0, 1.0], [1.0, 2.0], [2.0, 2.0], [2.0, 1.0]]);
        assert_eq!(polygon.area(), 8.0);

        // winding order should not matter
        let mut polygon = Polygon2::new();
        polygon.push_ring([[0.0, 0.0], [0.0, 3.0], [3.0, 3.0], [3.0, 0.0]]);
        assert_eq!(polygon.area(), 9.0);
        polygon.push_ring([[1.0, 1.0], [2.0, 1.0], [2.0, 2.0], [1.0, 2.0]]);
        assert_eq!(polygon.area(), 8.0);
    }
}
