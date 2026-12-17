use super::CoordNum;

// Keep the methods on the existing reference traits so generic callers and
// borrowed views use the same implementation as owned geometries.
macro_rules! bounds_methods {
    ($this:ident, $coords:expr $(, $vis:vis)?) => {
        /// Returns the component-wise minimum and maximum of the selected coordinates.
        /// Returns `None` for an empty coordinate slice or a NaN component.
        $($vis)? fn bounds<S: crate::CoordNum, const N: usize>(&self) -> Option<([S; N], [S; N])>
        where
            T: Into<[S; N]>,
            Self: Sized,
        {
            self.bounds_by(|&p| p.into())
        }

        /// Computes bounds after mapping coordinates in storage order, without
        /// allocating a transformed geometry. The mapping can change the dimension.
        /// Returns `None` for empty input or the first unordered component (NaN).
        $($vis)? fn bounds_by<S: crate::CoordNum, const N: usize>(
            &$this,
            f: impl FnMut(&T) -> [S; N],
        ) -> Option<([S; N], [S; N])>
        where
            Self: Sized,
        {
            super::bounds::bounds_by($coords, f)
        }
    };
}

pub(super) use bounds_methods;

pub(super) fn bounds_by<T, S: CoordNum, const N: usize>(
    coords: &[T],
    f: impl FnMut(&T) -> [S; N],
) -> Option<([S; N], [S; N])> {
    let mut points = coords.iter().map(f);
    let mut min = points.next()?;
    let mut max = min;
    for v in &min {
        v.partial_cmp(v)?;
    }
    for p in points {
        for i in 0..N {
            if p[i].partial_cmp(&min[i])?.is_lt() {
                min[i] = p[i];
            } else if p[i] > max[i] {
                max[i] = p[i];
            }
        }
    }
    Some((min, max))
}
