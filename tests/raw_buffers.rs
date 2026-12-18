use flatgeom::{
    LineString, LineStringRef, MultiLineString, MultiLineStringRef, MultiLineStringView,
    MultiPoint, MultiPolygon, MultiPolygonRef, MultiPolygonView, Polygon, PolygonRef, PolygonView,
};

#[test]
fn coordinate_buffers_can_move_between_owned_types() {
    let mut line = LineString::with_capacity(4);
    line.extend([[1, 2, 3], [4, 5, 6]]);
    line.reserve(10);
    let ptr = line.coords().as_ptr();
    line.coords_mut()[1][2] = 7;
    let mut points = MultiPoint::from_raw(line.into_raw());
    points.coords_mut()[0][0] = 0;
    points.reserve(10);
    let coords = points.into_raw();
    assert_eq!(coords.as_ptr(), ptr);
    assert!(coords.capacity() >= 12);
    assert_eq!(coords, [[0, 2, 3], [4, 5, 7]]);
}

#[test]
fn capacities_count_parts_and_keep_the_initial_offset() {
    assert!(LineString::<u32>::with_capacity(8).into_raw().capacity() >= 8);
    assert!(MultiPoint::<u32>::with_capacity(8).into_raw().capacity() >= 8);

    let (coords, lines) = MultiLineString::<u32>::with_capacity(12, 5).into_raw();
    assert!(coords.is_empty() && coords.capacity() >= 12);
    assert_eq!(lines, [0]);
    assert!(lines.capacity() >= 6);

    let (coords, rings) = Polygon::<u32>::with_capacity(12, 3).into_raw();
    assert!(coords.is_empty() && coords.capacity() >= 12);
    assert_eq!(rings, [0]);
    assert!(rings.capacity() >= 4);

    let (coords, rings, polygons) = MultiPolygon::<u32>::with_capacity(20, 5, 3).into_raw();
    assert!(coords.is_empty() && coords.capacity() >= 20);
    assert_eq!(rings, [0]);
    assert_eq!(polygons, [0]);
    assert!(rings.capacity() >= 6);
    assert!(polygons.capacity() >= 4);
}

#[test]
#[should_panic(expected = "offset capacity overflow")]
fn offset_capacity_cannot_wrap_when_adding_the_initial_zero() {
    let _ = Polygon::<u32>::with_capacity(0, usize::MAX);
}

#[test]
fn reserve_is_additional_and_edits_preserve_part_boundaries() {
    let mut lines = MultiLineString::from_raw(vec![1, 2, 3, 1], vec![0, 4, 4]);
    lines.reserve(10, 7);
    lines.coords_mut()[1] = 5;
    let (coords, offsets) = lines.into_raw();
    assert!(coords.capacity() >= 14 && offsets.capacity() >= 10);
    assert_eq!(coords, [1, 5, 3, 1]);
    assert_eq!(offsets, [0, 4, 4]);

    let mut polygon = Polygon::from_raw(coords, offsets);
    polygon.reserve(20, 12);
    polygon.coords_mut()[1] = 6;
    let (coords, rings) = polygon.into_raw();
    assert!(coords.capacity() >= 24 && rings.capacity() >= 15);
    assert_eq!(coords, [1, 6, 3, 1]);
    assert_eq!(rings, [0, 4, 4]);

    let mut multi = MultiPolygon::from_raw(coords, rings, vec![0, 0, 2]);
    multi.reserve(50, 30, 9);
    let ptrs = (
        multi.coords().as_ptr(),
        multi.ring_offsets().as_ptr(),
        multi.polygon_offsets().as_ptr(),
    );
    multi.coords_mut()[1] = 7;
    let (coords, rings, polygons) = multi.into_raw();
    assert_eq!(ptrs, (coords.as_ptr(), rings.as_ptr(), polygons.as_ptr()));
    assert!(coords.capacity() >= 54 && rings.capacity() >= 33 && polygons.capacity() >= 12);
    assert_eq!(coords, [1, 7, 3, 1]);
    assert_eq!(rings, [0, 4, 4]);
    assert_eq!(polygons, [0, 0, 2]);
    MultiPolygon::try_from_raw(coords, rings, polygons).unwrap();
}

