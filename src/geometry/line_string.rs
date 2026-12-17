use crate::{Coord, Coord2d};
use alloc::vec::Vec;

/// Computer-friendly LineString
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LineString<T: Coord> {
    /// Coordinates of all points
    ///
    /// e.g. `[x0, y0, z0, x1, y1, z1, ...]`
    coords: Vec<T>,
}

pub type LineString2<C = f64> = LineString<[C; 2]>;
pub type LineString3<C = f64> = LineString<[C; 3]>;

/// Read-only borrowed view of a LineString.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LineStringView<'a, T: Coord> {
    coords: &'a [T],
}

#[cfg(feature = "serde")]
impl<T> serde::Serialize for LineStringView<'_, T>
where
    T: Coord + serde::Serialize,
{
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeStruct;

        let mut s = serializer.serialize_struct("LineString", 1)?;
        s.serialize_field("coords", self.coords)?;
        s.end()
    }
}

pub type LineStringView2<'a, C = f64> = LineStringView<'a, [C; 2]>;
pub type LineStringView3<'a, C = f64> = LineStringView<'a, [C; 3]>;

fn is_closed<T: Coord>(coords: &[T]) -> bool {
    coords.first() == coords.last()
}

/// Read-only abstraction over [`LineString`] and [`LineStringView`].
pub trait LineStringRef<T: Coord> {
    super::bounds::bounds_methods!(self, self.coords());

    /// Replace the output with transformed coordinates, reusing its buffers.
    fn transform_into<U: Coord>(&self, out: &mut LineString<U>, f: impl FnMut(&T) -> U) {
        out.clear();
        self.extend_transformed(out, f);
    }

    /// Append the transformed vertices to the end of the same line.
    fn extend_transformed<U: Coord>(&self, out: &mut LineString<U>, f: impl FnMut(&T) -> U) {
        super::offsets::extend_coords(&mut out.coords, self.coords(), f);
    }

    fn coords(&self) -> &[T];

    fn len(&self) -> usize {
        self.coords().len()
    }
    fn is_empty(&self) -> bool {
        self.coords().is_empty()
    }
    /// Returns true if the line is empty or its first and last coordinates
    /// compare equal. The comparison includes all coordinate components.
    fn is_closed(&self) -> bool {
        is_closed(self.coords())
    }
    fn iter<'a>(&'a self) -> impl Iterator<Item = T> + 'a
    where
        T: 'a,
    {
        self.coords().iter().cloned()
    }
    /// Repeats the first vertex only if the ring is open.
    fn iter_closed<'a>(&'a self) -> impl ExactSizeIterator<Item = T> + 'a
    where
        T: 'a,
    {
        let slice = self.coords();
        Iter {
            slice,
            pos: 0,
            close: !is_closed(slice),
        }
    }
    /// Returns true if this ring is counter-clockwise.
    fn is_ccw(&self) -> bool
    where
        T: Coord2d,
    {
        self.signed_ring_area() > 0.0
    }
    /// Returns true if this ring is clockwise.
    fn is_cw(&self) -> bool
    where
        T: Coord2d,
    {
        self.signed_ring_area() < 0.0
    }
    /// Calculates the unsigned area of this LineString as a ring.
    fn ring_area(&self) -> f64
    where
        T: Coord2d,
    {
        self.signed_ring_area().abs()
    }
    /// Calculates the signed area of this LineString as a ring.
    fn signed_ring_area(&self) -> f64
    where
        T: Coord2d,
    {
        signed_ring_area(self.coords())
    }
}

impl<T: Coord> LineStringRef<T> for LineString<T> {
    fn coords(&self) -> &[T] {
        &self.coords
    }
}

impl<T: Coord> LineStringRef<T> for LineStringView<'_, T> {
    fn coords(&self) -> &[T] {
        self.coords
    }
}

impl<T: Coord, R: LineStringRef<T> + ?Sized> LineStringRef<T> for &R {
    fn coords(&self) -> &[T] {
        (**self).coords()
    }
}

impl<'a, T: Coord> LineStringView<'a, T> {
    pub const fn from_raw(coords: &'a [T]) -> Self {
        Self { coords }
    }

    /// Materializes a self-contained owned `LineString` from this view.
    pub fn to_owned(&self) -> LineString<T> {
        LineString::from_raw(self.coords.to_vec())
    }
}

impl<'a, T: Coord> IntoIterator for &LineStringView<'a, T> {
    type Item = T;
    type IntoIter = Iter<'a, T>;
    fn into_iter(self) -> Self::IntoIter {
        Iter {
            slice: self.coords,
            pos: 0,
            close: false,
        }
    }
}

impl<T: Coord> LineString<T> {
    /// Creates an empty LineString.
    pub const fn new() -> Self {
        Self { coords: Vec::new() }
    }

    /// Creates an empty line with space for at least `coords` coordinates.
    pub fn with_capacity(coords: usize) -> Self {
        Self::from_raw(Vec::with_capacity(coords))
    }

