//! Serde field adapter for `MultiPolygon<[f64; N]>` with `N > 0`.
//!
//! Binary serializers receive one little-endian byte string for all coordinates.
//! Postcard prefixes it with a byte count, so both readers and writers must use
//! this adapter. The topology and human-readable formats stay unchanged.
//! Enabling the feature alone does not change any field.
//!
//! ```
//! use flatgeom::MultiPolygon;
//! use serde::{Deserialize, Serialize};
//!
//! #[derive(Serialize, Deserialize)]
//! struct Feature {
//!     #[serde(with = "flatgeom::multi_polygon_bytes")]
//!     polygons: MultiPolygon<[f64; 5]>,
//! }
//!
//! let mut polygons = MultiPolygon::new();
//! polygons.push_exterior([[0.; 5], [1.; 5], [2.; 5]]);
//! let feature = Feature { polygons };
//! let data = postcard::to_allocvec(&feature).unwrap();
//! let decoded: Feature = postcard::from_bytes(&data).unwrap();
//! assert_eq!(decoded.polygons, feature.polygons);
//! ```

use alloc::vec::Vec;
use core::fmt;
use serde::{Deserialize, Deserializer, Serialize, Serializer, de};

use super::{
    MultiPolygon, MultiPolygonRef, MultiPolygonSerde, from_topology, serialize_multi_polygon,
};

struct Bytes<'a>(&'a [u8]);

impl Serialize for Bytes<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_bytes(self.0)
    }
}

/// Serialize a field using little-endian f64 coordinates in binary formats.
pub fn serialize<S: Serializer, const N: usize>(
    polygon: &MultiPolygon<[f64; N]>,
    serializer: S,
) -> Result<S::Ok, S::Error>
where
    [f64; N]: Serialize,
{
    if serializer.is_human_readable() {
        return polygon.serialize(serializer);
    }
    if N == 0 {
        return Err(serde::ser::Error::custom("zero-width coordinate"));
    }
    #[cfg(target_endian = "little")]
    let bytes = bytemuck::cast_slice(polygon.coords());
    #[cfg(target_endian = "big")]
    let bytes = &polygon
        .coords()
        .as_flattened()
        .iter()
        .flat_map(|v| v.to_le_bytes())
        .collect::<Vec<_>>();
    serialize_multi_polygon(polygon, &Bytes(bytes), serializer)
}

struct Coordinates<const N: usize>(Vec<[f64; N]>);

impl<'de, const N: usize> Deserialize<'de> for Coordinates<N> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Visitor<const N: usize>;

        impl<const N: usize> de::Visitor<'_> for Visitor<N> {
            type Value = Coordinates<N>;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, "a byte string of {N}-component f64 coordinates")
            }

            fn visit_bytes<E: de::Error>(self, bytes: &[u8]) -> Result<Self::Value, E> {
                if bytes.len().checked_rem(size_of::<[f64; N]>()) != Some(0) {
                    return Err(E::invalid_length(bytes.len(), &self));
                }
                // The length prefix can leave the first f64 unaligned.
                let mut coords: Vec<[f64; N]> = bytemuck::pod_collect_to_vec(bytes);
                if cfg!(target_endian = "big") {
                    for value in coords.as_flattened_mut() {
                        *value = f64::from_le_bytes(value.to_ne_bytes());
                    }
                }
                Ok(Coordinates(coords))
            }
        }
        deserializer.deserialize_bytes(Visitor)
    }
}

/// Decode coordinates into an owned buffer and validate the polygon and ring counts.
pub fn deserialize<'de, D: Deserializer<'de>, const N: usize>(
    deserializer: D,
) -> Result<MultiPolygon<[f64; N]>, D::Error>
where
    [f64; N]: Deserialize<'de>,
{
    if deserializer.is_human_readable() {
        return MultiPolygon::deserialize(deserializer);
    }
    let value = MultiPolygonSerde::<Coordinates<N>>::deserialize(deserializer)?;
    from_topology(value.coords.0, &value.topology)
}
