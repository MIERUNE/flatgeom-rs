#![no_std]

extern crate alloc;

#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeExamples;

mod geometry;

#[cfg(feature = "geozero")]
pub mod geozero;

#[cfg(feature = "geo-traits")]
pub mod geo_traits;

pub use geometry::*;
