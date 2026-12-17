use alloc::{boxed::Box, vec::Vec};

use super::{
    Coord, MultiLineStringView, OffsetError,
    offsets::{extend_guarded, validate_offsets},
};

/// Read-only paths stored in two boxed slices. Use [`CompactPathsBuilder`] to
/// build paths incrementally or [`Self::try_from_raw`] to take over decoded buffers.
///
/// With no offsets, nonempty coordinates form one path and empty coordinates
/// mean no paths. Explicit offsets span the entire buffer and may repeat.
/// In particular, `[0, 0]` represents one empty path.
///
/// ```
/// use flatgeom::CompactPaths;
///
/// let points = Box::new([[1, 2], [3, 4], [5, 6]]);
/// let paths = CompactPaths::try_from_raw(points, Box::new([0, 2, 3]))?;
/// assert_eq!(paths.iter().next(), Some(&[[1, 2], [3, 4]][..]));
/// assert_eq!(paths.bounds(), Some(([1, 2], [5, 6])));
/// # Ok::<(), flatgeom::OffsetError>(())
/// ```
#[derive(Debug, Clone)]
pub struct CompactPaths<T: Coord> {
    coords: Box<[T]>,
    offsets: Box<[u32]>,
}

impl<T: Coord> Default for CompactPaths<T> {
    fn default() -> Self {
        Self {
            coords: Box::default(),
            offsets: Box::default(),
        }
    }
}

impl<T: Coord> PartialEq for CompactPaths<T> {
    fn eq(&self, other: &Self) -> bool {
        self.as_view() == other.as_view()
    }
}

impl<T: Coord> CompactPaths<T> {
    /// Validate the offsets once and keep both allocations as supplied.
    pub fn try_from_raw(coords: Box<[T]>, offsets: Box<[u32]>) -> Result<Self, OffsetError> {
        CompactPathsView::try_from_raw(&coords, &offsets)?;
        Ok(Self { coords, offsets })
    }

    /// Return the original buffers, preserving implicit or explicit offsets.
    pub fn into_raw(self) -> (Box<[T]>, Box<[u32]>) {
        (self.coords, self.offsets)
    }

    /// Borrow the validated buffers in constant time.
    pub fn as_view(&self) -> CompactPathsView<'_, T> {
        CompactPathsView {
            coords: &self.coords,
            offsets: &self.offsets,
        }
    }

    /// All coordinates in path order.
    pub fn coords(&self) -> &[T] {
        &self.coords
    }

    /// Stored path boundaries. May be empty for a single path.
    pub fn offsets(&self) -> &[u32] {
        &self.offsets
    }

    /// Number of paths, including empty paths.
    pub fn len(&self) -> usize {
        self.as_view().len()
    }

    /// Whether there are no paths.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Borrow each path in order, including empty paths.
    pub fn iter(&self) -> impl DoubleEndedIterator<Item = &[T]> + ExactSizeIterator + Clone {
        self.as_view().iter()
    }

    super::bounds::bounds_methods!(self, self.coords(), pub);
}

impl<T: Coord, P: IntoIterator<Item = T>> FromIterator<P> for CompactPaths<T> {
    fn from_iter<I: IntoIterator<Item = P>>(paths: I) -> Self {
        let mut builder = CompactPathsBuilder::new();
        for path in paths {
            builder.push(path);
        }
        builder.finish()
    }
}

/// A validated borrow of the compact path representation used by [`CompactPaths`].
#[derive(Debug, Clone, Copy)]
pub struct CompactPathsView<'a, T: Coord> {
    coords: &'a [T],
    offsets: &'a [u32],
}

// Explicit and implicit boundaries can describe the same paths.
impl<T: Coord> PartialEq for CompactPathsView<'_, T> {
    fn eq(&self, other: &Self) -> bool {
        self.len() == other.len() && self.iter().eq(other.iter())
    }
}

impl<'a, T: Coord> CompactPathsView<'a, T> {
    /// Validate a complete buffer without copying it. Explicit offsets must
    /// start at zero, never decrease and end at the coordinate count.
    pub fn try_from_raw(coords: &'a [T], offsets: &'a [u32]) -> Result<Self, OffsetError> {
        if !offsets.is_empty() {
            validate_offsets(coords.len(), offsets, "line_offsets")?;
        }
        Ok(Self { coords, offsets })
    }

