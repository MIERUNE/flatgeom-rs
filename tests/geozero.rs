//! Testing mutual conversion between geo_types and our MultiPolygon
#![cfg(feature = "geozero")]

use flatgeom::{
    Geometry2, Geometry3, GeometryCollectionRef, LineString2, LineString3, LineStringRef,
    MultiLineString2, MultiLineString3, MultiLineStringRef, MultiPoint2, MultiPoint3,
    MultiPointRef, MultiPolygon2, MultiPolygon3, MultiPolygonRef, Point2, PointRef, Polygon2,
    Polygon3, PolygonRef, geozero::ToFlatgeom,
};

use geozero::{GeomProcessor, GeozeroGeometry, ToGeo};

#[test]
fn ring_sizes_include_exactly_one_closing_vertex() {
    #[derive(Default)]
    struct Rings(Vec<(usize, usize)>);

    impl GeomProcessor for Rings {
        fn linestring_begin(
            &mut self,
            _: bool,
            size: usize,
            _: usize,
        ) -> geozero::error::Result<()> {
            self.0.push((size, 0));
            Ok(())
        }

        fn xy(&mut self, _: f64, _: f64, _: usize) -> geozero::error::Result<()> {
            self.0.last_mut().unwrap().1 += 1;
            Ok(())
        }
    }

    let (a, b, c) = ([0., 0.], [1., 0.], [0., 1.]);
    let polygon = Polygon2::from_raw(vec![a, b, c, a, b, c, a], vec![0, 3, 7, 7]);
    let mut multi = MultiPolygon2::new();
    multi.push(&polygon);
    let mut rings = Rings::default();
    polygon.process_geom(&mut rings).unwrap();
    multi.process_geom(&mut rings).unwrap();
    assert_eq!(rings.0, [(4, 4), (4, 4), (0, 0)].repeat(2));
}

#[test]
fn multipolygon_keeps_empty_polygons() {
    let mut multi = MultiPolygon2::new();
    multi.push(&Polygon2::new());
    multi.push_exterior([[0., 0.], [1., 0.], [0., 1.]]);
    multi.push(&Polygon2::new());
    let Geometry2::MultiPolygon(result) = multi.to_flatgeom().unwrap() else {
        panic!("expected MultiPolygon");
    };
    assert_eq!(result, multi);
}

#[test]
fn xyzm_output_respects_requested_dimensions() {
    use geozero::{CoordDimensions, ToWkt};

    let point = flatgeom::Point::new([1., 2., 3., 4.]);
    for (dims, expected) in [
        (CoordDimensions::xy(), "POINT(1 2)"),
        (CoordDimensions::xyz(), "POINT(1 2 3)"),
        (CoordDimensions::xym(), "POINT(1 2 4)"),
        (CoordDimensions::xyzm(), "POINT(1 2 3 4)"),
    ] {
        assert_eq!(point.to_wkt_ndim(dims).unwrap(), expected);
    }
}

#[test]
fn xyzm_roundtrip() {
    use flatgeom::{Geometry, Point};

    let coord = [1., 2., 3., 4.];
    let point = Point::new(coord);
    assert!(point.dims().z && point.dims().m);
    assert!(!Point2::new([1., 2.]).dims().z);
    let geom = Geometry::Point(point);
    assert!(geom.dims().z && geom.dims().m);
    let Geometry::<[f64; 4]>::Point(result) = geom.to_flatgeom().unwrap() else {
        panic!("expected Point");
    };
    assert_eq!(result.coord(), &coord);
}

#[test]
fn multipolygon() {
    let mut mpoly = MultiPolygon2::new();
    // 1st polygon
    let mut poly1 = Polygon2::new();
    poly1.push_ring([[0., 0.], [5., 0.], [5., 5.], [0., 5.]]); // exterior
    poly1.push_ring([[1., 1.], [2., 1.], [2., 2.], [1., 2.]]); // interior
    poly1.push_ring([[3., 3.], [4., 3.], [4., 4.], [3., 4.]]); // interior
    mpoly.push(&poly1);

    // 2nd polygon
    let mut poly2 = Polygon2::new();
    poly2.push_ring([[4., 0.], [7., 0.], [7., 3.], [4., 3.]]); // exterior
    poly2.push_ring([[5., 1.], [6., 1.], [6., 2.], [5., 2.]]); // interior
    mpoly.push(&poly2);

    // 3rd polygon
    let mut poly3 = Polygon2::new();
    poly3.push_ring([[4., 0.], [7., 0.], [7., 3.], [4., 3.]]); // exterior
    mpoly.push(&poly3);

    // Conversion
    let Ok(geo) = mpoly.to_geo() else {
        panic!("Conversion failed");
    };
    match &geo {
        geo_types::Geometry::MultiPolygon(geo_mpoly) => {
            assert_eq!(geo_mpoly.0.len(), 3);
            assert_eq!(geo_mpoly.0[0].exterior().0.len(), 5); // ring must be closed
            assert_eq!(geo_mpoly.0[0].interiors().len(), 2);
        }
        _ => panic!("Geometry type must be MultiPolygon"),
    };

    // Inversion
    let Ok(flat): geozero::error::Result<Geometry2> = geo.to_flatgeom() else {
        panic!("Conversion failed");
    };
    match &flat {
        flatgeom::Geometry::MultiPolygon(mpoly) => {
            assert_eq!(mpoly.len(), 3);
        }
        _ => panic!("MultiPolygon is expected"),
    }
}

