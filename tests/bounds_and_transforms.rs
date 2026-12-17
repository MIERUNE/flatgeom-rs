use flatgeom::{
    LineString, LineStringRef, LineStringView, MultiLineString, MultiLineStringRef,
    MultiLineStringView, MultiPoint, MultiPointRef, MultiPointView, MultiPolygon, MultiPolygonRef,
    Point, PointRef, PointView, Polygon, PolygonRef, PolygonView,
};

#[test]
fn bounds_preserve_integer_precision_and_include_every_axis() {
    let points = MultiPoint::from_raw(vec![
        [u64::MAX - 1, 5, 30],
        [u64::MAX, 0, 90],
        [u64::MAX, 9, 20],
    ]);
    let (min, max) = points.bounds().unwrap();
    assert_eq!(min, [u64::MAX - 1, 0, 20]);
    assert_eq!(max, [u64::MAX, 9, 90]);
    assert_eq!(Point::new(min).bounds(), Some((min, min)));
    assert_eq!(PointView::from_raw(&max).bounds(), Some((max, max)));

    let data = [[3., 7., 5., 0., 1.], [8., -2., 9., 1., 0.]];
    let line = LineStringView::from_raw(&data);
    assert_eq!(
        line.bounds(),
        Some(([3., -2., 5., 0., 0.], [8., 7., 9., 1., 1.]))
    );
    assert_eq!(
        line.bounds_by(|&[x, y, z, _, _]| [x, y, z]),
        Some(([3., -2., 5.], [8., 7., 9.]))
    );
}

#[test]
fn indexed_bounds_only_map_the_selected_coordinates() {
    let vertices = [[5., 4., 0.], [-2., 6., 8.], [9., -3., 2.]];
    let mp = MultiPolygon::from_raw(
        vec![99u32, 1, 0, 2, 99],
        vec![0, 1, 3, 4, 5],
        vec![0, 1, 3, 4],
    );
    let part = mp.slice(1..2).unwrap();
    let mut visited = Vec::new();
    let bounds = part.bounds_by(|&id| {
        visited.push(id);
        vertices[id as usize]
    });
    assert_eq!(visited, [1, 0, 2]);
    assert_eq!(bounds, Some(([-2., -3., 0.], [9., 6., 8.])));
    let poly = part.get(0).unwrap();
    assert_eq!(poly.bounds_by(|&id| vertices[id as usize]), bounds);
    assert_eq!(
        poly.exterior().bounds_by(|&id| vertices[id as usize]),
        Some(([-2., 4., 0.], [5., 6., 8.]))
    );
}

#[test]
fn empty_parts_and_unordered_components_have_no_bounds() {
    let empty = MultiPolygon::<[i32; 2]>::from_raw(vec![], vec![0, 0], vec![0, 0, 1]);
    assert_eq!(empty.bounds(), None);
    assert_eq!(empty.get(1).unwrap().bounds(), None);
    assert_eq!(empty.bounds_by::<i32, 3>(|_| unreachable!()), None);
    let points = [[0., 1.], [10., 2.], [f64::NAN, 4.]];
    assert_eq!(LineString::from_raw(points.to_vec()).bounds(), None);
    assert_eq!(MultiPointView::from_raw(&points[2..]).bounds(), None);
    let lines = MultiLineStringView::from_raw(&points, &[1, 1, 2]);
    assert_eq!(lines.bounds(), Some(([10., 2.], [10., 2.])));
    assert_eq!(lines.slice(0..1).unwrap().bounds(), None);
}

#[test]
fn transformed_paths_reuse_buffers_and_keep_empty_lines() {
    let points = [[100, 100], [2, 4], [6, 8], [200, 200]];
    let paths = MultiLineStringView::from_raw(&points, &[1, 1, 3, 3]);
    let mut out = MultiLineString::with_capacity(5, 7);
    out.push_line_string([[0., 0.]]);
    let ptrs = (out.coords().as_ptr(), out.line_offsets().as_ptr());
    let mut i = 0;
    for _ in 0..2 {
        paths.extend_transformed(&mut out, |&[x, y]| {
            i += 1;
            [x as f64 * 0.5, y as f64 * 0.5]
        });
    }
    assert_eq!(i, 4);
    assert_eq!(out.line_offsets(), &[0, 1, 1, 3, 3, 3, 5, 5]);
    assert_eq!(
        out.coords(),
        &[[0., 0.], [1., 2.], [3., 4.], [1., 2.], [3., 4.]]
    );
    assert_eq!(ptrs, (out.coords().as_ptr(), out.line_offsets().as_ptr()));
    paths.transform_into(&mut out, |&[x, y]| [f64::from(x), f64::from(y)]);
    assert_eq!(out.line_offsets(), &[0, 0, 2, 2]);
}

#[test]
fn append_rebases_both_levels_and_preserves_explicit_closure() {
    let ids = MultiPolygon::from_raw(
        vec![99, 0, 1, 2, 0, 1, 99],
        vec![0, 1, 5, 5, 6, 7],
        vec![0, 1, 1, 3, 4, 5],
    );
    let positions = [[0, 0, 0], [1, 0, 3], [1, 2, 1]];
    let mut out = MultiPolygon::new();
    out.push_exterior([[4, 4, 4], [5, 4, 4], [4, 5, 4]]);
    ids.slice(1..4)
        .unwrap()
        .extend_transformed(&mut out, |&id| positions[id as usize]);
    assert_eq!(out.polygon_offsets(), &[0, 1, 1, 3, 4]);
    assert_eq!(out.ring_offsets(), &[0, 3, 7, 7, 8]);
    assert_eq!(
        out.get(2).unwrap().coords(),
        &[positions[0], positions[1], positions[2], positions[0]]
    );
    let saved = out.clone();
    ids.slice(2..2)
        .unwrap()
        .extend_transformed(&mut out, |_| unreachable!());
    assert_eq!(out, saved);
}

#[test]
fn append_maps_points_vertices_and_rings_in_order() {
    let mut line = LineString::from_raw(vec![0]);
    LineStringView::from_raw(&[1, 2]).extend_transformed(&mut line, |v| v * 2);
    assert_eq!(line.coords(), &[0, 2, 4]);
    let mut points = MultiPoint::from_raw(vec![0]);
    MultiPoint::from_raw(vec![1, 2]).extend_transformed(&mut points, |v| v * 2);
    assert_eq!(points.coords(), line.coords());

    let mut poly = Polygon::from_raw(vec![1, 2, 3], vec![0, 3]);
    let hole = PolygonView::from_raw(&[99, 4, 5, 4], &[1, 4]);
    hole.extend_transformed(&mut poly, |&x| x);
    assert_eq!(poly.ring_offsets(), &[0, 3, 6]);
    assert_eq!(poly.coords(), &[1, 2, 3, 4, 5, 4]);
}

#[test]
fn failed_mapping_does_not_leave_unindexed_vertices() {
    let mut out = MultiPolygon::new();
    out.push_exterior([3, 4, 5]);
    let old = out.clone();
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        old.extend_transformed(&mut out, |&v| {
            assert_ne!(v, 4);
            v
        });
    }));
    assert!(result.is_err());
    assert_eq!(out, old);
    old.extend_transformed(&mut out, |&v| v);
    assert_eq!(out.ring_offsets(), &[0, 3, 6]);
}
