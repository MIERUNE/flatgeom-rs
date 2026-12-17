# flatgeom-rs

[![Test](https://github.com/MIERUNE/flatgeom-rs/actions/workflows/Test.yml/badge.svg)](https://github.com/MIERUNE/flatgeom-rs/actions/workflows/Test.yml)
[![codecov](https://codecov.io/gh/MIERUNE/flatgeom-rs/graph/badge.svg?token=iFJds9bJoo)](https://codecov.io/gh/MIERUNE/flatgeom-rs)

Geospatial primitives for Rust. Each geometry uses flat coordinate arrays and offsets instead of nested vectors.

The API is experimental.

## Borrowing line strings

A `MultiLineStringView` borrows two arrays, one for coordinates and one for
offsets. The offsets `[0, 2, 5]` split the coordinates into two lines,
`coords[0..2]` and `coords[2..5]`.

```rust
use flatgeom::{MultiLineString, MultiLineStringRef, MultiLineStringView};

let coords = [[0, 0], [1, 1], [5, 5], [6, 6], [7, 7]];
let lines = MultiLineStringView::try_from_raw(&coords, &[0, 2, 5]).unwrap();

let second = lines.slice(1..2).unwrap();
assert_eq!(second.line_offsets(), &[2, 5]);
assert_eq!(second.coord_range(), 2..5);
assert_eq!(second.coord_buffer(), &coords);
assert_eq!(second.coords(), &coords[2..5]);

let mut output = MultiLineString::new();
second.transform_into(&mut output, |[x, y]| [x * 2, y * 2]);
assert_eq!(output.line_offsets(), &[0, 3]);
assert_eq!(output.coords(), &[[10, 10], [12, 12], [14, 14]]);
```

`slice` takes constant time and keeps the original offsets. `transform_into`
writes just the selected line to `output`, reusing its buffers. The offsets
in `output` start at zero.

## Reading rings from a tile

`CompactPaths` takes ownership of a decoder's boxed coordinates and offsets.
It checks the offsets once. A single nonempty path can omit the offsets.
Use `CompactPathsView` to borrow the slices or `CompactPathsBuilder` to build
paths incrementally.

```rust
use flatgeom::{CompactPaths, MultiLineStringRef, MultiPolygonRef, PolygonRef};

let points = Box::new([
    [0, 0], [8, 0], [0, 8],    // exterior
    [1, 1], [1, 2], [2, 1],    // hole
    [10, 0], [12, 0], [10, 2], // next exterior
]);
let paths = CompactPaths::try_from_raw(points, Box::new([0, 3, 6, 9])).unwrap();
let mut single = [0; 2]; // space for a missing pair of offsets
let rings = paths.as_view().try_as_multi_line_string(&mut single).unwrap();
let mut groups = Vec::new();
let polygons = rings.group_rings_by_winding(&mut groups).unwrap();

assert_eq!(polygons.polygon_offsets(), &[0, 2, 3]);
let first = polygons.get(0).unwrap();
assert_eq!(first.ring_ranges().collect::<Vec<_>>(), [0..3, 3..6]);
assert_eq!(polygons.get(1).unwrap().coord_range(), 6..9);
```

Each exterior must precede its holes. The first ring sets the exterior
winding. A zero or non-finite signed area makes grouping return `None`.
`coord_range()`, `line_ranges()` and `ring_ranges()` index the original
coordinate buffer, even after slicing.

## Looking up indexed vertices

`bounds_by` can compute the bounds of a polygon stored as vertex indices
without building a second geometry. When you need the coordinates,
`extend_transformed` writes them to the end of an existing buffer.

```rust
use flatgeom::{MultiPolygon, MultiPolygonRef};

let vertices = [[1., 4., 2.], [5., 3., 1.], [2., 0., 7.]];
let mut ids = MultiPolygon::new();
ids.push_exterior([0u32, 1, 2]);
let lookup = |&i: &u32| vertices[i as usize];
let bounds = ids.bounds_by(lookup);
assert_eq!(bounds, Some(([1., 0., 1.], [5., 4., 7.])));

let mut out = MultiPolygon::new();
ids.extend_transformed(&mut out, lookup);
assert_eq!(out.bounds(), bounds);
```

`bounds()` returns the minimum and maximum along each axis. Both methods
return `None` for empty input or a NaN in any output component.

## Skipping empty polygons

In a `MultiPolygon`, ring offsets index coordinates and polygon offsets index
rings. Here the polygon offsets `[0, 0, 1]` describe an empty polygon followed
by a triangle.

```rust
use flatgeom::{MultiPolygon, MultiPolygonRef, MultiPolygonView, PolygonRef};

let coords = [[0, 0], [3, 0], [0, 3], [0, 0]];
let polygons = MultiPolygonView::try_from_raw(&coords, &[0, 4], &[0, 0, 1]).unwrap();

let mut output = MultiPolygon::new();
for polygon in polygons.iter().filter(|p| !p.is_empty()) {
    output.try_push(&polygon).unwrap();
}

assert_eq!(output.polygon_offsets(), &[0, 1]);
assert_eq!(output.ring_offsets(), &[0, 4]);
assert_eq!(output.coords(), &coords);
```

`try_push` copies the ring as stored, including the repeated vertex at the end.

## Triangulating a wall

This example uses `earcut = "0.4.5"`. For a wall parallel to the XZ plane,
pass X and Z to the triangulator and keep the original XYZ vertices.
The hole starts and triangle indices both refer to positions in `wall.coords()`.

```rust
use earcut::Earcut;
use flatgeom::{Polygon3, PolygonRef};

let mut wall = Polygon3::<f64>::new();
wall.push_ring([[0., 5., 0.], [4., 5., 0.], [4., 5., 3.], [0., 5., 3.]]);
wall.push_ring([[1., 5., 1.], [1., 5., 2.], [3., 5., 2.], [3., 5., 1.]]);

let holes: Vec<u32> = wall.hole_indices().collect();
let mut triangles = Vec::new();
let xz = wall.coords().iter().map(|&[x, _, z]| [x, z]);
Earcut::new().earcut(xz, &holes, &mut triangles);

assert_eq!(holes, [4]);
assert_eq!(triangles.len(), 8 * 3);
```

## Cargo features

`geozero` is enabled by default. `geo-traits` and `serde` are opt-in features.
For `no_std` with `alloc`, set `default-features = false`. `serde` works in
`no_std`, but `geozero` and `geo-traits` require `std`.

With `serde-bytes`, add `#[serde(with = "flatgeom::multi_polygon_bytes")]` to a
`MultiPolygon<[f64; N]>` field to write its coordinates as one little-endian
byte string in binary formats. Use the same annotation when reading the data.
Human-readable formats and unannotated fields keep their usual representation.

The `geo-types` feature enables `geo-traits` and its `to_geo` conversions.
To import traits such as `geo_traits::to_geo::ToGeoPoint`, add
`geo-traits = "0.3"` to your own `Cargo.toml`.
