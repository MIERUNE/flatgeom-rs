use crate::geometry::{
    Geometry, GeometryCollectionRef, LineString, LineStringRef, MultiLineString,
    MultiLineStringRef, MultiPoint, MultiPointRef, MultiPolygon, MultiPolygonRef, Point, PointRef,
    Polygon, PolygonRef,
};
use geozero::error::Result;
use geozero::{CoordDimensions, GeomProcessor, GeozeroGeometry};

macro_rules! impl_geozero {
    ($geometry:ident, $process:ident) => {
        impl<const D: usize> GeozeroGeometry for $geometry<[f64; D]> {
            fn dims(&self) -> CoordDimensions {
                super::dimensions::<D>()
            }

            fn process_geom<P: GeomProcessor>(&self, processor: &mut P) -> Result<()> {
                super::check_dimension::<D>()?;
                $process(self, processor, 0)
            }
        }
    };
}

impl_geozero!(Geometry, process_geometry);
impl_geozero!(Point, process_point);
impl_geozero!(MultiPoint, process_multipoint);
impl_geozero!(LineString, process_linestring);
impl_geozero!(MultiLineString, process_multilinestring);
impl_geozero!(Polygon, process_polygon);
impl_geozero!(MultiPolygon, process_multipolygon);

fn process_geometry<const D: usize>(
    geom: &Geometry<[f64; D]>,
    processor: &mut impl GeomProcessor,
    idx: usize,
) -> Result<()> {
    match geom {
        Geometry::GeometryCollection(gc) => {
            processor.geometrycollection_begin(gc.len(), idx)?;
            for (geom_idx, geom) in gc.iter().enumerate() {
                process_geometry(geom, processor, geom_idx)?;
            }
            processor.geometrycollection_end(idx)
        }
        Geometry::Point(geom) => process_point(geom, processor, idx),
        Geometry::MultiPoint(geom) => process_multipoint(geom, processor, idx),
        Geometry::LineString(geom) => process_linestring(geom, processor, idx),
        Geometry::MultiLineString(geom) => process_multilinestring(geom, processor, idx),
        Geometry::Polygon(geom) => process_polygon(geom, processor, idx),
        Geometry::MultiPolygon(geom) => process_multipolygon(geom, processor, idx),
    }
}

fn process_coord<const D: usize>(
    coord: &[f64; D],
    processor: &mut impl GeomProcessor,
    idx: usize,
) -> Result<()> {
    if D >= 3 && processor.multi_dim() {
        let dims = processor.dimensions();
        let z = dims.z.then_some(coord[2]);
        let m = (dims.m && D >= 4).then(|| coord[3]);
        processor.coordinate(coord[0], coord[1], z, m, None, None, idx)
    } else {
        processor.xy(coord[0], coord[1], idx)
    }
}

fn process_point<const D: usize>(
    geom: &Point<[f64; D]>,
    processor: &mut impl GeomProcessor,
    idx: usize,
) -> Result<()> {
    processor.point_begin(idx)?;
    process_coord(geom.coord(), processor, 0)?;
    processor.point_end(idx)
}

fn process_multipoint<const D: usize>(
    geom: &MultiPoint<[f64; D]>,
    processor: &mut impl GeomProcessor,
    idx: usize,
) -> Result<()> {
    processor.multipoint_begin(geom.len(), idx)?;
    for (i, coord) in geom.coords().iter().enumerate() {
        process_coord(coord, processor, i)?;
    }
    processor.multipoint_end(idx)
}

fn process_path<const D: usize>(
    coords: impl ExactSizeIterator<Item = [f64; D]>,
    processor: &mut impl GeomProcessor,
    tagged: bool,
    idx: usize,
) -> Result<()> {
    processor.linestring_begin(tagged, coords.len(), idx)?;
    for (i, coord) in coords.enumerate() {
        process_coord(&coord, processor, i)?;
    }
    processor.linestring_end(tagged, idx)
}

fn process_linestring<const D: usize>(
    geom: &LineString<[f64; D]>,
    processor: &mut impl GeomProcessor,
    idx: usize,
) -> Result<()> {
    process_path(geom.coords().iter().copied(), processor, true, idx)
}

fn process_multilinestring<const D: usize>(
    geom: &MultiLineString<[f64; D]>,
    processor: &mut impl GeomProcessor,
    idx: usize,
) -> Result<()> {
    processor.multilinestring_begin(geom.len(), idx)?;
    for (i, coords) in geom.iter_paths().enumerate() {
        process_path(coords.iter().copied(), processor, false, i)?;
    }
    processor.multilinestring_end(idx)
}

fn process_rings<const D: usize>(
    geom: &impl PolygonRef<[f64; D]>,
    processor: &mut impl GeomProcessor,
    tagged: bool,
    idx: usize,
) -> Result<()> {
    processor.polygon_begin(tagged, geom.len(), idx)?;
    for (i, ring) in geom.rings().enumerate() {
        process_path(ring.iter_closed(), processor, false, i)?;
    }
    processor.polygon_end(tagged, idx)
}

fn process_polygon<const D: usize>(
    geom: &Polygon<[f64; D]>,
    processor: &mut impl GeomProcessor,
    idx: usize,
) -> Result<()> {
    process_rings(geom, processor, true, idx)
}

fn process_multipolygon<const D: usize>(
    geom: &MultiPolygon<[f64; D]>,
    processor: &mut impl GeomProcessor,
    idx: usize,
) -> Result<()> {
    processor.multipolygon_begin(geom.len(), idx)?;
    for (i, polygon) in geom.iter().enumerate() {
        process_rings(&polygon, processor, false, i)?;
    }
    processor.multipolygon_end(idx)
}
