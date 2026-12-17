use flatgeom::{
    LineString, LineStringRef, LineStringView, MultiLineStringRef, MultiLineStringView, MultiPoint,
    MultiPointRef, MultiPointView, MultiPolygon, MultiPolygonRef, Point, PointRef, PointView,
    PolygonRef,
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