    /// Reserves space for at least `additional` more coordinates.
    pub fn reserve(&mut self, additional: usize) {
        self.coords.reserve(additional);
    }

    /// Takes ownership of a coordinate buffer.
    pub fn from_raw(coords: Vec<T>) -> Self {
        Self { coords }
    }

    /// Returns the coordinate buffer without copying it.
    pub fn into_raw(self) -> Vec<T> {
        self.coords
    }

    /// Borrows the coordinates for in-place editing.
    pub fn coords_mut(&mut self) -> &mut [T] {
        &mut self.coords
    }

    /// Appends a point to the LineString.
    pub fn push(&mut self, coord: T) {
        self.coords.push(coord);
    }

    /// Extends the LineString with coordinates.
    pub fn extend<I: IntoIterator<Item = T>>(&mut self, iter: I) {
        self.coords.extend(iter);
    }

    /// Removes all points from the LineString.
    pub fn clear(&mut self) {
        self.coords.clear();
    }

    /// Create a new LineString by applying the given transformation to all coordinates.
    pub fn transform<T2: Coord>(&self, f: impl FnMut(&T) -> T2) -> LineString<T2> {
        LineString {
            coords: self.coords.iter().map(f).collect(),
        }
    }

    /// Replace the output with transformed coordinates, reusing its buffers.
    pub fn transform_into<U: Coord>(&self, out: &mut LineString<U>, f: impl FnMut(&T) -> U) {
        LineStringRef::transform_into(self, out, f);
    }

    /// Applies the given transformation to all coordinates in the LineString.
    pub fn transform_in_place(&mut self, mut f: impl FnMut(&T) -> T) {
        self.coords.iter_mut().for_each(|c| {
            *c = f(c);
        });
    }

    /// Reverses the coordinates in the LineString.
    pub fn reverse(&mut self) {
        self.coords.reverse();
    }

    /// Reverses the ring's winding, keeping the first vertex and any closing vertex in place.
    pub fn reverse_ring(&mut self) {
        let len = self.coords.len();
        if len > 1 {
            let end = len - usize::from(self.is_closed());
            self.coords[1..end].reverse();
        }
    }
}

fn signed_ring_area<T: Coord2d>(coords: &[T]) -> f64 {
    let [origin, second, rest @ ..] = coords else {
        return 0.0;
    };
    // Translate to the first vertex to avoid cancellation at large coordinates.
    let (x0, y0) = origin.xy();
    let relative = |c: &T| {
        let (x, y) = c.xy();
        (x - x0, y - y0)
    };
    let mut area = 0.0;
    let mut prev = relative(second);
    for coord in rest {
        let xy = relative(coord);
        area += (prev.0 * xy.1) - (prev.1 * xy.0);
        prev = xy;
    }
    area / 2.0
}

impl<T: Coord> AsRef<[T]> for LineString<T> {
    fn as_ref(&self) -> &[T] {
        &self.coords
    }
}

impl<'a, T: Coord> IntoIterator for &'a LineString<T> {
    type Item = T;
    type IntoIter = Iter<'a, T>;

    fn into_iter(self) -> Self::IntoIter {
        Iter {
            slice: &self.coords,
            pos: 0,
            close: false,
        }
    }
}

pub struct Iter<'a, T: Coord> {
    slice: &'a [T],
    pos: usize,
    close: bool,
}

impl<'a, T: Coord> Iterator for Iter<'a, T> {
    type Item = T;

    fn next(&mut self) -> Option<Self::Item> {
        if let Some(&coord) = self.slice.get(self.pos) {
            self.pos += 1;
            Some(coord)
        } else if self.close {
            self.close = false;
            Some(self.slice[0])
        } else {
            None
        }
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let remaining = self.slice.len() - self.pos + usize::from(self.close);
        (remaining, Some(remaining))
    }
}