#[test]
fn closure_uses_all_components_and_agrees_with_iteration() {
    let a = [1, 2, 3];
    let b = [1, 2, 4];
    let mut line = LineString::new();
    assert!(line.is_closed());
    assert_eq!(line.iter_closed().len(), 0);
    line.push(a);
    assert!(line.is_closed());
    line.push(b);
    assert!(!line.is_closed());
    assert!(line.iter_closed().eq([a, b, a]));
    line.push(a);
    assert!(line.is_closed());
    assert!(line.iter_closed().eq([a, b, a]));

    let polygon = Polygon::from_raw(vec![a, b, a, a, b], vec![0, 3, 5, 5]);
    let closed: Vec<_> = polygon.rings().map(|r| r.is_closed()).collect();
    assert_eq!(closed, [true, false, true]);
}

#[test]
fn owned_offsets_cover_the_entire_buffer() {
    let coords = [[0, 1], [2, 3]];
    for bad in [vec![], vec![1, 2], vec![0, 1], vec![0, 3], vec![0, 2, 1, 2]] {
        assert_eq!(
            MultiLineString::try_from_raw(coords.to_vec(), bad.clone())
                .unwrap_err()
                .array(),
            "line_offsets"
        );
        assert_eq!(
            Polygon::try_from_raw(coords.to_vec(), bad.clone())
                .unwrap_err()
                .array(),
            "ring_offsets"
        );
        assert_eq!(
            MultiPolygon::try_from_raw(coords.to_vec(), bad, vec![0, 1])
                .unwrap_err()
                .array(),
            "ring_offsets"
        );
    }
    assert_eq!(
        MultiPolygon::try_from_raw(coords.to_vec(), vec![0, 2], vec![0, 2])
            .unwrap_err()
            .array(),
        "polygon_offsets"
    );
    let lines = MultiLineString::try_from_raw(coords.to_vec(), vec![0, 0, 2]).unwrap();
    assert_eq!(lines.line_lengths().collect::<Vec<_>>(), [0, 2]);
}

#[test]
fn views_allow_parent_relative_offsets() {
    let coords = [[0, 1], [2, 3], [4, 5], [6, 7]];
    let lines = MultiLineStringView::try_from_raw(&coords, &[1, 3]).unwrap();
    assert_eq!(lines.coords().as_ptr(), coords[1..].as_ptr());
    let p = PolygonView::try_from_raw(&coords, &[1, 3]).unwrap();
    assert_eq!(p.to_owned().ring_offsets(), &[0, 2]);
    let multi = MultiPolygonView::try_from_raw(&coords, &[0, 1, 3, 4], &[1, 2]).unwrap();
    assert_eq!(multi.coords(), &coords[1..3]);
    assert_eq!(multi.to_owned().polygon_offsets(), &[0, 1]);
    assert!(MultiPolygonView::try_from_raw(&coords, &[], &[0]).is_err());
    assert!(MultiPolygonView::try_from_raw(&coords, &[0, 4], &[0, 2]).is_err());
    assert!(PolygonView::try_from_raw(&coords, &[3, 2]).is_err());
    assert!(MultiLineStringView::try_from_raw(&coords, &[5]).is_err());
}