#[test]
fn multipolygon3d() {
    let mut mpoly = MultiPolygon3::new();
    // 1st polygon
    let mut poly1 = Polygon3::new();
    poly1.push_ring([[0., 0., 0.], [5., 0., 0.], [5., 5., 0.], [0., 5., 0.]]); // exterior
    poly1.push_ring([[1., 1., 0.], [2., 1., 0.], [2., 2., 0.], [1., 2., 0.]]); // interior
    poly1.push_ring([[3., 3., 0.], [4., 3., 0.], [4., 4., 0.], [3., 4., 0.]]); // interior
    mpoly.push(&poly1);

    // 2nd polygon
    let mut poly2 = Polygon3::new();
    poly2.push_ring([[4., 0., 0.], [7., 0., 0.], [7., 3., 0.], [4., 3., 0.]]); // exterior
    poly2.push_ring([[5., 1., 0.], [6., 1., 0.], [6., 2., 0.], [5., 2., 0.]]); // interior
    mpoly.push(&poly2);

    // 3rd polygon
    let mut poly3 = Polygon3::new();
    poly3.push_ring([[4., 0., 0.], [7., 0., 0.], [7., 3., 0.], [4., 3., 0.]]); // exterior
    mpoly.push(&poly3);

    let Ok(flat): geozero::error::Result<Geometry3> = mpoly.to_flatgeom() else {
        panic!("Conversion failed");
    };
    match &flat {
        flatgeom::Geometry::MultiPolygon(mpoly) => {
            assert_eq!(mpoly.len(), 3);
        }
        _ => panic!("MultiPolygon is expected"),
    }
}

#[test]
fn polygon() {
    let mut poly = Polygon2::new();
    poly.push_ring([[0., 0.], [5., 0.], [5., 5.], [0., 5.]]); // exterior
    poly.push_ring([[1., 1.], [2., 1.], [2., 2.], [1., 2.]]); // interior
    poly.push_ring([[3., 3.], [4., 3.], [4., 4.], [3., 4.]]); // interior

    // Conversion
    let Ok(geo) = poly.to_geo() else {
        panic!("Conversion failed");
    };
    match &geo {
        geo_types::Geometry::Polygon(geo_poly) => {
            assert_eq!(geo_poly.exterior().0.len(), 5); // ring must be closed
            assert_eq!(geo_poly.interiors().len(), 2);
        }
        _ => panic!("Geometry type must be Polygon"),
    }

    // Inversion
    let Ok(flat): geozero::error::Result<Geometry2> = geo.to_flatgeom() else {
        panic!("Conversion failed");
    };
    match &flat {
        flatgeom::Geometry::Polygon(poly) => {
            assert_eq!(poly.len(), 3);
        }
        _ => panic!("Polygon is expected"),
    }
}

#[test]
fn polygon3d() {
    let mut poly = Polygon3::new();
    poly.push_ring([[0., 0., 0.], [5., 0., 0.], [5., 5., 0.], [0., 5., 0.]]); // exterior
    poly.push_ring([[1., 1., 0.], [2., 1., 0.], [2., 2., 0.], [1., 2., 0.]]); // interior
    poly.push_ring([[3., 3., 0.], [4., 3., 0.], [4., 4., 0.], [3., 4., 0.]]); // interior

    let Ok(flat): geozero::error::Result<Geometry3> = poly.to_flatgeom() else {
        panic!("Conversion failed");
    };
    match &flat {
        flatgeom::Geometry::Polygon(poly) => {
            assert_eq!(poly.len(), 3);
        }
        _ => panic!("Polygon is expected"),
    }
}

