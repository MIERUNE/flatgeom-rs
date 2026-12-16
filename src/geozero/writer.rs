use alloc::vec::Vec;

use geozero::error::Result;
use geozero::{CoordDimensions, GeomProcessor};

use crate::{
    Geometry, GeometryCollection, LineString, MultiLineString, MultiPoint, MultiPolygon,
    MultiPolygonRef, Point, Polygon,
};

pub struct FlatgeomWriter<const D: usize> {
    geoms: Vec<Geometry<[f64; D]>>,
    collections: Vec<Vec<Geometry<[f64; D]>>>, // stack of GeometryCollection (nested)
    current: Option<Geometry<[f64; D]>>,
    coords: Vec<[f64; D]>,
}

impl<const D: usize> FlatgeomWriter<D> {
    pub fn new() -> Self {
        if D < 2 {
            panic!("Dimension must be at least 2")
        }
        Self {
            geoms: Vec::with_capacity(1),
            collections: Vec::with_capacity(1),
            current: None,
            coords: Vec::new(),
        }
    }

    pub fn into_geometry(mut self) -> Option<Geometry<[f64; D]>> {
        match self.geoms.len() {
            0 => None,
            1 => Some(self.geoms.pop().unwrap()),
            _ => Some(Geometry::GeometryCollection(GeometryCollection::from_vec(
                self.geoms,
            ))),
        }
    }
}

impl<const D: usize> Default for FlatgeomWriter<D> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const D: usize> FlatgeomWriter<D> {
    fn start_geometry(&mut self, geom: Geometry<[f64; D]>) {
        match geom {
            Geometry::GeometryCollection(gc) => {
                self.collections.push(gc.0);
            }
            geom => {
                self.current = Some(geom);
            }
        }
    }

    fn finish_coords(&mut self, idx: usize) {
        if let Some(geom) = self.current.as_mut() {
            let mut iter = self.coords.iter().copied();
            match geom {
                Geometry::Point(p) => {
                    if let Some(c) = iter.next() {
                        *p = Point::new(c);
                    }
                }
                Geometry::MultiPoint(mp) => mp.extend(iter),
                Geometry::LineString(ls) => ls.extend(iter),
                Geometry::MultiLineString(mls) => mls.push_line_string(iter),
                Geometry::Polygon(poly) => poly.push_ring(iter),
                Geometry::MultiPolygon(mpoly) => {
                    if idx == 0 {
                        mpoly.push_exterior(iter);
                    } else {
                        mpoly.push_interior(iter);
                    }
                }
                _ => {}
            }
        }
        self.coords.clear();
    }

    fn finish_geometry(&mut self) {
        if let Some(last) = self.collections.last_mut() {
            last.push(self.current.take().unwrap());
        } else {
            self.geoms.push(self.current.take().unwrap());
        }
    }
}

impl<const D: usize> GeomProcessor for FlatgeomWriter<D> {
    fn dimensions(&self) -> CoordDimensions {
        super::dimensions::<D>()
    }

    fn xy(&mut self, x: f64, y: f64, _idx: usize) -> Result<()> {
        let mut coord = [0.; D];
        coord[0] = x;
        coord[1] = y;
        self.coords.push(coord);
        Ok(())
    }

    fn coordinate(
        &mut self,
        x: f64,
        y: f64,
        z: Option<f64>,
        m: Option<f64>,
        _t: Option<f64>,
        _tm: Option<u64>,
        _idx: usize,
    ) -> Result<()> {
        let mut coord = [0.; D];
        coord[0] = x;
        coord[1] = y;
        if D >= 3 {
            coord[2] = z.unwrap_or_default();
        }
        if D >= 4 {
            coord[3] = m.unwrap_or_default();
        }
        self.coords.push(coord);
        Ok(())
    }

    fn geometrycollection_begin(&mut self, _size: usize, _idx: usize) -> Result<()> {
        self.start_geometry(Geometry::GeometryCollection(GeometryCollection::new()));
        Ok(())
    }

    fn geometrycollection_end(&mut self, _idx: usize) -> Result<()> {
        let Some(collection) = self.collections.pop() else {
            panic!("collection stack underflow");
        };
        self.current = Some(Geometry::GeometryCollection(GeometryCollection::from_vec(
            collection,
        )));
        self.finish_geometry();
        Ok(())
    }

    fn point_begin(&mut self, _idx: usize) -> Result<()> {
        self.start_geometry(Geometry::Point(Point::new([0.; D])));
        Ok(())
    }

    fn point_end(&mut self, idx: usize) -> Result<()> {
        self.finish_coords(idx);
        self.finish_geometry();
        Ok(())
    }

    fn multipoint_begin(&mut self, _size: usize, _idx: usize) -> Result<()> {
        self.start_geometry(Geometry::MultiPoint(MultiPoint::new()));
        Ok(())
    }

    fn linestring_begin(&mut self, tagged: bool, _size: usize, _idx: usize) -> Result<()> {
        if tagged {
            self.start_geometry(Geometry::LineString(LineString::new()));
        }
        Ok(())
    }

    fn multilinestring_begin(&mut self, _size: usize, _idx: usize) -> Result<()> {
        self.start_geometry(Geometry::MultiLineString(MultiLineString::new()));
        Ok(())
    }

    fn polygon_begin(&mut self, tagged: bool, _size: usize, _idx: usize) -> Result<()> {
        if tagged {
            self.start_geometry(Geometry::Polygon(Polygon::new()));
        }
        Ok(())
    }

    fn multipolygon_begin(&mut self, _size: usize, _idx: usize) -> Result<()> {
        self.start_geometry(Geometry::MultiPolygon(MultiPolygon::new()));
        Ok(())
    }

    fn multipoint_end(&mut self, idx: usize) -> Result<()> {
        self.finish_coords(idx);
        self.finish_geometry();
        Ok(())
    }

    fn linestring_end(&mut self, tagged: bool, idx: usize) -> Result<()> {
        self.finish_coords(idx);
        if tagged {
            self.finish_geometry();
        }
        Ok(())
    }

    fn multilinestring_end(&mut self, _idx: usize) -> Result<()> {
        self.finish_geometry();
        Ok(())
    }

    fn polygon_end(&mut self, tagged: bool, idx: usize) -> Result<()> {
        if tagged {
            self.finish_geometry();
        } else if let Some(Geometry::MultiPolygon(multi)) = &mut self.current
            && multi.len() == idx
        {
            // No exterior ring was emitted to start this polygon.
            multi.push(&Polygon::new());
        }
        Ok(())
    }

    fn multipolygon_end(&mut self, _idx: usize) -> Result<()> {
        self.finish_geometry();
        Ok(())
    }
}