#[test]
fn paths_borrow_coordinates_and_preserve_closure_and_empty_parts() {
    let points = [[1, 1], [2, 1], [1, 2], [1, 1], [4, 5]];
    let offsets = [0, 0, 4, 4, 5];
    let paths = MultiLineStringView::try_from_raw(&points, &offsets).unwrap();
    assert_eq!(paths.iter_paths().nth(1).unwrap().as_ptr(), points.as_ptr());
    let mut out = MultiLineString::new();
    paths.transform_into(&mut out, |[x, y]| [x * 2, y * 2]);
    assert_eq!(out.line_offsets(), offsets);
    assert_eq!(
        out.iter_paths().nth(1).unwrap(),
        &[[2, 2], [4, 2], [2, 4], [2, 2]]
    );
    let ptrs = (out.coord_buffer().as_ptr(), out.line_offsets().as_ptr());
    paths.to_owned().transform_into(&mut out, |p| *p);
    assert_eq!(
        ptrs,
        (out.coord_buffer().as_ptr(), out.line_offsets().as_ptr())
    );
    assert_eq!(out.coords(), points);
}

#[test]
fn transform_uses_only_selected_paths_and_rebases_offsets() {
    let coords = [[0, 0], [1, 1], [9, 9], [5, 5], [6, 6], [7, 7]];
    let offsets = [0, 2, 3, 5, 5, 6];
    let mut out = MultiLineString::new();
    for range in [2..=3, 2..=4, 3..=3, 4..=5] {
        let slice = &offsets[range];
        let feature = MultiLineStringView::try_from_raw(&coords, slice).unwrap();
        let expected = &coords[slice[0] as usize..*slice.last().unwrap() as usize];
        assert_eq!(feature.coords(), expected);
        let mut calls = 0;
        feature.transform_into(&mut out, |p| {
            calls += 1;
            *p
        });
        assert_eq!(calls, expected.len());
        assert_eq!(out.coords(), expected);
        assert_eq!(out.line_offsets()[0], 0);
        assert!(out.iter_paths().eq(feature.iter_paths()));
    }
}

#[test]
fn transform_subviews_into_reused_buffers() {
    use flatgeom::*;
    let coords = [[0, 0], [1, 1], [2, 2], [3, 3], [4, 4]];
    let rings = [0, 1, 3, 3, 4, 5];
    let view = MultiPolygonView::try_from_raw(&coords, &rings, &[1, 3, 4]).unwrap();
    let mut out = MultiPolygon::new();
    let mut calls = 0;
    view.transform_into(&mut out, |p| {
        calls += 1;
        [p[0] as f64, calls as f64]
    });
    assert_eq!(out.coords(), &[[1., 1.], [2., 2.], [3., 3.]]);
    assert_eq!(out.ring_offsets(), &[0, 2, 2, 3]);
    assert_eq!(out.polygon_offsets(), &[0, 2, 3]);
    let ptr = out.coords().as_ptr();
    MultiPolygonView::try_from_raw(&coords, &rings, &[2])
        .unwrap()
        .transform_into(&mut out, |_| unreachable!());
    assert!(out.coords().is_empty());
    assert_eq!(out.ring_offsets(), &[0]);
    assert_eq!(out.polygon_offsets(), &[0]);
    view.transform_into(&mut out, |_| [0., 0.]);
    assert_eq!(ptr, out.coords().as_ptr());
    let mut poly = Polygon::new();
    PolygonView::try_from_raw(&coords, &rings[1..=3])
        .unwrap()
        .transform_into(&mut poly, |p| *p);
    assert_eq!(poly.coords(), &coords[1..3]);
    assert_eq!(poly.ring_offsets(), &[0, 2, 2]);
    let mut points = MultiPoint::new();
    MultiPoint::from_raw(coords.to_vec()).transform_into(&mut points, |p| *p);
    let mut line = LineString::new();
    LineString::from_raw(coords.to_vec()).transform_into(&mut line, |p| *p);
    assert_eq!(line.coords(), points.coords());
}

