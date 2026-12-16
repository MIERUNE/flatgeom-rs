use crate::{
    Coord, GeometryCollection, LineString, MultiLineString, MultiPoint, MultiPolygon, Point,
    Polygon,
};

/// A geometry of any supported type.
///
/// With Serde, human-readable formats use a `type` field and collections store
/// their members in `geometries`. Binary formats use Serde's native enum encoding.
#[derive(Debug, Clone)]
pub enum Geometry<T: Coord> {
    Point(Point<T>),
    MultiPoint(MultiPoint<T>),
    LineString(LineString<T>),
    MultiLineString(MultiLineString<T>),
    Polygon(Polygon<T>),
    MultiPolygon(MultiPolygon<T>),
    GeometryCollection(GeometryCollection<T>),
}

pub type Geometry2<C = f64> = Geometry<[C; 2]>;
pub type Geometry3<C = f64> = Geometry<[C; 3]>;

#[cfg(feature = "serde")]
mod serde_impl {
    use super::*;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    // Internally tagged enums need deserialize_any, which Postcard doesn't support.
    // Derive both representations against Geometry without copying the coordinates.
    macro_rules! representation {
        ($name:ident $(, tag = $tag:literal, collection = $collection:literal)?) => {
            #[derive(Serialize, Deserialize)]
            #[serde(remote = "Geometry", rename = "Geometry" $(, tag = $tag)?)]
            enum $name<T: Coord> {
                Point(Point<T>),
                MultiPoint(MultiPoint<T>),
                LineString(LineString<T>),
                MultiLineString(MultiLineString<T>),
                Polygon(Polygon<T>),
                MultiPolygon(MultiPolygon<T>),
                GeometryCollection($(#[serde(with = $collection)])? GeometryCollection<T>),
            }
        };
    }

    representation!(Tagged, tag = "type", collection = "collection");
    representation!(Binary);

    impl<T: Coord + Serialize> Serialize for Geometry<T> {
        fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
            if serializer.is_human_readable() {
                Tagged::serialize(self, serializer)
            } else {
                Binary::serialize(self, serializer)
            }
        }
    }

    impl<'de, T: Coord + Deserialize<'de>> Deserialize<'de> for Geometry<T> {
        fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
            if deserializer.is_human_readable() {
                Tagged::deserialize(deserializer)
            } else {
                Binary::deserialize(deserializer)
            }
        }
    }

    // An internal tag needs a map, but GeometryCollection on its own is a sequence.
    mod collection {
        use super::*;

        #[derive(Serialize, Deserialize)]
        struct Members<G> {
            geometries: G,
        }

        pub(super) fn serialize<T: Coord + Serialize, S: Serializer>(
            geometries: &GeometryCollection<T>,
            serializer: S,
        ) -> Result<S::Ok, S::Error> {
            Members { geometries }.serialize(serializer)
        }

        pub(super) fn deserialize<'de, T: Coord + Deserialize<'de>, D: Deserializer<'de>>(
            deserializer: D,
        ) -> Result<GeometryCollection<T>, D::Error> {
            Ok(Members::deserialize(deserializer)?.geometries)
        }
    }
}
