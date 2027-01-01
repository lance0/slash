//! Focused synthetic lookup benchmark for PGO/BOLT experiments.
//!
//! Speeds slash and ipnet lookups on synthetic scattered routes at 4k, 200k and 1M keys.
//! Not part of the library or its gates; used to measure whether compiler profiles move
//! lookup time beyond code-layout noise. Prints one TSV line per cell and arm:
//!
//!   size  kind  arm  ns_per_lookup
//!
//! `--train` runs the same cells on a different synthetic seed for profile collection.

#[path = "../routes.rs"]
#[allow(dead_code)]
mod routes;

use std::collections::hash_map::DefaultHasher;
use std::hash::{BuildHasher, BuildHasherDefault, Hash};
use std::hint::black_box;
use std::time::Instant;

use hashbrown::HashTable;
use ipnet::{IpNet, Ipv4Net, Ipv6Net};
use rustc_hash::FxBuildHasher;
use slash_hash::{Path, V4Prefix, V6Prefix};

use routes::Random;

type Slot<K> = (K, u32);
type Table<K> = HashTable<Slot<K>>;

#[derive(Clone, Copy)]
struct Query<K> {
    key: K,
    id: u32,
}

const ABSENT: u32 = u32::MAX;
const QUERIES: usize = 200_000;

trait Kind: Copy + Eq + Hash + 'static {
    type Ipnet: Copy + Eq + Hash + 'static;
    const NAME: &'static str;
    fn generate(count: usize, seed: u64) -> Vec<Self>;
    fn ipnet(self) -> Self::Ipnet;
}

impl Kind for V6Prefix {
    type Ipnet = Ipv6Net;
    const NAME: &'static str = "v6prefix";
    fn generate(count: usize, seed: u64) -> Vec<Self> {
        routes::scattered_v6(&mut Random(seed), count)
    }
    fn ipnet(self) -> Ipv6Net {
        Ipv6Net::new_assert(self.addr(), self.prefix_len())
    }
}

impl Kind for V4Prefix {
    type Ipnet = Ipv4Net;
    const NAME: &'static str = "v4prefix";
    fn generate(count: usize, seed: u64) -> Vec<Self> {
        routes::scattered_v4(&mut Random(seed), count)
    }
    fn ipnet(self) -> Ipv4Net {
        Ipv4Net::new_assert(self.addr(), self.prefix_len())
    }
}

impl Kind for Path {
    type Ipnet = (IpNet, u32);
    const NAME: &'static str = "mixedpaths";
    fn generate(count: usize, seed: u64) -> Vec<Self> {
        let mut random = Random(seed);
        let v4 = routes::scattered_v4(&mut random, count / 2 + 1_000);
        let v6 = routes::scattered_v6(&mut random, count / 8 + 1_000);
        let mut mixed: Vec<slash_hash::Prefix> = v4
            .into_iter()
            .map(slash_hash::Prefix::V4)
            .chain(v6.into_iter().map(slash_hash::Prefix::V6))
            .collect();
        random.shuffle(&mut mixed);
        let mut paths = routes::paths(&mut random, &mixed, count);
        random.shuffle(&mut paths);
        paths
    }
    fn ipnet(self) -> (IpNet, u32) {
        match self {
            Self::V4(path) => (IpNet::V4(path.prefix().ipnet()), path.path_id()),
            Self::V6(path) => (IpNet::V6(path.prefix().ipnet()), path.path_id()),
        }
    }
}

struct Workload<K> {
    present: Vec<Query<K>>,
    hits: Vec<Query<K>>,
    misses: Vec<Query<K>>,
}

impl<K: Copy> Workload<K> {
    fn new(routes: &[K], size: usize, seed: u64) -> Self {
        assert!(routes.len() >= 2 * size);
        let mut random = Random(seed);
        let mut order = |count: usize| {
            let target = count.max(QUERIES);
            let mut order = Vec::with_capacity(target);
            while order.len() < target {
                let mut pass: Vec<u32> = (0..count as u32).collect();
                random.shuffle(&mut pass);
                let need = target - order.len();
                order.extend(pass.into_iter().take(need));
            }
            order
        };
        let hit_order = order(size);
        let miss_order = order(size);
        let present: Vec<Query<K>> = routes[..size]
            .iter()
            .enumerate()
            .map(|(i, &key)| Query { key, id: i as u32 })
            .collect();
        let absent: Vec<Query<K>> = routes[size..2 * size]
            .iter()
            .map(|&key| Query { key, id: ABSENT })
            .collect();
        let hits = hit_order.iter().map(|&i| present[i as usize]).collect();
        let misses = miss_order.iter().map(|&i| absent[i as usize]).collect();
        Self {
            present,
            hits,
            misses,
        }
    }
}

fn build<K: Hash + Eq + Copy, S: BuildHasher>(present: &[Query<K>], hasher: &S) -> Table<K> {
    let mut table = Table::with_capacity(present.len());
    for query in present {
        let hash = hasher.hash_one(query.key);
        table.insert_unique(hash, (query.key, query.id), |slot| hasher.hash_one(slot.0));
    }
    table
}