#[test]
fn multilinestring() {
    let mut mls = MultiLineString2::new();
    mls.push_line_string([[0., 0.], [5., 0.], [5., 5.], [0., 5.]]);
    mls.push_line_string([[1., 0.], [5., 0.], [5., 5.], [0., 5.]]);
    mls.push_line_string([[2., 0.], [5., 0.], [5., 5.], [0., 5.]]);

    // Conversion
    let Ok(geo) = mls.to_geo() else {
        panic!("Conversion failed");
    };
    match &geo {
        geo_types::Geometry::MultiLineString(geo_mls) => {
            assert_eq!(geo_mls.0.len(), 3); // ring must be closed
            assert_eq!(geo_mls.0[0].0.len(), 4); // ring must be closed
        }
        _ => panic!("Geometry type must be MultiLineString"),
    }

    // Inversion
    let Ok(flat): geozero::error::Result<Geometry2> = geo.to_flatgeom() else {
        panic!("Conversion failed");
    };
    match &flat {
        flatgeom::Geometry::MultiLineString(poly) => {
            assert_eq!(poly.len(), 3);
        }
        _ => panic!("MultiLineString is expected"),
    }
}

#[test]
fn multilinestring3d() {
    let mut mls = MultiLineString3::new();
    mls.push_line_string([[0., 0., 0.], [5., 0., 0.], [5., 5., 0.], [0., 5., 0.]]);
    mls.push_line_string([[1., 0., 0.], [5., 0., 0.], [5., 5., 0.], [0., 5., 0.]]);
    mls.push_line_string([[2., 0., 0.], [5., 0., 0.], [5., 5., 0.], [0., 5., 0.]]);

    let Ok(flat): geozero::error::Result<Geometry3> = mls.to_flatgeom() else {
        panic!("Conversion failed");
    };
    match &flat {
        flatgeom::Geometry::MultiLineString(poly) => {
            assert_eq!(poly.len(), 3);
        }
        _ => panic!("MultiLineString is expected"),
    }
}

#[test]
fn linestring() {
    // Conversion
    let ls = LineString2::from_raw(vec![[0., 0.], [5., 0.], [5., 5.], [0., 5.]]);
    let Ok(geo) = ls.to_geo() else {
        panic!("Conversion failed");
    };
    match &geo {
        geo_types::Geometry::LineString(geo_ls) => {
            assert_eq!(geo_ls.0.len(), 4); // ring must be closed
        }
        _ => panic!("Geometry type must be LineString"),
    }

    // Inversion
    let Ok(flat): geozero::error::Result<Geometry2> = geo.to_flatgeom() else {
        panic!("Conversion failed");
    };
    match &flat {
        flatgeom::Geometry::LineString(poly) => {
            assert_eq!(poly.len(), 4);
        }
        _ => panic!("LineString is expected"),
    }
}

#[test]
fn linestring3d() {
    let ls = LineString3::from_raw(vec![[0., 0., 0.], [5., 0., 0.], [5., 5., 0.], [0., 5., 0.]]);
    let Ok(flat): geozero::error::Result<Geometry3> = ls.to_flatgeom() else {
        panic!("Conversion failed");
    };
    match &flat {
        flatgeom::Geometry::LineString(poly) => {
            assert_eq!(poly.len(), 4);
        }
        _ => panic!("LineString is expected"),
    }
}

#[test]
fn multipoint() {
    let mut mp = MultiPoint2::new();
    mp.extend([[0., 0.], [5., 0.], [5., 5.], [0., 5.]]);

    // Conversion
    let Ok(geo) = mp.to_geo() else {
        panic!("Conversion failed");
    };
    match &geo {
        geo_types::Geometry::MultiPoint(geo_mp) => {
            assert_eq!(geo_mp.len(), 4);
        }
        _ => panic!("Geometry type must be MultiPoint"),
    }

    // Inversion
    let Ok(flat): geozero::error::Result<Geometry2> = geo.to_flatgeom() else {
        panic!("Conversion failed");
    };
    match &flat {
        flatgeom::Geometry::MultiPoint(mp) => {
            assert_eq!(mp.len(), 4);
        }
        _ => panic!("MultiPoint is expected"),
    }
}

#[test]
fn multipoint3d() {
    let mut mp = MultiPoint3::new();
    mp.extend([[0., 0., 0.], [5., 0., 0.], [5., 5., 0.], [0., 5., 0.]]);

    let Ok(flat): geozero::error::Result<Geometry3> = mp.to_flatgeom() else {
        panic!("Conversion failed");
    };
    match &flat {
        flatgeom::Geometry::MultiPoint(mp) => {
            assert_eq!(mp.len(), 4);
        }
        _ => panic!("MultiPoint is expected"),
    }
}

