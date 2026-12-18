//! GeoZero conversion for XY, XYZ and XYZM coordinates.
//!
//! Both directions require at least two components (X and Y). When writing to
//! GeoZero, flatgeom sends the third and fourth components as Z and M if the
//! processor requests them. It omits any further components. When reading from
//! GeoZero, flatgeom fills missing components and all components beyond M with zero.

mod reader;
mod writer;

use alloc::string::ToString;
use geozero::error::{GeozeroError, Result};
use geozero::{CoordDimensions, GeozeroGeometry};

fn check_dimension<const D: usize>() -> Result<()> {
    if D < 2 {
        return Err(GeozeroError::Geometry(
            "GeoZero requires at least two coordinate components".to_string(),
        ));
    }
    Ok(())
}

fn dimensions<const D: usize>() -> CoordDimensions {
    CoordDimensions {
        z: D >= 3,
        m: D >= 4,
        ..CoordDimensions::xy()
    }
}

/// Converts a GeoZero geometry to a flatgeom geometry.
pub trait ToFlatgeom<const D: usize> {
    /// Reads up to X, Y, Z and M into each coordinate, filling remaining components with zero.
    ///
    /// # Errors
    ///
    /// Returns an error if `D < 2`, processing fails, or the source yields no geometry.
    fn to_flatgeom(&self) -> Result<crate::Geometry<[f64; D]>>;
}

impl<const D: usize, T: GeozeroGeometry> ToFlatgeom<D> for T {
    fn to_flatgeom(&self) -> Result<crate::Geometry<[f64; D]>> {
        let mut writer = writer::FlatgeomWriter::<D>::new()?;
        self.process_geom(&mut writer)?;
        writer
            .into_geometry()
            .ok_or(GeozeroError::Geometry("Missing geometry".to_string()))
    }
}
