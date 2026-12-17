#[cfg(feature = "serde")]
mod tests {
    use flatgeom::{
        Geometry2, LineString2, LineString3, LineStringRef, LineStringView, MultiLineString2,
        MultiLineStringRef, MultiLineStringView, MultiPoint2, MultiPoint3, MultiPointRef,
        MultiPointView, MultiPolygon2, MultiPolygonRef, MultiPolygonView, Point2, PointRef,
        PointView, Polygon2, PolygonRef, PolygonView,
    };

    #[derive(serde::Serialize, serde::Deserialize)]
    struct MyStruct {
        mpoly: MultiPolygon2,
        poly: Polygon2,
        line: LineString3,
        mline: MultiLineString2,
        mpoint: MultiPoint3,
        geom: Geometry2,
    }

    #[test]
    fn geometry_collection_json_preserves_the_type_field() {
        let value = serde_json::json!({
            "type": "GeometryCollection",
            "geometries": [
                {"type": "Point", "coord": [1, 2]},
                {"type": "GeometryCollection", "geometries": []}
            ]
        });
        let collection: Geometry2<i32> = serde_json::from_value(value.clone()).unwrap();
        assert_eq!(serde_json::to_value(collection).unwrap(), value);
    }

    #[test]
    fn geometry_enum_roundtrips_through_postcard() {
        let geometries = vec![
            Geometry2::Point(Point2::new([1, 2])),
            Geometry2::MultiPoint(MultiPoint2::new()),
            Geometry2::LineString(LineString2::new()),
            Geometry2::MultiLineString(MultiLineString2::new()),
            Geometry2::Polygon(Polygon2::new()),
            Geometry2::MultiPolygon(MultiPolygon2::new()),
            Geometry2::GeometryCollection(vec![].into()),
        ];
        let geom = Geometry2::GeometryCollection(geometries.into());
        let bytes = postcard::to_allocvec(&geom).unwrap();
        let result: Geometry2<i32> = postcard::from_bytes(&bytes).unwrap();
        assert_eq!(
            serde_json::to_value(result).unwrap(),
            serde_json::to_value(geom).unwrap()
        );
    }

    #[test]
    fn test_serde_serialize_deserialize() {
        let m = MyStruct {
            mpoly: Default::default(),
            poly: Default::default(),
            mline: Default::default(),
            line: Default::default(),
            mpoint: Default::default(),
            geom: Geometry2::MultiPoint(Default::default()),
        };
        let serialized = serde_json::to_string(&m).unwrap();
        let _: MyStruct = serde_json::from_str(&serialized).unwrap();
    }

    #[test]
    fn view_serializes_as_owned_geometry() {
        let coord = [1_i32, 2];
        let point: Point2<i32> =
            serde_json::from_str(&serde_json::to_string(&PointView::from_raw(&coord)).unwrap())
                .unwrap();
        assert_eq!(point.coord(), &[1, 2]);

        let coords = [[1_i32, 2], [3, 4]];
        let line: LineString2<i32> = serde_json::from_str(
            &serde_json::to_string(&LineStringView::from_raw(&coords)).unwrap(),
        )
        .unwrap();
        assert_eq!(line.coords(), &coords);

        let multipoint: MultiPoint2<i32> = serde_json::from_str(
            &serde_json::to_string(&MultiPointView::from_raw(&coords)).unwrap(),
        )
        .unwrap();
        assert_eq!(multipoint.coords(), &coords);
    }

    #[test]
    fn polygon_view_serializes_with_topology_lengths() {
        let coords = [
            [-1_i32, -1],
            [-1, -1],
            [0, 0],
            [1, 0],
            [1, 1],
            [0, 1],
            [2, 2],
            [3, 2],
            [3, 3],
            [2, 3],
            [-1, -1],
        ];
        let ring_offsets = [2, 6, 10];
        let view = PolygonView::from_raw(&coords, &ring_offsets);

        let value = serde_json::to_value(view).unwrap();
        assert_eq!(value["topology"], serde_json::json!([4, 4]));
        assert!(value.get("ring_offsets").is_none());

        let polygon: Polygon2<i32> = serde_json::from_value(value).unwrap();
        assert_eq!(polygon.coords(), &coords[2..10]);
        assert_eq!(polygon.ring_offsets(), &[0, 4, 8]);
    }

    #[test]
    fn multiline_view_serializes_with_topology_lengths() {
        let coords = [[0_i32, 0], [1, 1], [2, 2], [3, 3], [4, 4], [5, 5]];
        let line_offsets = [1, 3, 5];
        let view = MultiLineStringView::from_raw(&coords, &line_offsets);

        let value = serde_json::to_value(view).unwrap();
        assert_eq!(value["topology"], serde_json::json!([2, 2]));
        assert!(value.get("line_offsets").is_none());

        let multiline: MultiLineString2<i32> = serde_json::from_value(value).unwrap();
        assert_eq!(multiline.coords(), &coords[1..5]);
        assert_eq!(multiline.line_offsets(), &[0, 2, 4]);
    }