#[test]
fn slice_parts_and_copy_polygon_views() {
    use flatgeom::*;
    let coords = [[9, 9], [0, 0], [2, 0], [0, 2], [0, 0], [8, 8]];
    let rings = [0, 1, 5, 5, 6];
    let polys = [0, 1, 1, 3, 4];
    let all = MultiPolygonView::try_from_raw(&coords, &rings, &polys).unwrap();
    let sub = all.slice(1..3).unwrap();
    assert_eq!(sub.coords(), &coords[1..5]);
    assert_eq!(sub.polygon_offsets(), &[1, 1, 3]);
    assert_eq!(sub.slice(1..1).unwrap().polygon_offsets(), &[1]);
    assert!(sub.slice(0..3).is_none());
    assert!(sub.slice(sub.len()..1).is_none());
    let mut out = MultiPolygon::new();
    out.push(&Polygon::new());
    out.try_push(&all.get(0).unwrap()).unwrap();
    for poly in sub.iter() {
        out.try_push(&poly).unwrap();
    }
    assert_eq!(out.polygon_offsets(), &[0, 0, 1, 1, 3]);
    assert_eq!(out.ring_offsets(), &[0, 1, 5, 5]);
    assert_eq!(out.coords(), &coords[..5]);
    let original = out.clone();
    assert!(
        out.try_push(&PolygonView::from_raw_unchecked(&coords, &[6, 2]))
            .is_err()
    );
    assert_eq!(out, original);
    let lines = MultiLineStringView::try_from_raw(&coords, &rings).unwrap();
    let clipped = lines.slice(1..3).unwrap();
    assert_eq!(clipped.coords(), &coords[1..5]);
    assert_eq!(clipped.line_offsets(), &[1, 5, 5]);
    assert!(lines.slice(0..usize::MAX).is_none());
    assert_eq!(lines.slice(4..4).unwrap().line_offsets(), &[6]);
}

#[test]
fn view_equality_ignores_parents_but_preserves_part_boundaries() {
    let c = [[9, 9], [1, 2], [3, 4], [8, 8]];
    let local = &c[1..3];
    let lines = MultiLineStringView::try_from_raw(&c, &[1, 1, 3]).unwrap();
    assert_eq!(
        lines,
        MultiLineStringView::try_from_raw(local, &[0, 0, 2]).unwrap()
    );
    assert_ne!(
        lines,
        MultiLineStringView::try_from_raw(local, &[0, 1, 2]).unwrap()
    );
    let multi = MultiPolygonView::try_from_raw(&c, &[0, 1, 1, 3, 4], &[1, 3]).unwrap();
    assert_eq!(
        multi,
        MultiPolygonView::try_from_raw(local, &[0, 0, 2], &[0, 2]).unwrap()
    );
    assert_ne!(
        multi,
        MultiPolygonView::try_from_raw(local, &[0, 0, 2], &[0, 1, 2]).unwrap()
    );
    assert_eq!(
        multi.get(0),
        Some(PolygonView::try_from_raw(local, &[0, 0, 2]).unwrap())
    );
    assert_eq!(multi.get(1), None);
    assert_eq!(multi.get(usize::MAX), None);
    assert_eq!(MultiPolygon::<[i32; 2]>::new().get(0), None);
}

#[test]
#[should_panic(expected = "invalid geometry range")]
fn invalid_iteration_range_fails_at_construction() {
    let lines = MultiLineString::<[i32; 2]>::new();
    let _ = lines.iter_range(0..1);
}

#[test]
fn checked_views_distinguish_parent_and_selected_coordinates() {
    let c = [[9, 9], [1, 2], [3, 4], [8, 8]];
    let lines = MultiLineStringView::from_raw(&c, &[1, 3]);
    let poly = PolygonView::from_raw(&c, &[1, 3]);
    let multi = MultiPolygonView::from_raw(&c, &[0, 1, 3, 4], &[1, 2]);
    for (parent, selected) in [
        (lines.coord_buffer(), lines.coords()),
        (poly.coord_buffer(), poly.coords()),
        (multi.coord_buffer(), multi.coords()),
    ] {
        assert_eq!(parent, &c);
        assert_eq!(selected, &c[1..3]);
    }
    assert!(std::panic::catch_unwind(|| MultiLineStringView::from_raw(&c, &[3, 2])).is_err());
    assert!(std::panic::catch_unwind(|| PolygonView::from_raw(&c, &[0, 5])).is_err());
    assert!(std::panic::catch_unwind(|| MultiPolygonView::from_raw(&c, &[0, 1], &[0, 2])).is_err());
}

