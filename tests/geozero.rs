//! Testing mutual conversion between geo_types and our MultiPolygon
#![cfg(feature = "geozero")]

use flatgeom::{
    Geometry2, Geometry3, GeometryCollectionRef, LineString2, LineString3, LineStringRef,
    MultiLineString2, MultiLineString3, MultiLineStringRef, MultiPoint2, MultiPoint3,
    MultiPointRef, MultiPolygon2, MultiPolygon3, MultiPolygonRef, Point2, PointRef, Polygon2,
    Polygon3, PolygonRef, geozero::ToFlatgeom,
};

use geozero::ToGeo;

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
