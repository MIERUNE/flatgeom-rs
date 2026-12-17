use flatgeom::{
    LineStringRef, MultiLineStringRef, MultiLineStringView, MultiPolygon, MultiPolygonRef,
    PolygonRef,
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