#[cfg(feature = "geo-traits")]
#[test]
fn geo_traits_uses_absolute_offsets_in_subviews() {
    use geo_traits::{MultiLineStringTrait, PolygonTrait};
    let c = [[9, 9], [1, 2], [3, 4], [8, 8]];
    let lines = MultiLineStringView::from_raw(&c, &[1, 2, 4]);
    let poly = PolygonView::from_raw(&c, &[1, 2, 4]);
    assert_eq!(
        MultiLineStringTrait::line_string(&lines, 1)
            .unwrap()
            .coords(),
        &c[2..]
    );
    assert_eq!(PolygonTrait::interior(&poly, 0).unwrap().coords(), &c[2..]);
}

#[test]
fn compact_path_boundaries() {
    use flatgeom::MultiLineStringView;
    let p = [[0, 0], [1, 2]];
    let paths = |offsets: &'static [u32]| MultiLineStringView::try_iter_compact_paths(&p, offsets);
    assert_eq!(paths(&[]).unwrap().len(), 1);
    assert_eq!(
        paths(&[0, 0, 2]).unwrap().collect::<Vec<_>>(),
        [&p[..0], &p[..]]
    );
    assert!(paths(&[0, 1]).is_err());
    assert!(paths(&[1, 2]).is_err());
    assert!(paths(&[0, 2, 1, 2]).is_err());
    assert_eq!(
        MultiLineStringView::try_iter_compact_paths(&p[..0], &[])
            .unwrap()
            .len(),
        0
    );
}

#[test]
fn failed_push_rolls_back_unindexed_coordinates() {
    use std::panic::{AssertUnwindSafe, catch_unwind};

    fn broken() -> impl Iterator<Item = i32> {
        (8..11).inspect(|&x| assert_ne!(x, 9))
    }

    fn interrupted(f: impl FnOnce()) {
        assert!(catch_unwind(AssertUnwindSafe(f)).is_err());
    }

    let mut lines = MultiLineString::new();
    lines.push_line_string([1, 2]);
    interrupted(|| lines.push_line_string(broken()));
    assert_eq!(lines.coord_buffer(), [1, 2]);
    assert_eq!(lines.line_offsets(), [0, 2]);
    lines.push_line_string([3, 4]);
    assert_eq!(lines.iter_paths().nth(1), Some(&[3, 4][..]));

    let mut polygon = Polygon::new();
    polygon.push_ring([1, 2]);
    interrupted(|| polygon.push_ring(broken()));
    assert_eq!(polygon.coord_buffer(), [1, 2]);
    assert_eq!(polygon.ring_offsets(), [0, 2]);
    polygon.push_ring([3, 4]);
    assert_eq!(polygon.coord_buffer(), [1, 2, 3, 4]);
    assert_eq!(polygon.ring_offsets(), [0, 2, 4]);

    for interior in [true, false] {
        let mut multi = MultiPolygon::new();
        multi.push_exterior([1, 2]);
        interrupted(|| {
            if interior {
                multi.push_interior(broken())
            } else {
                multi.push_exterior(broken())
            }
        });
        assert_eq!(multi.coord_buffer(), [1, 2]);
        assert_eq!(multi.ring_offsets(), [0, 2]);
        assert_eq!(multi.polygon_offsets(), [0, 1]);
        multi.push_exterior([3, 4]);
        assert_eq!(multi.get(1).unwrap().coords(), [3, 4]);
    }
}