#[inline(never)]
fn look_up<K: Hash + Eq + Copy, S: BuildHasher>(
    table: &Table<K>,
    hasher: &S,
    queries: &[Query<K>],
) -> usize {
    let mut wrong = 0;
    for query in queries {
        let hash = hasher.hash_one(query.key);
        let found = table.find(hash, |slot| slot.0 == query.key);
        match found {
            Some(slot) => wrong += usize::from(slot.1 != query.id),
            None => wrong += usize::from(query.id != ABSENT),
        }
    }
    wrong
}

fn measure(count: usize, work: impl FnOnce() -> usize) -> f64 {
    let start = Instant::now();
    let wrong = black_box(work());
    let nanos = start.elapsed().as_nanos();
    assert_eq!(wrong, 0, "wrong lookup results out of {count}");
    nanos as f64 / count as f64
}

fn median(values: &mut [f64]) -> f64 {
    values.sort_by(|a, b| a.total_cmp(b));
    values[values.len() / 2]
}

fn timed<K: Hash + Eq + Copy, S: BuildHasher>(
    table: &Table<K>,
    hasher: &S,
    queries: &[Query<K>],
    passes: usize,
) -> f64 {
    let mut times = Vec::with_capacity(passes);
    for _ in 0..passes {
        times.push(measure(queries.len(), || look_up(table, hasher, queries)));
    }
    median(&mut times)
}

fn print_row(size: usize, kind: &str, arm: &str, ns: f64) {
    println!("{size}\t{kind}\t{arm}\t{ns:.3}");
}

fn run<K: Kind>(size: usize, workload: &Workload<K>, passes: usize) {
    let fx = FxBuildHasher;
    let std = BuildHasherDefault::<DefaultHasher>::default();
    let slash_fx = build(&workload.present, &fx);
    let slash_std = build(&workload.present, &std);

    let ipnet_present: Vec<Query<K::Ipnet>> = workload
        .present
        .iter()
        .map(|query| Query {
            key: query.key.ipnet(),
            id: query.id,
        })
        .collect();
    let ipnet_hits: Vec<Query<K::Ipnet>> = workload
        .hits
        .iter()
        .map(|query| Query {
            key: query.key.ipnet(),
            id: query.id,
        })
        .collect();
    let ipnet_table = build(&ipnet_present, &fx);
    let ipnet_std_table = build(&ipnet_present, &std);

    print_row(
        size,
        K::NAME,
        "slash-fx-hit",
        timed(&slash_fx, &fx, &workload.hits, passes),
    );
    print_row(
        size,
        K::NAME,
        "slash-fx-miss",
        timed(&slash_fx, &fx, &workload.misses, passes),
    );
    print_row(
        size,
        K::NAME,
        "slash-std-hit",
        timed(&slash_std, &std, &workload.hits, passes),
    );
    print_row(
        size,
        K::NAME,
        "ipnet-fx-hit",
        timed(&ipnet_table, &fx, &ipnet_hits, passes),
    );
    print_row(
        size,
        K::NAME,
        "ipnet-std-hit",
        timed(&ipnet_std_table, &std, &ipnet_hits, passes),
    );
}

const SIZES: [usize; 3] = [4_096, 200_000, 1_000_000];

fn benchmark(seed: u64, passes: usize) {
    let max = 2 * SIZES[SIZES.len() - 1];
    fn setup<K: Kind>(max: usize, seed: u64, out: &mut Vec<(usize, Workload<K>)>) {
        let mut routes = K::generate(max, seed);
        let mut random = Random(seed ^ 0x9e37_79b9_7f4a_7c15);
        random.shuffle(&mut routes);
        for &size in SIZES.iter() {
            let workload = Workload::new(&routes, size, seed ^ u64::from(size as u32));
            out.push((size, workload));
        }
    }

    let mut v6: Vec<(usize, Workload<V6Prefix>)> = Vec::new();
    setup::<V6Prefix>(max, seed, &mut v6);
    let mut v4: Vec<(usize, Workload<V4Prefix>)> = Vec::new();
    setup::<V4Prefix>(max, seed.wrapping_add(1), &mut v4);
    let mut paths: Vec<(usize, Workload<Path>)> = Vec::new();
    setup::<Path>(max, seed.wrapping_add(2), &mut paths);

    for ((size, wl), _) in v6.iter().zip(0..) {
        run(*size, wl, passes);
    }
    for (size, wl) in &v4 {
        run(*size, wl, passes);
    }
    for (size, wl) in &paths {
        run(*size, wl, passes);
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let train = args.iter().any(|arg| arg == "--train");
    let passes = args
        .iter()
        .position(|arg| arg == "--passes")
        .and_then(|i| args.get(i + 1))
        .and_then(|value| value.parse().ok())
        .unwrap_or(if train { 2 } else { 5 });
    let seed = if train { 0x5eed } else { 0xbeef };
    benchmark(seed, passes);
}