    #[test]
    fn multipolygon_view_serializes_with_single_topology_vector() {
        let mut mp = MultiPolygon2::<i32>::new();
        let mut first = Polygon2::new();
        first.push_ring([[0, 0], [1, 0], [1, 1], [0, 1]]);
        mp.push(&first);

        let mut second = Polygon2::new();
        second.push_ring([[10, 10], [12, 10], [12, 12], [10, 12]]);
        second.push_ring([[11, 11], [11, 12], [12, 12], [12, 11]]);
        mp.push(&second);

        let view = MultiPolygonView::from_raw(
            mp.coords(),
            mp.ring_offsets(),
            &mp.polygon_offsets()[1..=2],
        );

        let value = serde_json::to_value(view).unwrap();
        assert_eq!(value["topology"], serde_json::json!([1, 2, 4, 4]));
        assert!(value.get("ring_offsets").is_none());
        assert!(value.get("polygon_offsets").is_none());

        let owned: MultiPolygon2<i32> = serde_json::from_value(value).unwrap();
        assert_eq!(owned, view.to_owned());
    }
}

#[cfg(feature = "serde-bytes")]
mod bytes {
    use flatgeom::{MultiPolygon, MultiPolygon3, MultiPolygonRef};
    use serde::{Deserialize, Serialize};

    #[derive(Serialize, Deserialize)]
    struct Packed(#[serde(with = "flatgeom::multi_polygon_bytes")] MultiPolygon3);

    #[test]
    fn only_the_postcard_length_prefix_changes() {
        let coords = vec![[1., -0., 3.], [4., 5., 6.], [1., -0., 3.]];
        let mp = MultiPolygon::from_raw(coords, vec![0, 3, 3], vec![0, 0, 2]);
        let normal = postcard::to_allocvec(&mp).unwrap();
        let packed = Packed(mp);
        let bytes = postcard::to_allocvec(&packed).unwrap();
        assert_eq!(normal[0], 3);
        assert_eq!(bytes[0], 72);
        assert_eq!(bytes[1..], normal[1..]);
        assert_eq!(bytes[1..9], 1f64.to_le_bytes());
        let decoded: Packed = postcard::from_bytes(&bytes).unwrap();
        assert_eq!(decoded.0, packed.0);
        assert!(decoded.0.coords()[0][1].is_sign_negative());
        assert!(postcard::from_bytes::<Packed>(&normal).is_err());

        let json = serde_json::to_string(&packed).unwrap();
        assert_eq!(json, serde_json::to_string(&packed.0).unwrap());
        assert_eq!(serde_json::from_str::<Packed>(&json).unwrap().0, packed.0);
    }

    #[test]
    fn embedded_fields_preserve_boundaries_and_float_bits() {
        #[derive(Serialize, Deserialize)]
        struct Feature {
            before: u8,
            #[serde(with = "flatgeom::multi_polygon_bytes")]
            polygons: MultiPolygon<[f64; 5]>,
            after: u32,
        }
        let mut polygons = MultiPolygon::new();
        let nan = f64::from_bits(0x7ff8_0000_0000_0042);
        polygons.push_exterior([[1., 2., nan, 0., 0.], [2.; 5], [3.; 5], [4.; 5]]);
        let data = postcard::to_allocvec(&Feature {
            before: 1,
            polygons,
            after: 256,
        })
        .unwrap();
        let result: Feature = postcard::from_bytes(&data).unwrap();
        assert_eq!((result.before, result.after), (1, 256));
        assert_eq!(result.polygons.coords()[0][2].to_bits(), nan.to_bits());
        assert_eq!(result.polygons.ring_offsets(), &[0, 4]);
        let empty = postcard::to_allocvec(&Packed(MultiPolygon::new())).unwrap();
        assert_eq!(
            postcard::from_bytes::<Packed>(&empty).unwrap().0,
            MultiPolygon::new()
        );
    }

    #[test]
    fn rejects_invalid_byte_lengths_and_topology() {
        for (size, topology) in [
            (23, vec![1u32, 1, 1]),
            (25, vec![1, 1, 1]),
            (24, vec![1, 1, 2]),
            (24, vec![1, 2, 1]),
            (24, vec![u32::MAX]),
            (24, vec![1, 2, u32::MAX, 2]),
        ] {
            let bytes = postcard::to_allocvec(&(vec![0u8; size], topology)).unwrap();
            assert!(postcard::from_bytes::<Packed>(&bytes).is_err());
        }
        #[derive(Serialize, Deserialize)]
        struct Zero(#[serde(with = "flatgeom::multi_polygon_bytes")] MultiPolygon<[f64; 0]>);
        assert!(postcard::to_allocvec(&Zero(MultiPolygon::new())).is_err());
        assert!(postcard::from_bytes::<Zero>(&[0, 1, 0]).is_err());
    }
}
