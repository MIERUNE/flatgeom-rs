//! Postcard timings for floating-point MultiPolygons. Run with
//! cargo run --release --example postcard_coords --features serde-bytes
//! Optional arguments are files containing one XY or XYZ MultiPolygon WKT per line.
//! Each geometry is encoded separately. Missing heights and UVs are zero.
//! The direct decoder reads the ordinary format without a temporary length vector.

use std::hint::black_box;
use std::time::{Duration, Instant};

use flatgeom::{Coord, Geometry3, MultiPolygon, MultiPolygonRef, geozero::ToFlatgeom};
use geozero::wkt::Wkt;
use serde::{
    Deserialize, Serialize,
    de::{DeserializeOwned, Error, SeqAccess, Visitor},
};

#[derive(Serialize, Deserialize)]
#[serde(bound(
    serialize = "[f64; N]: Serialize",
    deserialize = "[f64; N]: Deserialize<'de>"
))]
struct Packed<const N: usize>(
    #[serde(with = "flatgeom::multi_polygon_bytes")] MultiPolygon<[f64; N]>,
);

struct Offsets {
    polygons: Vec<u32>,
    rings: Vec<u32>,
}

impl<'de> Deserialize<'de> for Offsets {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct LengthsVisitor;
        impl<'de> Visitor<'de> for LengthsVisitor {
            type Value = Offsets;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("polygon count, ring counts and ring lengths")
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                fn read<'de, A: SeqAccess<'de>>(seq: &mut A, n: u32) -> Result<Vec<u32>, A::Error> {
                    let mut offsets = Vec::with_capacity(1 + (n as usize).min(16384));
                    let mut end = 0u32;
                    offsets.push(end);
                    for _ in 0..n {
                        let len = seq
                            .next_element::<u32>()?
                            .ok_or_else(|| A::Error::custom("truncated topology"))?;
                        end = end
                            .checked_add(len)
                            .ok_or_else(|| A::Error::custom("offset overflow"))?;
                        offsets.push(end);
                    }
                    Ok(offsets)
                }
                let n = seq
                    .next_element::<u32>()?
                    .ok_or_else(|| A::Error::custom("missing polygon count"))?;
                let polygons = read(&mut seq, n)?;
                let rings = read(&mut seq, *polygons.last().unwrap())?;
                if seq.next_element::<u32>()?.is_some() {
                    return Err(A::Error::custom("trailing lengths"));
                }
                Ok(Offsets { polygons, rings })
            }
        }
        d.deserialize_seq(LengthsVisitor)
    }
}

fn decode_direct<T: Coord + DeserializeOwned>(bytes: &[u8]) -> MultiPolygon<T> {
    let (coords, offsets): (Vec<T>, Offsets) = postcard::from_bytes(bytes).unwrap();
    assert_eq!(*offsets.rings.last().unwrap() as usize, coords.len());
    MultiPolygon::from_raw_unchecked(coords, offsets.rings, offsets.polygons)
}

// Report the median time per pass over all features, alternating the order.
fn measure<const N: usize>(cases: [&mut dyn FnMut(); N]) -> [f64; N] {
    let mut samples = [[0.; 11]; N];
    for round in 0..12 {
        for i in 0..N {
            let idx = (i + round) % N;
            let start = Instant::now();
            let mut iterations = 0;
            while start.elapsed() < Duration::from_millis(15) {
                cases[idx]();
                iterations += 1;
            }
            if round > 0 {
                samples[idx][round - 1] =
                    start.elapsed().as_secs_f64() * 1e6 / f64::from(iterations);
            }
        }
    }
    samples.map(|mut times| {
        times.sort_by(f64::total_cmp);
        times[5]
    })
}

fn run<const D: usize>(items: Vec<MultiPolygon<[f64; D]>>)
where
    [f64; D]: Serialize + DeserializeOwned,
{
    let items: Vec<_> = items.into_iter().map(Packed).collect();
    let normal: Vec<_> = items
        .iter()
        .map(|p| postcard::to_allocvec(&p.0).unwrap())
        .collect();
    let bulk: Vec<_> = items
        .iter()
        .map(|p| postcard::to_allocvec(p).unwrap())
        .collect();
    let decode = |b: &[u8]| postcard::from_bytes::<MultiPolygon<[f64; D]>>(b).unwrap();
    let unpack = |b: &[u8]| postcard::from_bytes::<Packed<D>>(b).unwrap().0;
    for ((mp, n), b) in items.iter().zip(&normal).zip(&bulk) {
        assert_eq!(decode(n), mp.0);
        assert_eq!(decode_direct::<[f64; D]>(n), mp.0);
        assert_eq!(unpack(b), mp.0);
        let (_, n_tail) = postcard::take_from_bytes::<Vec<[f64; D]>>(n).unwrap();
        let (_, b_tail) = postcard::take_from_bytes::<&[u8]>(b).unwrap();
        assert_eq!(n_tail, b_tail);
    }
    let [enc, pack, dec, direct, unpack] = measure([
        &mut || {
            for mp in &items {
                black_box(postcard::to_allocvec(black_box(&mp.0)).unwrap());
            }
        },
        &mut || {
            for mp in &items {
                black_box(postcard::to_allocvec(black_box(mp)).unwrap());
            }
        },
        &mut || {
            for n in &normal {
                black_box(decode(black_box(n)));
            }
        },
        &mut || {
            for n in &normal {
                black_box(decode_direct::<[f64; D]>(black_box(n)));
            }
        },
        &mut || {
            for b in &bulk {
                black_box(unpack(black_box(b)));
            }
        },
    ]);
    for (name, data, encode, decode) in [
        ("serde", &normal, enc, dec),
        ("direct", &normal, enc, direct),
        ("bytes", &bulk, pack, unpack),
    ] {
        let size = data.iter().map(Vec::len).sum::<usize>();
        println!("{D}D {name:8} {size:10} {encode:10.2} {decode:10.2}");
    }
}

fn main() {
    let mut inputs: Vec<_> = std::env::args().skip(1).collect();
    if inputs.is_empty() {
        inputs = vec![
            "fixtures/nl_plots.wkt".into(),
            "fixtures/nl_zones.wkt".into(),
        ];
    }
    for path in inputs {
        let mut shapes = Vec::new();
        for line in std::fs::read_to_string(&path)
            .unwrap()
            .lines()
            .filter(|s| !s.trim().is_empty())
        {
            let Geometry3::MultiPolygon(mp) = Wkt(line).to_flatgeom().unwrap() else {
                panic!("expected a MultiPolygon")
            };
            shapes.push(mp);
        }
        assert!(!shapes.is_empty());
        let count = shapes.iter().map(|p| p.coords().len()).sum::<usize>();
        println!("{path} ({} records, {count} vertices)", shapes.len());
        println!("   format        bytes encode(us) decode(us)");
        run(shapes
            .iter()
            .map(|mp| mp.transform(|&[x, y, _]| [x, y]))
            .collect());
        let with_uv = shapes
            .iter()
            .map(|mp| mp.transform(|&[x, y, z]| [x, y, z, 0., 0.]))
            .collect();
        run(shapes);
        run(with_uv);
    }
}
