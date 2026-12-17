//! Shared helpers for offset arrays used by jagged geometries
//! (`Polygon`, `MultiLineString`, `MultiPolygon`).

use alloc::vec::Vec;
use core::ops::Range;

/// Invalid boundaries in a raw coordinate or geometry buffer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OffsetError {
    array: &'static str,
    reason: &'static str,
}

impl OffsetError {
    /// Name of the invalid offset array.
    pub fn array(&self) -> &'static str {
        self.array
    }

    pub(super) fn new(array: &'static str, reason: &'static str) -> Self {
        Self { array, reason }
    }
}

impl core::fmt::Display for OffsetError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{} {}", self.array, self.reason)
    }
}

impl core::error::Error for OffsetError {}

/// Each part adds one end offset after the initial zero.
pub(super) fn offsets_with_capacity(parts: usize) -> Vec<u32> {
    let mut offsets = Vec::with_capacity(parts.checked_add(1).expect("offset capacity overflow"));
    offsets.push(0);
    offsets
}

// A single offset is an empty view at that position in the parent.
pub(super) fn coord_range(offsets: &[u32]) -> Range<usize> {
    match (offsets.first(), offsets.last()) {
        (Some(&start), Some(&end)) => start as usize..end as usize,
        _ => 0..0,
    }
}

pub(super) fn ranges(
    offsets: &[u32],
) -> impl DoubleEndedIterator<Item = Range<usize>> + ExactSizeIterator + Clone + '_ {
    offsets
        .windows(2)
        .map(|pair| pair[0] as usize..pair[1] as usize)
}

// A view may select a range inside a larger buffer using absolute offsets.
pub(super) fn validate_view(
    values_len: usize,
    offsets: &[u32],
    name: &'static str,
) -> Result<(), OffsetError> {
    let Some(&last) = offsets.last() else {
        return Err(OffsetError::new(name, "must contain at least one offset"));
    };
    if last as usize > values_len {
        return Err(OffsetError::new(name, "exceeds the buffer length"));
    }
    if offsets.windows(2).any(|a| a[0] > a[1]) {
        return Err(OffsetError::new(name, "must be non-decreasing"));
    }
    Ok(())
}

pub(super) fn validate_offsets(
    values_len: usize,
    offsets: &[u32],
    name: &'static str,
) -> Result<(), OffsetError> {
    validate_view(values_len, offsets, name)?;
    if offsets[0] != 0 {
        return Err(OffsetError::new(name, "must start with 0"));
    }
    if offsets.last().copied().map(|n| n as usize) != Some(values_len) {
        return Err(OffsetError::new(name, "must end with values length"));
    }
    Ok(())
}

/// Extends `coords` with the contents of `iter`, drops the trailing point if
/// it duplicates the first point of the just-added ring, and pushes the new
/// end offset onto `offsets`. Used by `Polygon::push_ring` and
/// `MultiPolygon::push_ring`.
pub(super) fn extend_ring_dedup_closing<T, I>(coords: &mut Vec<T>, offsets: &mut Vec<u32>, iter: I)
where
    T: PartialEq,
    I: IntoIterator<Item = T>,
{
    let head = coords.len();
    coords.extend(iter);
    let tail = coords.len();
    if tail > head + 2 && coords[head..head + 1] == coords[tail - 1..] {
        coords.truncate(tail - 1);
    }
    finish_part(coords, offsets, head);
}

pub(super) fn finish_part<T>(coords: &mut Vec<T>, offsets: &mut Vec<u32>, head: usize) {
    let Ok(end) = u32::try_from(coords.len()) else {
        coords.truncate(head);
        panic!("coordinate offset exceeds u32");
    };
    offsets.push(end);
}

/// Materializes a self-contained `(coords, offsets)` pair from a view's
/// possibly-absolute `offsets` over a parent buffer: copies just the slice
/// covered by `offsets`, and rebases the offsets to start at 0. Used by
/// `PolygonView::to_owned` and `MultiLineStringView::to_owned`.
pub(super) fn rebase_offsets<T: Copy>(coords: &[T], offsets: &[u32]) -> (Vec<T>, Vec<u32>) {
    let base = offsets.first().copied().unwrap_or(0);
    let last = offsets.last().copied().unwrap_or(0);
    let owned_coords = coords[base as usize..last as usize].to_vec();
    let owned_offsets: Vec<u32> = offsets.iter().map(|o| o - base).collect();
    (owned_coords, owned_offsets)
}

// =====================================================================
// serde helpers
// =====================================================================

/// Wraps an iterator of `u32` lengths so that it serializes as a flat
/// sequence of length values (without materializing a `Vec`).
#[cfg(feature = "serde")]
pub(super) struct OffsetLengths<I>(pub I);

#[cfg(feature = "serde")]
impl<I> serde::Serialize for OffsetLengths<I>
where
    I: Clone + ExactSizeIterator<Item = u32>,
{
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeSeq;

        let iter = self.0.clone();
        let mut seq = serializer.serialize_seq(Some(iter.len()))?;
        for len in iter {
            seq.serialize_element(&len)?;
        }
        seq.end()
    }
}

/// Reconstructs CSR-style offsets (`[0, l0, l0 + l1, ...]`) from a length
/// sequence, validating that the running total matches `values_len`.
#[cfg(feature = "serde")]
pub(super) fn offsets_from_lengths<E: serde::de::Error>(
    lengths: &[u32],
    values_len: usize,
    name: &str,
) -> Result<Vec<u32>, E> {
    let mut offsets = Vec::with_capacity(lengths.len() + 1);
    let mut acc = 0_u32;
    offsets.push(acc);
    for &len in lengths {
        acc = acc
            .checked_add(len)
            .ok_or_else(|| E::custom(format_args!("{name} overflow")))?;
        offsets.push(acc);
    }
    if acc as usize != values_len {
        return Err(E::custom(format_args!(
            "{name} total length {} does not match values length {}",
            acc, values_len
        )));
    }
    Ok(offsets)
}

// The cleared destination already contains its leading zero.
pub(super) fn append_relative(out: &mut Vec<u32>, offsets: &[u32]) {
    if let Some((&base, ends)) = offsets.split_first() {
        out.extend(ends.iter().map(|end| end - base));
    }
}