#[test]
fn geometry() {
    let mut mp = MultiPoint2::new();
    mp.extend([[0., 0.], [5., 0.], [5., 5.], [0., 5.]]);
    let geom = crate::Geometry2::MultiPoint(mp);

    // Conversion
    let Ok(geo) = geom.to_geo() else {
        panic!("Conversion failed");
    };
    match &geo {
        geo_types::Geometry::MultiPoint(geo_mp) => {
            assert_eq!(geo_mp.len(), 4);
        }
        _ => panic!("Geometry type must be MultiPoint"),
    }

    // Inversion
    let Ok(flat): geozero::error::Result<Geometry3> = geo.to_flatgeom() else {
        panic!("Conversion failed");
    };
    match &flat {
        flatgeom::Geometry::MultiPoint(mp) => {
            assert_eq!(mp.len(), 4);
        }
        _ => panic!("MultiPoint is expected"),
    }
}

#[test]
fn geometry3d() {
    let mut mp = MultiPoint3::new();
    mp.extend([[0., 0., 0.], [5., 0., 0.], [5., 5., 0.], [0., 5., 0.]]);
    let geom = crate::Geometry3::MultiPoint(mp);

    // Inversion
    let Ok(flat): geozero::error::Result<Geometry3> = geom.to_flatgeom() else {
        panic!("Conversion failed");
    };
    match &flat {
        flatgeom::Geometry::MultiPoint(mp) => {
            assert_eq!(mp.len(), 4);
        }
        _ => panic!("MultiPoint is expected"),
    }
}

#[test]
fn geometry_collection() {
    let mut mp = MultiPoint2::new();
    mp.extend([[0., 0.], [5., 0.], [5., 5.], [0., 5.]]);

    let ls = LineString2::from_raw(vec![[0., 0.], [5., 0.], [5., 5.], [0., 5.]]);

    let geomcoll = crate::Geometry2::GeometryCollection(
        vec![
            crate::Geometry2::MultiPoint(mp),
            crate::Geometry2::LineString(ls),
        ]
        .into(),
    );

    // Conversion
    let Ok(geo) = geomcoll.to_geo() else {
        panic!("Conversion failed");
    };
    match &geo {
        geo_types::Geometry::GeometryCollection(geo_geomcoll) => {
            assert_eq!(geo_geomcoll.len(), 2);
        }
        _ => panic!("Geometry type must be GeometryCollection"),
    }

    // Inversion
    let Ok(flat): geozero::error::Result<Geometry3> = geo.to_flatgeom() else {
        panic!("Conversion failed");
    };
    match &flat {
        flatgeom::Geometry::GeometryCollection(mp) => {
            assert_eq!(mp.len(), 2);
        }
        _ => panic!("GeometryCollection is expected"),
    }
}

#[test]
fn point_roundtrip() {
    let p = Point2::new([1.5, 2.5]);
    let g: flatgeom::Geometry2 = flatgeom::Geometry::Point(p);

    let Ok(geo) = g.to_geo() else {
        panic!("Conversion failed");
    };
    match &geo {
        geo_types::Geometry::Point(geo_pt) => {
            assert_eq!((geo_pt.x(), geo_pt.y()), (1.5, 2.5));
        }
        _ => panic!("expected Point"),
    }

    let Ok(flat): geozero::error::Result<Geometry2> = geo.to_flatgeom() else {
        panic!("Conversion failed");
    };
    match &flat {
        flatgeom::Geometry::Point(p) => {
            assert_eq!(p.coord(), &[1.5, 2.5]);
        }
        _ => panic!("Point expected"),
    }
}

#[test]
fn to_flatgeom_rejects_dimensions_below_two() {
    let point = Point2::new([1., 2.]);
    assert!(ToFlatgeom::<0>::to_flatgeom(&point).is_err());
    assert!(ToFlatgeom::<1>::to_flatgeom(&point).is_err());
}

#[test]
fn geozero_output_rejects_dimensions_below_two() {
    use flatgeom::Point;
    use geozero::ToWkt;

    assert!(Point::new([0.; 0]).to_wkt().is_err());
    assert!(Point::new([1.]).to_wkt().is_err());
}

#[test]
fn round_trip_zeroes_components_beyond_xyzm() {
    use flatgeom::{Geometry, Point};

    let point = Point::new([1., 2., 3., 4., 5.]);
    let Geometry::<[f64; 5]>::Point(result) = point.to_flatgeom().unwrap() else {
        panic!("expected Point");
    };
    assert_eq!(result.coord(), &[1., 2., 3., 4., 0.]);
}
