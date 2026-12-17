use flatgeom::{
    LineStringRef, MultiLineString, MultiLineStringRef, MultiLineStringView, MultiPolygon,
    MultiPolygonRef, PolygonRef,
};

#[test]
fn line_ranges_preserve_absolute_offsets_and_empty_boundaries() {
    let coords = [11, 12, 13, 14, 15, 16, 17];
    let lines = MultiLineStringView::from_raw(&coords, &[1, 2, 2, 5, 5, 6]);
    let selection = lines.slice(1..4).unwrap();
    assert_eq!(selection.coord_range(), 2..5);
    assert_eq!(
        selection.line_ranges().collect::<Vec<_>>(),
        [2..2, 2..5, 5..5]
    );
    assert_eq!(selection.line_ranges().next_back(), Some(5..5));
    assert!(
        selection
            .line_ranges()
            .map(|r| &coords[r])
            .eq(selection.iter_paths())
    );
    let empty = selection.slice(3..3).unwrap();
    assert_eq!(empty.coord_range(), 5..5);
    assert_eq!(empty.line_ranges().len(), 0);
}

#[test]
fn every_polygon_slice_indexes_the_original_buffer() {
    let rings = [0, 2, 2, 5, 6, 6, 8];
    let polygons = [0, 1, 1, 3, 4, 5, 5, 6];
    let mp = MultiPolygon::from_raw((0..8).collect(), rings.to_vec(), polygons.to_vec());
    for first in 0..=mp.len() {
        for last in first..=mp.len() {
            let part = mp.slice(first..last).unwrap();
            let start = polygons[first] as usize;
            let end = polygons[last] as usize;
            let expected = rings[start] as usize..rings[end] as usize;
            assert_eq!(part.coord_range(), expected);
            assert_eq!(part.coords(), &mp.coords()[expected]);
            assert_eq!(part.ring_ranges().len(), end - start);
            let mut ranges = part.ring_ranges();
            for poly in part.iter() {
                assert_eq!(poly.coords(), &mp.coords()[poly.coord_range()]);
                assert_eq!(poly.ring_ranges().len(), poly.len());
                for (range, ring) in poly.ring_ranges().zip(poly.rings()) {
                    assert_eq!(&mp.coords()[range.clone()], ring.coords());
                    assert_eq!(ranges.next(), Some(range));
                }
            }
            assert_eq!(ranges.next(), None);
        }
    }
    let second = mp.get(1).unwrap();
    assert_eq!(second.coord_range(), 2..2);
    assert_eq!(second.ring_ranges().len(), 0);
    let third = mp.get(2).unwrap();
    assert_eq!(third.ring_ranges().collect::<Vec<_>>(), [2..2, 2..5]);
    assert_eq!(third.hole_indices().collect::<Vec<_>>(), [0]);
}

#[test]
fn winding_groups_borrow_selected_rings_in_either_orientation() {
    let mut boundaries = Vec::with_capacity(5);
    let ptr = boundaries.as_ptr();
    for direction in [1, -1] {
        let mut rings = MultiLineString::new();
        rings.push_line_string([[99, 99]]);
        rings.push_line_string([[0, 0], [8, 0], [0, 8], [0, 0]]);
        rings.push_line_string([[1, 1], [1, 2], [2, 1]]);
        rings.push_line_string([[10, 0], [12, 0], [10, 2]]);
        rings.push_line_string([]);
        rings.transform_in_place(|[x, y]| [x * direction, *y]);
        let selected = rings.slice(1..4).unwrap();
        let grouped = selected.group_rings_by_winding(&mut boundaries).unwrap();
        assert_eq!(grouped.polygon_offsets(), &[0, 2, 3]);
        assert_eq!(grouped.polygon_offsets().as_ptr(), ptr);
        assert!(std::ptr::eq(grouped.coord_buffer(), rings.coord_buffer()));
        assert!(std::ptr::eq(
            grouped.ring_offsets(),
            selected.line_offsets()
        ));
        assert_eq!(grouped.coord_range(), 1..11);
        assert_eq!(
            grouped.ring_ranges().collect::<Vec<_>>(),
            [1..5, 5..8, 8..11]
        );
        let first = grouped.get(0).unwrap();
        assert_eq!(first.hole_indices().collect::<Vec<_>>(), [4]);
        assert_eq!(grouped.get(1).unwrap().coord_range(), 8..11);
        assert_eq!(grouped.to_owned().ring_offsets(), &[0, 4, 7, 10]);
    }
}

#[test]
fn grouping_preserves_empty_selections_and_rejects_indeterminate_winding() {
    let coords = [
        [0., 0.],
        [1., 0.],
        [1., 1.],
        [2., 2.],
        [f64::NAN, 1.],
        [0., 0.],
    ];
    let mut scratch = vec![23, 34];
    let empty = MultiLineStringView::from_raw(&coords, &[3]);
    let polygons = empty.group_rings_by_winding(&mut scratch).unwrap();
    assert_eq!(polygons.polygon_offsets(), &[0]);
    assert_eq!(polygons.coord_range(), 3..3);

    for offsets in [&[0, 3, 3][..], &[0, 3, 4], &[0, 3, 6]] {
        let lines = MultiLineStringView::from_raw(&coords, offsets);
        assert!(lines.group_rings_by_winding(&mut scratch).is_none());
        assert!(scratch.is_empty());
    }
    let flat = MultiLineStringView::from_raw(&[[0, 0], [1, 1], [2, 2]], &[0, 3]);
    assert!(flat.group_rings_by_winding(&mut scratch).is_none());
}

#[cfg(feature = "geozero")]
#[test]
fn winding_recovers_polygon_boundaries_in_wkt_fixtures() {
    use flatgeom::{Geometry2, geozero::ToFlatgeom};
    use geozero::wkt::Wkt;

    let mut groups = Vec::new();
    for data in [
        include_str!("../fixtures/nl_plots.wkt"),
        include_str!("../fixtures/nl_zones.wkt"),
    ] {
        let Geometry2::MultiPolygon(original) = Wkt(data).to_flatgeom().unwrap() else {
            panic!("expected MultiPolygon");
        };
        let rings = MultiLineStringView::from_raw(original.coords(), original.ring_offsets());
        let recovered = rings.group_rings_by_winding(&mut groups).unwrap();
        assert_eq!(recovered.polygon_offsets(), original.polygon_offsets());
        assert!(recovered.iter().eq(original.iter()));
    }
}
