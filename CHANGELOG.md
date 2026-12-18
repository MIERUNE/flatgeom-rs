# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.2.1](https://github.com/MIERUNE/flatgeom-rs/compare/v0.2.0...v0.2.1) - 2026-12-18

### Fixed

- return an error for GeoZero coordinates with fewer than two components
- roll back line and ring inserts when the iterator panics

### Other

- remove unused development dependencies
- declare Rust 1.88 and enable all features on docs.rs
- Show how to triangulate a 3D wall with earcut
- Group ordered rings by winding into borrowed multipolygons
- Add compact paths with optional single-path offsets
- Extend geometry buffers with transformed coordinates
- Expose absolute coordinate, line and ring ranges on views
- Compute bounds from stored or mapped coordinates
- Support opt-in byte encoding for MultiPolygon coordinates
- Expose the closure check on line strings and rings
- Expose capacity controls and raw buffers for owned geometries
- automate release PRs and crates.io publishing with release-plz
