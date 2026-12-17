use flatgeom::{
    CompactPaths, CompactPathsBuilder, CompactPathsView, MultiLineString, MultiLineStringRef,
    MultiLineStringView,
};

#[test]
fn decoded_boxes_are_preserved_even_for_an_explicit_single_path() {
    for offsets in [vec![], vec![0, 3], vec![0, 1, 1, 3]] {
        let points = vec![[3, 4], [0, 2], [2, 1]].into_boxed_slice();
        let offsets = offsets.into_boxed_slice();
        let addresses = (points.as_ptr(), offsets.as_ptr());
        let paths = CompactPaths::try_from_raw(points, offsets).unwrap();
        assert_eq!(paths.bounds(), Some(([0, 1], [3, 4])));
        assert_eq!(paths.as_view().bounds_by(|&[x, _]| [x]), Some(([0], [3])));
        assert!(paths.iter().eq(paths.as_view().iter()));
        assert_eq!(paths.iter().len(), paths.len());
        assert_eq!(paths.coords().as_ptr(), addresses.0);
        assert_eq!(paths.offsets().as_ptr(), addresses.1);
        let mut single = [9; 2];
        let lines = paths
            .as_view()
            .try_as_multi_line_string(&mut single)
            .unwrap();
        assert_eq!(lines.coords().as_ptr(), addresses.0);
        assert!(lines.iter_paths().eq(paths.iter()));
        if paths.offsets().is_empty() {
            assert_eq!(lines.line_offsets(), &[0, 3]);
            assert_eq!(single, [0, 3]);
        } else {
            assert_eq!(lines.line_offsets().as_ptr(), addresses.1);
            assert_eq!(single, [9; 2]);
        }

        let (points, offsets) = paths.into_raw();
        assert_eq!((points.as_ptr(), offsets.as_ptr()), addresses);
    }
}

#[test]
fn equality_compares_paths_across_encodings() {
    let empty = CompactPaths::<u32>::default();
    assert!(empty.is_empty());
    assert_eq!(
        empty,
        CompactPaths::try_from_raw(Box::new([]), Box::new([0])).unwrap()
    );
    assert_ne!(
        empty,
        CompactPaths::try_from_raw(Box::new([]), Box::new([0, 0])).unwrap()
    );

    let implicit: CompactPaths<_> = [[1, 2]].into_iter().collect();
    let explicit = CompactPaths::try_from_raw(Box::new([1, 2]), Box::new([0, 2])).unwrap();
    let split: CompactPaths<_> = [[1], [2]].into_iter().collect();
    assert_eq!(implicit, explicit);
    assert_ne!(implicit.as_view(), split.as_view());
}

#[test]
fn empty_buffer_has_zero_paths_unless_explicitly_delimited() {
    for (offsets, count) in [(&[][..], 0), (&[0], 0), (&[0, 0], 1), (&[0, 0, 0], 2)] {
        let paths = CompactPathsView::<[i32; 2]>::try_from_raw(&[], offsets).unwrap();
        assert_eq!(paths.len(), count);
        assert_eq!(paths.is_empty(), count == 0);
        assert_eq!(paths.bounds(), None);
        let mut single = [9; 2];
        let lines = paths.try_as_multi_line_string(&mut single).unwrap();
        assert_eq!(lines.line_offsets(), vec![0; count + 1]);
        assert_eq!(single, [9; 2]);
    }
}

#[test]
fn invalid_explicit_offsets_are_rejected_consistently() {
    for offsets in [&[0][..], &[0, 2], &[0, 5], &[1, 3], &[0, 2, 1, 3]] {
        let coords = [1, 2, 3];
        let err = CompactPathsView::try_from_raw(&coords, offsets).unwrap_err();
        assert_eq!(err.array(), "line_offsets");
        assert_eq!(
            CompactPaths::try_from_raw(coords.into(), offsets.into()).unwrap_err(),
            err
        );
        assert_eq!(
            MultiLineStringView::try_iter_compact_paths(&coords, offsets).err(),
            Some(err)
        );
    }
}

#[test]
fn builder_and_collect_match_nested_paths_including_repeated_empty_paths() {
    // Exhaust all sequences of up to five paths with zero to three vertices each.
    let mut builder = CompactPathsBuilder::new();
    for count in 0..=5 {
        for encoding in 0..4usize.pow(count) {
            let mut paths = Vec::new();
            let mut coords = Vec::new();
            let mut offsets = vec![0];
            builder.clear();
            for i in 0..count {
                let n = (encoding >> (2 * i)) & 3;
                let path = vec![i; n];
                builder.push(path.iter().copied());
                coords.extend_from_slice(&path);
                offsets.push(coords.len() as u32);
                paths.push(path);
            }
            let view = builder.as_view();
            assert_eq!(view.len(), paths.len());
            assert!(view.iter().rev().eq(paths.iter().rev().map(Vec::as_slice)));
            let owned: CompactPaths<_> = paths.into_iter().collect();
            assert_eq!(owned.is_empty(), count == 0);
            assert_eq!(view.coords(), coords);
            assert_eq!(view.offsets(), owned.offsets());
            assert!(owned.iter().eq(view.iter()));
            let mut single = [0; 2];
            let lines = view.try_as_multi_line_string(&mut single).unwrap();
            assert_eq!(lines.line_offsets(), offsets);
            if count == 0 || (count == 1 && !coords.is_empty()) {
                assert!(owned.offsets().is_empty());
            } else {
                assert_eq!(owned.offsets(), offsets);
            }
        }
    }
}

#[test]
fn builder_can_resume_after_a_panicking_path() {
    use std::panic::{AssertUnwindSafe, catch_unwind};
    let mut builder = CompactPathsBuilder::default();
    builder.push([1, 2]);
    for _ in 0..2 {
        let previous = builder.as_view().coords().to_vec();
        let result = catch_unwind(AssertUnwindSafe(|| {
            builder.push((0..3).inspect(|&i| assert_ne!(i, 2)));
        }));
        assert!(result.is_err());
        assert_eq!(builder.as_view().coords(), previous);
        builder.push([7]);
    }
    let paths = builder.finish();
    assert_eq!(paths.offsets(), &[0, 2, 3, 4]);
    assert_eq!(paths.coords(), &[1, 2, 7, 7]);
}

#[test]
fn append_multiple_features_to_shared_buffers() {
    let mut out = MultiLineString::with_capacity(6, 4);
    let ptr = out.coord_buffer().as_ptr();
    for offsets in [&[][..], &[0, 0, 1, 3]] {
        let view = CompactPathsView::try_from_raw(&[[1, 1], [2, 2], [3, 3]], offsets).unwrap();
        view.try_as_multi_line_string(&mut [0; 2])
            .unwrap()
            .extend_transformed(&mut out, |&[x, y]| [x as f32, y as f32]);
    }
    assert_eq!(out.line_offsets(), &[0, 3, 3, 4, 6]);
    assert_eq!(out.coord_buffer().as_ptr(), ptr);
    assert_eq!(out.slice(1..4).unwrap().coord_range(), 3..6);
    assert_eq!(out.coords()[5], [3., 3.]);
}