impl<T: Coord> ExactSizeIterator for Iter<'_, T> {}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;
    use alloc::vec::Vec;

    #[test]
    fn test_line_basic() {
        let mut line: LineString2 = LineString2::from_raw(
            (0..4)
                .map(|v| [v as f64, v as f64])
                .collect::<Vec<[f64; 2]>>(),
        );
        assert_eq!(line.len(), 4);
        assert!(!line.is_empty());
        for (i, coord) in line.iter().enumerate() {
            match i {
                0 => assert_eq!(coord, [0., 0.]),
                1 => assert_eq!(coord, [1., 1.]),
                2 => assert_eq!(coord, [2., 2.]),
                3 => assert_eq!(coord, [3., 3.]),
                _ => unreachable!(),
            }
        }

        line.clear();
        assert_eq!(line.len(), 0);
        assert!(line.is_empty());

        line.push([0., 1.]);
        assert_eq!(line.len(), 1);
        for _c in &line {}
    }

    #[test]
    fn test_line_empty() {
        let line: LineString2 = LineString2::new();
        assert_eq!(line.len(), 0);
        assert!(line.is_empty());
        assert_eq!(line.iter().count(), 0);
    }

    #[test]
    fn test_line_empty_iter_closed() {
        let line: LineString2 = LineString2::new();
        assert_eq!(line.iter_closed().count(), 0);
    }

    #[test]
    fn explicit_ring_closure_survives_iteration_and_reversal() {
        let mut line = LineString::from_raw(vec![1, 2, 3, 1]);
        assert!(line.iter_closed().eq([1, 2, 3, 1]));
        line.reverse_ring();
        assert_eq!(line.coords(), &[1, 3, 2, 1]);
    }

    #[test]
    fn small_ring_far_from_origin_keeps_its_winding() {
        let (x, y) = (15_500_000., 4_250_000.);
        let d = 0.01;
        let mut square =
            LineString2::from_raw(vec![[x, y], [x + d, y], [x + d, y + d], [x, y + d]]);
        assert!((square.signed_ring_area() - d * d).abs() < 1e-10);
        assert!(square.is_ccw());
        square.reverse_ring();
        assert!(square.is_cw());
    }

    #[test]
    fn test_line_close() {
        let line: LineString2 = LineString2::from_raw(
            (0..3)
                .map(|v| [v as f64, v as f64])
                .collect::<Vec<[f64; 2]>>(),
        );
        assert_eq!(line.len(), 3);
        assert!(!line.is_empty());
        for (i, coord) in line.iter_closed().enumerate() {
            match i {
                0 => assert_eq!(coord, [0., 0.]),
                1 => assert_eq!(coord, [1., 1.]),
                2 => assert_eq!(coord, [2., 2.]),
                3 => assert_eq!(coord, [0., 0.]),
                _ => unreachable!(),
            }
        }
    }

    #[test]
    fn test_transform() {
        {
            let line = LineString2::from_raw(vec![[0., 0.], [5., 0.], [5., 5.], [0., 5.]]);
            let new_line = line.transform(|[x, y]| [x + 2., y + 1.]);
            assert_eq!(new_line.coords(), [[2., 1.], [7., 1.], [7., 6.], [2., 6.]]);
        }

        {
            let mut line = LineString2::from_raw([[0., 0.], [5., 0.], [5., 5.], [0., 5.]].to_vec());
            line.transform_in_place(|[x, y]| [x + 2., y + 1.]);
            assert_eq!(line.coords(), [[2., 1.], [7., 1.], [7., 6.], [2., 6.]]);
        }
    }

    #[test]
    fn test_winding_order() {
        let line = LineString2::from_raw(vec![[0.0, 0.0], [3.0, 0.0], [3.0, 3.0], [0.0, 3.0]]);
        assert!(line.is_ccw());
        assert!(!line.is_cw());

        let line = LineString2::from_raw(vec![[0.0, 0.0], [0.0, 3.0], [3.0, 3.0], [3.0, 0.0]]);
        assert!(!line.is_ccw());
        assert!(line.is_cw());

        let line = LineString2::from_raw(vec![[0.0, 0.0], [0.0, 0.0]]);
        assert!(!line.is_ccw());
        assert!(!line.is_cw());
    }

    #[test]
    fn test_reverse() {
        let mut line = LineString2::from_raw(vec![
            [0.0, 0.0],
            [3.0, 0.0],
            [3.0, 1.0],
            [3.0, 3.0],
            [1.0, 3.0],
            [0.0, 3.0],
        ]);
        line.reverse();
        assert_eq!(
            line.coords(),
            vec![
                [0.0, 3.0],
                [1.0, 3.0],
                [3.0, 3.0],
                [3.0, 1.0],
                [3.0, 0.0],
                [0.0, 0.0]
            ]
        );

        let mut line = LineString2::from_raw(vec![
            [0.0, 0.0],
            [3.0, 0.0],
            [6.0, 0.0],
            [6.0, 3.0],
            [3.0, 3.0],
        ]);
        line.reverse();
        assert_eq!(
            line.coords(),
            vec![[3.0, 3.0], [6.0, 3.0], [6.0, 0.0], [3.0, 0.0], [0.0, 0.0]]
        );
    }

    #[test]
    fn test_ring_reverse() {
        let mut line = LineString2::from_raw(vec![
            [0.0, 0.0],
            [3.0, 0.0],
            [3.0, 1.0],
            [3.0, 3.0],
            [1.0, 3.0],
            [0.0, 3.0],
        ]);
        line.reverse_ring();
        assert_eq!(
            line.coords(),
            vec![
                [0.0, 0.0],
                [0.0, 3.0],
                [1.0, 3.0],
                [3.0, 3.0],
                [3.0, 1.0],
                [3.0, 0.0]
            ]
        );

        let mut line = LineString2::from_raw(vec![
            [0.0, 0.0],
            [3.0, 0.0],
            [6.0, 0.0],
            [6.0, 3.0],
            [3.0, 3.0],
        ]);
        line.reverse_ring();
        assert_eq!(
            line.coords(),
            vec![[0.0, 0.0], [3.0, 3.0], [6.0, 3.0], [6.0, 0.0], [3.0, 0.0]]
        );
    }
}