    /// All coordinates in path order.
    pub fn coords(&self) -> &'a [T] {
        self.coords
    }

    /// Stored path boundaries. May be empty for a single path.
    pub fn offsets(&self) -> &'a [u32] {
        self.offsets
    }

    /// Number of paths, including empty paths.
    pub fn len(&self) -> usize {
        if self.offsets.is_empty() {
            usize::from(!self.coords.is_empty())
        } else {
            self.offsets.len() - 1
        }
    }

    /// Whether there are no paths.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Borrow each path without revalidating offsets.
    pub fn iter(self) -> impl DoubleEndedIterator<Item = &'a [T]> + ExactSizeIterator + Clone + 'a {
        (0..self.len()).map(move |i| {
            if self.offsets.is_empty() {
                self.coords
            } else {
                &self.coords[self.offsets[i] as usize..self.offsets[i + 1] as usize]
            }
        })
    }

    /// Borrow the paths with explicit line offsets, without a heap allocation.
    /// An implicit single path uses `single` for its two boundaries. Returns
    /// an error if its end cannot be represented as a `u32`.
    ///
    /// ```
    /// use flatgeom::{CompactPathsView, MultiLineString, MultiLineStringRef};
    /// let paths = CompactPathsView::try_from_raw(&[[1, 2], [3, 4]], &[])?;
    /// let mut single = [0; 2];
    /// let lines = paths.try_as_multi_line_string(&mut single)?;
    /// let mut out = MultiLineString::new();
    /// lines.extend_transformed(&mut out, |&[x, y]| [x as f32, y as f32]);
    /// assert_eq!(out.line_offsets(), &[0, 2]);
    /// # Ok::<(), flatgeom::OffsetError>(())
    /// ```
    pub fn try_as_multi_line_string(
        self,
        single: &'a mut [u32; 2],
    ) -> Result<MultiLineStringView<'a, T>, OffsetError> {
        let offsets = if !self.offsets.is_empty() {
            self.offsets
        } else if self.coords.is_empty() {
            &[0][..]
        } else {
            let end = u32::try_from(self.coords.len())
                .map_err(|_| OffsetError::new("line_offsets", "coordinate count exceeds u32"))?;
            *single = [0, end];
            &single[..]
        };
        Ok(MultiLineStringView::from_raw_unchecked(
            self.coords,
            offsets,
        ))
    }

    super::bounds::bounds_methods!(self, self.coords(), pub);
}

/// Builds [`CompactPaths`] without allocating offsets for a single nonempty path.
///
/// ```
/// use flatgeom::CompactPathsBuilder;
///
/// let mut paths = CompactPathsBuilder::new();
/// paths.push([[1, 2], [3, 4]]);
/// assert!(paths.as_view().offsets().is_empty());
/// paths.push([]);
/// assert_eq!(paths.finish().offsets(), &[0, 2, 2]);
/// ```
#[derive(Debug)]
pub struct CompactPathsBuilder<T: Coord> {
    coords: Vec<T>,
    offsets: Vec<u32>,
}

impl<T: Coord> Default for CompactPathsBuilder<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: Coord> CompactPathsBuilder<T> {
    /// Start with no paths or allocations.
    pub const fn new() -> Self {
        Self {
            coords: Vec::new(),
            offsets: Vec::new(),
        }
    }

    /// Append one path. Empty paths count towards the number of paths.
    ///
    /// # Panics
    /// Panics if the resulting coordinate count would exceed `u32::MAX`.
    pub fn push(&mut self, path: impl IntoIterator<Item = T>) {
        let start = self.coords.len();
        let path = path.into_iter();
        if start == 0 {
            self.coords.reserve_exact(path.size_hint().0);
        }
        extend_guarded(&mut self.coords, path);
        let Ok(end) = u32::try_from(self.coords.len()) else {
            self.coords.truncate(start);
            panic!("coordinate offset exceeds u32");
        };
        if self.offsets.is_empty() {
            if start == 0 && end != 0 {
                return;
            }
            self.offsets.push(0);
            if start != 0 {
                self.offsets.push(start as u32);
            }
        }
        self.offsets.push(end);
    }

    /// Borrow the paths built so far without copying or revalidating them.
    pub fn as_view(&self) -> CompactPathsView<'_, T> {
        CompactPathsView {
            coords: &self.coords,
            offsets: &self.offsets,
        }
    }

    /// Remove all paths while retaining both allocations for reuse.
    pub fn clear(&mut self) {
        self.coords.clear();
        self.offsets.clear();
    }

    /// Freeze both buffers. Converting the vectors to boxed slices may
    /// reallocate them if they have spare capacity.
    pub fn finish(self) -> CompactPaths<T> {
        CompactPaths {
            coords: self.coords.into_boxed_slice(),
            offsets: self.offsets.into_boxed_slice(),
        }
    }
}
