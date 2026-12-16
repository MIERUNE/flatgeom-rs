mod reader;
mod writer;

use alloc::string::ToString;
use geozero::error::{GeozeroError, Result};
use geozero::{CoordDimensions, GeozeroGeometry};

fn dimensions<const D: usize>() -> CoordDimensions {
    CoordDimensions {
        z: D >= 3,
        m: D >= 4,
        ..CoordDimensions::xy()
    }
}

/// Converts coordinates to XY, XYZ or XYZM, filling missing ordinates with zero.
pub trait ToFlatgeom<const D: usize> {
    fn to_flatgeom(&self) -> Result<crate::Geometry<[f64; D]>>;
}

impl<const D: usize, T: GeozeroGeometry> ToFlatgeom<D> for T {
    fn to_flatgeom(&self) -> Result<crate::Geometry<[f64; D]>> {
        let mut writer = writer::FlatgeomWriter::<D>::new();
        self.process_geom(&mut writer)?;
        writer
            .into_geometry()
            .ok_or(GeozeroError::Geometry("Missing geometry".to_string()))
    }
}
