//! How long do lookups, inserts and withdrawals take? The arms, cells and rules are in design
//! section 6.
//!
//! This prints one line per cell and arm, for `report` to read. It judges nothing itself.

use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hash};
use std::hint::black_box;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use hashbrown::HashTable;
use hashbrown::hash_table::Entry;
use ipnet::{IpNet, Ipv4Net, Ipv6Net};
use rustc_hash::FxBuildHasher;
use slash_hash::{Path, Prefix, V4Path, V4Prefix, V6Path, V6Prefix};

use crate::GROUP_WIDTH;
use crate::baseline::{v4_net, v4_tuple, v6_net, v6_tuple};
use crate::routes::{self, Public, Random};
use crate::spread::FX;

/// Gate G4: slash's time over `ipnet`'s, at most.
pub const LIMIT: f64 = 1.15;
/// The cells with a limit of their own, and that limit. Two runs that don't count put them on
/// the 15% line. Design section 6 lists this as the only exception.
pub const EXCEPTION: ([&str; 2], f64) = (
    [
        "200k IPv6 prefixes, scattered, 4-byte value, Fx, hit",
        "200k IPv6 prefixes, scattered, 128-byte value, Fx, hit",
    ],
    1.2,
);
/// The limit for consecutive IPv6 /64s, where slash has to be 10 times faster.
const CONSECUTIVE_LIMIT: f64 = 0.1;
/// Where the keys of that cell come from. No other cell has this source.
const CONSECUTIVE: &str = "consecutive";

/// A cell that G4 judges. A cell with another name or role has no limit.
pub struct Gated {
    pub name: String,
    pub role: &'static str,
    pub limit: f64,
}

/// Every G4 cell. The public ones count only if there is a public table.
pub fn g4_cells(public: bool) -> Vec<Gated> {
    let mut cells = vec![Gated {
        name: format!("60k IPv6 /64s, {CONSECUTIVE}, 4-byte value, Fx, hit"),
        role: REQUIRED,
        limit: CONSECUTIVE_LIMIT,
    }];
    let sources: &[&str] = if public {
        &["scattered", "public"]
    } else {
        &["scattered"]
    };
    for source in sources {
        for keys in ["200k IPv6 prefixes", "1M IPv4 prefixes", "1M mixed paths"] {
            for value in [4, 128] {
                for work in ["Fx, hit", "Fx, miss", "std hasher, hit"] {
                    if keys == "1M mixed paths" && work == "Fx, miss" {
                        continue;
                    }
                    let name = format!("{keys}, {source}, {value}-byte value, {work}");
                    let limit = if EXCEPTION.0.contains(&name.as_str()) {
                        EXCEPTION.1
                    } else {
                        LIMIT
                    };
                    cells.push(Gated {
                        name,
                        role: DECIDING,
                        limit,
                    });
                }
            }
        }
    }
    cells
}

/// The G4 limit of a cell, if it has one.
pub fn limit(name: &str, role: &str) -> Option<f64> {
    let mut cells = g4_cells(true).into_iter();
    let cell = cells.find(|cell| cell.name == name && cell.role == role);
    cell.map(|cell| cell.limit)
}

/// Every cell gets at least the first number of rounds. A quick one goes on for `ENOUGH`, or
/// to the second number.
pub const ROUNDS: (usize, usize) = (5, 15);
const ENOUGH: Duration = Duration::from_millis(500);
/// A shorter pass is too quick to time. Small tables are walked in several shuffled orders.
const LOOKUPS: usize = 200_000;
/// What a miss should find.
const ABSENT: u32 = u32::MAX;

pub const TUPLE: &str = "tuple";
pub const IPNET: &str = "ipnet";
pub const AGAIN: &str = "ipnet again";
pub const CONTROL: &str = "layout control";
pub const SLASH: &str = "slash";
pub const PADDED: &str = "slash, padded";
pub const HEADROOM: &str = "headroom";
pub const IDEAL: &str = "ideal spread";

/// One row of a query array. Every arm walks rows of the same size, and only the headroom
/// and ideal-spread arms read the digest.
#[derive(Clone, Copy)]
#[repr(C)]
struct Query<K> {
    key: K,
    digest: u64,
}

/// What a table holds. `repr(C)` keeps the key and the start of the value together.
#[repr(C)]
struct Slot<K, const N: usize> {
    key: K,
    value: [u8; N],
}

impl<K, const N: usize> Slot<K, N> {
    fn new(key: K, id: u32) -> Self {
        let mut value = [0; N];
        value[..4].copy_from_slice(&id.to_le_bytes());
        Self { key, value }
    }

    fn id(&self) -> u32 {
        let [a, b, c, d, ..] = self.value[..] else {
            unreachable!("values have at least 4 bytes")
        };
        u32::from_le_bytes([a, b, c, d])
    }
}

type Table<K, const N: usize> = HashTable<Slot<K, N>>;

/// Where an arm gets a digest.
trait Digest {
    fn of<K: Hash>(&self, query: &Query<K>) -> u64;
    /// For a stored key, when its table grows.
    fn again<K: Hash>(&self, key: &K) -> u64;
}

struct Computed<S>(S);

impl<S: BuildHasher> Digest for Computed<S> {
    #[inline]
    fn of<K: Hash>(&self, query: &Query<K>) -> u64 {
        self.0.hash_one(&query.key)
    }

    #[inline]
    fn again<K: Hash>(&self, key: &K) -> u64 {
        self.0.hash_one(key)
    }
}

/// The digest in the query. A table never grows in the cells that use it.
struct Stored;

impl Digest for Stored {
    #[inline]
    fn of<K: Hash>(&self, query: &Query<K>) -> u64 {
        query.digest
    }

    fn again<K: Hash>(&self, _: &K) -> u64 {
        unreachable!("a stored table does not grow")
    }
}

// The timed loops. Each is a function of its own, so that its code can be inspected, and each
// returns how many results were wrong. `SHIFTED` is the layout control.

/// Code that never runs. It moves the loop that follows it to another offset.
#[inline(always)]
fn shift() {
    if black_box(false) {
        for step in 0..black_box(3_u64) {
            black_box(step.wrapping_mul(black_box(5)));
        }
    }
}

#[inline(never)]
fn timed_look_up<K: Hash + Eq, D: Digest, const N: usize, const SHIFTED: bool>(
    table: &Table<K, N>,
    digest: &D,
    queries: &[Query<K>],
    ids: &[u32],
) -> usize {
    if SHIFTED {
        shift();
    }
    let mut wrong = 0;
    for (query, &id) in queries.iter().zip(ids) {
        let found = table.find(digest.of(query), |slot| slot.key == query.key);
        wrong += usize::from(found.map_or(ABSENT, Slot::id) != id);
    }
    wrong
}

#[inline(never)]
fn timed_insert<K: Hash + Eq + Copy, D: Digest, const N: usize, const SHIFTED: bool>(
    table: &mut Table<K, N>,
    digest: &D,
    queries: &[Query<K>],
    ids: &[u32],
) -> usize {
    if SHIFTED {
        shift();
    }
    let mut wrong = 0;
    for (query, &id) in queries.iter().zip(ids) {
        let entry = table.entry(
            digest.of(query),
            |slot| slot.key == query.key,
            |slot| digest.again(&slot.key),
        );
        match entry {
            Entry::Vacant(entry) => _ = entry.insert(Slot::new(query.key, id)),
            Entry::Occupied(_) => wrong += 1,
        }
    }
    wrong
}

#[inline(never)]
fn timed_withdraw<K: Hash + Eq, D: Digest, const N: usize, const SHIFTED: bool>(
    table: &mut Table<K, N>,
    digest: &D,
    queries: &[Query<K>],
    ids: &[u32],
) -> usize {
    if SHIFTED {
        shift();
    }
    let mut wrong = 0;
    for (query, &id) in queries.iter().zip(ids) {
        match table.find_entry(digest.of(query), |slot| slot.key == query.key) {
            Ok(entry) => wrong += usize::from(entry.remove().0.id() != id),
            Err(_) => wrong += 1,
        }
    }
    wrong
}

#[inline(never)]
fn timed_hash<K: Hash, D: Digest, const SHIFTED: bool>(digest: &D, queries: &[Query<K>]) -> u64 {
    if SHIFTED {
        shift();
    }
    queries
        .iter()
        .fold(0, |sum, query| fold(sum, digest.of(query)))
}

/// Depends on the order, so that a compiler can't hash several keys at once.
fn fold(sum: u64, digest: u64) -> u64 {
    sum.rotate_left(1) ^ digest
}

type StdMap<K> = std::collections::HashMap<K, [u8; 4], FxBuildHasher>;

#[inline(never)]
fn timed_std_map<K: Hash + Eq, const SHIFTED: bool>(
    map: &StdMap<K>,
    queries: &[Query<K>],
    ids: &[u32],
) -> usize {
    if SHIFTED {
        shift();
    }
    let mut wrong = 0;
    for (query, &id) in queries.iter().zip(ids) {
        let found = map.get(&query.key);
        wrong += usize::from(found.map_or(ABSENT, |&id| u32::from_le_bytes(id)) != id);
    }
    wrong
}

/// Nanoseconds for each of `count` operations. Stops if any result was wrong, so that a wrong
/// table can't look good.
fn time(count: usize, work: impl FnOnce() -> usize) -> f64 {
    let start = Instant::now();
    let wrong = black_box(work());
    let nanos = start.elapsed().as_nanos();
    assert_eq!(wrong, 0, "wrong results out of {count}");
    nanos as f64 / count as f64
}

/// A slash key, with what people use today for the same route.
trait Route: Copy + Eq + Hash {
    type Tuple: Copy + Eq + Hash;
    type Ipnet: Copy + Eq + Hash;
    const IS_PATH: bool;
    fn tuple(self) -> Self::Tuple;
    fn ipnet(self) -> Self::Ipnet;
}

impl Route for V6Prefix {
    type Tuple = (Ipv6Addr, u8);
    type Ipnet = Ipv6Net;
    const IS_PATH: bool = false;
    fn tuple(self) -> Self::Tuple {
        v6_tuple(self)
    }
    fn ipnet(self) -> Self::Ipnet {
        v6_net(self)
    }
}

impl Route for V4Prefix {
    type Tuple = (Ipv4Addr, u8);
    type Ipnet = Ipv4Net;
    const IS_PATH: bool = false;
    fn tuple(self) -> Self::Tuple {
        v4_tuple(self)
    }
    fn ipnet(self) -> Self::Ipnet {
        v4_net(self)
    }
}

impl Route for V6Path {
    type Tuple = ((Ipv6Addr, u8), u32);
    type Ipnet = (Ipv6Net, u32);
    const IS_PATH: bool = true;
    fn tuple(self) -> Self::Tuple {
        (v6_tuple(self.prefix()), self.path_id())
    }
    fn ipnet(self) -> Self::Ipnet {
        (v6_net(self.prefix()), self.path_id())
    }
}

impl Route for V4Path {
    type Tuple = ((Ipv4Addr, u8), u32);
    type Ipnet = (Ipv4Net, u32);
    const IS_PATH: bool = true;
    fn tuple(self) -> Self::Tuple {
        (v4_tuple(self.prefix()), self.path_id())
    }
    fn ipnet(self) -> Self::Ipnet {
        (v4_net(self.prefix()), self.path_id())
    }
}

impl Route for Path {
    type Tuple = ((IpAddr, u8), u32);
    type Ipnet = (IpNet, u32);
    const IS_PATH: bool = true;
    fn tuple(self) -> Self::Tuple {
        match self {
            Self::V4(path) => {
                let ((addr, len), id) = path.tuple();
                ((addr.into(), len), id)
            }
            Self::V6(path) => {
                let ((addr, len), id) = path.tuple();
                ((addr.into(), len), id)
            }
        }
    }
    fn ipnet(self) -> Self::Ipnet {
        match self {
            Self::V4(path) => (path.ipnet().0.into(), path.path_id()),
            Self::V6(path) => (path.ipnet().0.into(), path.path_id()),
        }
    }
}

/// A slash path as large as a prefix next to a `u32`: 12 bytes for IPv4, or else 24.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
#[repr(C, align(4))]
struct Padded<P>(P);

/// The routes of one table, and some that are not in it.
struct Workload<P> {
    name: &'static str,
    source: &'static str,
    present: Vec<P>,
    absent: Vec<P>,
    /// Shuffled indices into `present`, in one or more full passes.
    order: Vec<u32>,
}

impl<P: Copy> Workload<P> {
    /// The first `size` routes go into the table. Up to as many of the rest are misses.
    fn new(name: &'static str, source: &'static str, routes: &[P], size: usize) -> Self {
        assert!(routes.len() >= size, "{name}, {source}: too few routes");
        let (present, absent) = routes.split_at(size);
        let mut random = Random(size as u64);
        let mut order = Vec::new();
        while order.len() < size.max(LOOKUPS) {
            let mut pass: Vec<u32> = (0..size as u32).collect();
            random.shuffle(&mut pass);
            order.append(&mut pass);
        }
        Self {
            name,
            source,
            present: present.to_vec(),
            absent: absent[..absent.len().min(size)].to_vec(),
            order,
        }
    }
}

/// The query arrays of one kind of key.
struct Queries<K> {
    present: Vec<Query<K>>,
    hits: Vec<Query<K>>,
    misses: Vec<Query<K>>,
}

impl<K: Copy> Queries<K> {
    /// `digest` gets each route's number, counting those in the table first, and its key.
    fn new<P: Copy>(
        load: &Workload<P>,
        key: impl Fn(P) -> K,
        digest: impl Fn(usize, &K) -> u64,
    ) -> Self {
        let routes = load.present.iter().chain(&load.absent).enumerate();
        let mut present: Vec<Query<K>> = routes
            .map(|(number, &route)| {
                let key = key(route);
                let digest = digest(number, &key);
                Query { key, digest }
            })
            .collect();
        let absent = present.split_off(load.present.len());
        let hits = load.order.iter().map(|&i| present[i as usize]).collect();
        let passes = LOOKUPS.div_ceil(absent.len().max(1));
        Self {
            present,
            hits,
            misses: absent.repeat(passes),
        }
    }
}

/// Every array that a workload needs.
struct Arrays<P: Route> {
    tuple: Queries<P::Tuple>,
    ipnet: Queries<P::Ipnet>,
    /// Both the slash and headroom arms walk this one.
    slash: Queries<P>,
    padded: Option<Queries<Padded<P>>>,
    ideal: Queries<P>,
    ids: Ids,
}

/// What each query should find.
struct Ids {
    present: Vec<u32>,
    hits: Vec<u32>,
    misses: Vec<u32>,
}

impl<P: Route> Arrays<P> {
    fn new(load: &Workload<P>) -> Self {
        const {
            assert!(size_of::<Query<P>>() == size_of::<Query<P::Ipnet>>());
            assert!(size_of::<Query<P>>() == size_of::<Query<P::Tuple>>());
            assert!(!P::IS_PATH || size_of::<Query<P>>() == size_of::<Query<Padded<P>>>());
            assert!(!P::IS_PATH || size_of::<Padded<P>>() == size_of::<P::Ipnet>());
        }
        fn fx<K: Hash>(_: usize, key: &K) -> u64 {
            FxBuildHasher.hash_one(key)
        }
        let mut random = Random(7);
        let routes = load.present.len() + load.absent.len();
        let digests: Vec<u64> = (0..routes).map(|_| random.next()).collect();
        let slash = Queries::new(load, |route| route, fx);
        let ids = Ids {
            present: (0..load.present.len() as u32).collect(),
            hits: load.order.clone(),
            misses: vec![ABSENT; slash.misses.len()],
        };
        Self {
            tuple: Queries::new(load, P::tuple, fx),
            ipnet: Queries::new(load, P::ipnet, fx),
            slash,
            padded: P::IS_PATH.then(|| Queries::new(load, Padded, fx)),
            ideal: Queries::new(load, |route| route, |number, _| digests[number]),
            ids,
        }
    }
}

type Round<'a> = dyn Fn(&RandomState) -> Vec<f64> + 'a;

/// One way to do the work of some cells. `round` starts from nothing and gives nanoseconds
/// per operation for each cell. All arms of a round get the same std hasher, seed included.
struct Arm<'a> {
    name: &'static str,
    round: Box<Round<'a>>,
}

impl<'a> Arm<'a> {
    fn new(name: &'static str, round: impl Fn(&RandomState) -> Vec<f64> + 'a) -> Self {
        let round = Box::new(round);
        Self { name, round }
    }
}

fn filled<K: Hash + Eq + Copy, D: Digest, const N: usize>(
    digest: &D,
    queries: &Queries<K>,
    ids: &Ids,
) -> Table<K, N> {
    let mut table = Table::with_capacity(queries.present.len());
    let capacity = table.capacity();
    let wrong = timed_insert::<_, _, N, false>(&mut table, digest, &queries.present, &ids.present);
    assert_eq!((wrong, table.capacity()), (0, capacity));
    table
}

fn look_up<'a, K: Hash + Eq + Copy, D: Digest + 'a, const N: usize, const SHIFTED: bool>(
    name: &'static str,
    queries: &'a Queries<K>,
    ids: &'a Ids,
    digest: fn(&RandomState) -> D,
    misses: bool,
) -> Arm<'a> {
    Arm::new(name, move |std| {
        let digest = digest(std);
        let table = filled::<_, _, N>(&digest, queries, ids);
        let pass = |queries: &[Query<K>], ids: &[u32]| {
            time(queries.len(), || {
                timed_look_up::<_, _, N, SHIFTED>(&table, &digest, queries, ids)
            })
        };
        let mut times = vec![pass(&queries.hits, &ids.hits)];
        if misses {
            times.push(pass(&queries.misses, &ids.misses));
        }
        times
    })
}

fn insert<'a, K: Hash + Eq + Copy, const SHIFTED: bool>(
    name: &'static str,
    queries: &'a Queries<K>,
    ids: &'a Ids,
) -> Arm<'a> {
    Arm::new(name, move |_| {
        let digest = Computed(FxBuildHasher);
        let mut table = Table::<K, 4>::new();
        let (queries, ids) = (&queries.present, &ids.present);
        let nanos = time(queries.len(), || {
            timed_insert::<_, _, 4, SHIFTED>(&mut table, &digest, queries, ids)
        });
        assert_eq!(table.len(), queries.len());
        vec![nanos]
    })
}

/// Takes 1% of the routes out and puts them back, until every route has had its turn.
fn withdraw<'a, K: Hash + Eq + Copy, const SHIFTED: bool>(
    name: &'static str,
    queries: &'a Queries<K>,
    ids: &'a Ids,
) -> Arm<'a> {
    Arm::new(name, move |_| {
        let digest = Computed(FxBuildHasher);
        let mut table = filled::<_, _, 4>(&digest, queries, ids);
        let count = queries.present.len();
        let (queries, ids) = (&queries.hits[..count], &ids.hits[..count]);
        let nanos = time(count, || {
            let batches = queries.chunks(count / 100).zip(ids.chunks(count / 100));
            batches
                .map(|(queries, ids)| {
                    timed_withdraw::<_, _, 4, SHIFTED>(&mut table, &digest, queries, ids)
                        + timed_insert::<_, _, 4, SHIFTED>(&mut table, &digest, queries, ids)
                })
                .sum()
        });
        assert_eq!(table.len(), count);
        vec![nanos]
    })
}

fn hash_alone<'a, K: Hash + Copy, const SHIFTED: bool>(
    name: &'static str,
    queries: &'a Queries<K>,
) -> Arm<'a> {
    let queries = &queries.hits;
    let sum = queries.iter().map(|query| query.digest).fold(0, fold);
    Arm::new(name, move |_| {
        let digest = Computed(FxBuildHasher);
        let work = || usize::from(timed_hash::<_, _, SHIFTED>(&digest, queries) != sum);
        vec![time(queries.len(), work)]
    })
}

fn std_map<'a, K: Hash + Eq + Copy, const SHIFTED: bool>(
    name: &'static str,
    queries: &'a Queries<K>,
    ids: &'a Ids,
) -> Arm<'a> {
    Arm::new(name, move |_| {
        let mut map = StdMap::with_capacity_and_hasher(queries.present.len(), FxBuildHasher);
        let present = queries.present.iter().zip(&ids.present);
        map.extend(present.map(|(query, id)| (query.key, id.to_le_bytes())));
        let work = || timed_std_map::<_, SHIFTED>(&map, &queries.hits, &ids.hits);
        vec![time(queries.hits.len(), work)]
    })
}

/// One line of the report: what was done, and its role in design section 6.
struct Cell {
    what: String,
    role: &'static str,
}

impl Cell {
    fn new(what: impl Into<String>, role: &'static str) -> Self {
        let what = what.into();
        Self { what, role }
    }
}

pub const DECIDING: &str = "deciding";
const REQUIRED: &str = "required";
const REPORTED: &str = "reported";

/// The order of `count` arms in one round. Each round starts with the next arm, and every
/// second one goes backward from there.
fn order(round: usize, count: usize) -> impl Iterator<Item = usize> {
    (0..count).map(move |step| {
        let step = if round.is_multiple_of(2) {
            step
        } else {
            count - step
        };
        (round + step) % count
    })
}

/// Runs all arms in turn, some rounds over.
fn run<P>(load: &Workload<P>, cells: &[Cell], arms: &[Arm], smoke: bool) {
    let (least, most) = if smoke { (2, 2) } else { ROUNDS };
    let (start, clock) = (now(), Instant::now());
    let mut times = vec![Vec::new(); arms.len()];
    for round in 0..most {
        if round >= least && clock.elapsed() > ENOUGH {
            break;
        }
        let std = RandomState::new();
        for arm in order(round, arms.len()) {
            times[arm].push((arms[arm].round)(&std));
        }
    }
    let end = now();
    for (index, cell) in cells.iter().enumerate() {
        let name = format!("{}, {}, {}", load.name, load.source, cell.what);
        let limit = limit(&name, cell.role).map_or("-".into(), |limit| limit.to_string());
        for (arm, times) in arms.iter().zip(&times) {
            print!(
                "{name}\t{}\t{limit}\t{start}\t{end}\t{}",
                cell.role, arm.name
            );
            for round in times {
                print!("\t{:.4}", round[index]);
            }
            println!();
        }
    }
}

/// Milliseconds since 1970, to compare with the driver's log.
fn now() -> u128 {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    now.expect("the clock is past 1970").as_millis()
}

/// Hits, and misses if asked, for every arm.
fn fx_cells<P: Route, const N: usize>(
    load: &Workload<P>,
    arrays: &Arrays<P>,
    role: &'static str,
    misses: bool,
    smoke: bool,
) {
    let Arrays { ids, .. } = arrays;
    let fx = |_: &RandomState| Computed(FxBuildHasher);
    let mut arms = vec![
        look_up::<_, _, N, false>(TUPLE, &arrays.tuple, ids, fx, misses),
        look_up::<_, _, N, false>(IPNET, &arrays.ipnet, ids, fx, misses),
        look_up::<_, _, N, true>(CONTROL, &arrays.ipnet, ids, fx, misses),
        look_up::<_, _, N, false>(SLASH, &arrays.slash, ids, fx, misses),
        look_up::<_, _, N, false>(HEADROOM, &arrays.slash, ids, |_| Stored, misses),
        look_up::<_, _, N, false>(AGAIN, &arrays.ipnet, ids, fx, misses),
        look_up::<_, _, N, false>(IDEAL, &arrays.ideal, ids, |_| Stored, misses),
    ];
    if let Some(padded) = &arrays.padded {
        arms.push(look_up::<_, _, N, false>(PADDED, padded, ids, fx, misses));
    }
    let mut cells = vec![Cell::new(format!("{N}-byte value, Fx, hit"), role)];
    if misses {
        let what = format!("{N}-byte value, Fx, miss");
        cells.push(Cell::new(what, role));
    }
    run(load, &cells, &arms, smoke);
}

fn std_hasher_cell<P: Route, const N: usize>(load: &Workload<P>, arrays: &Arrays<P>, smoke: bool) {
    let Arrays { ids, .. } = arrays;
    let std = |std: &RandomState| Computed(std.clone());
    let arms = [
        look_up::<_, _, N, false>(IPNET, &arrays.ipnet, ids, std, false),
        look_up::<_, _, N, true>(CONTROL, &arrays.ipnet, ids, std, false),
        look_up::<_, _, N, false>(SLASH, &arrays.slash, ids, std, false),
        look_up::<_, _, N, false>(AGAIN, &arrays.ipnet, ids, std, false),
    ];
    let what = format!("{N}-byte value, std hasher, hit");
    run(load, &[Cell::new(what, DECIDING)], &arms, smoke);
}

/// The deciding cells: both hashers, and both sizes of value.
fn deciding<P: Route>(load: &Workload<P>, arrays: &Arrays<P>, misses: bool, smoke: bool) {
    fx_cells::<_, 4>(load, arrays, DECIDING, misses, smoke);
    fx_cells::<_, 128>(load, arrays, DECIDING, misses, smoke);
    std_hasher_cell::<_, 4>(load, arrays, smoke);
    std_hasher_cell::<_, 128>(load, arrays, smoke);
}

/// Inserts with growth, and withdrawals. The headroom and ideal-spread arms have no part
/// here, because a table that grows has to hash the keys it holds again.
fn required(load: &Workload<Path>, arrays: &Arrays<Path>, smoke: bool) {
    let Arrays { ids, .. } = arrays;
    let padded = arrays.padded.as_ref().expect("paths can be padded");
    let arms = [
        insert::<_, false>(TUPLE, &arrays.tuple, ids),
        insert::<_, false>(IPNET, &arrays.ipnet, ids),
        insert::<_, true>(CONTROL, &arrays.ipnet, ids),
        insert::<_, false>(SLASH, &arrays.slash, ids),
        insert::<_, false>(AGAIN, &arrays.ipnet, ids),
        insert::<_, false>(PADDED, padded, ids),
    ];
    let cell = Cell::new("4-byte value, Fx, insert with growth", REQUIRED);
    run(load, &[cell], &arms, smoke);
    let arms = [
        withdraw::<_, false>(TUPLE, &arrays.tuple, ids),
        withdraw::<_, false>(IPNET, &arrays.ipnet, ids),
        withdraw::<_, true>(CONTROL, &arrays.ipnet, ids),
        withdraw::<_, false>(SLASH, &arrays.slash, ids),
        withdraw::<_, false>(AGAIN, &arrays.ipnet, ids),
        withdraw::<_, false>(PADDED, padded, ids),
    ];
    let cell = Cell::new("4-byte value, Fx, withdraw and re-add", REQUIRED);
    run(load, &[cell], &arms, smoke);
}

fn hash_alone_cell<P: Route>(load: &Workload<P>, arrays: &Arrays<P>, smoke: bool) {
    let arms = [
        hash_alone::<_, false>(TUPLE, &arrays.tuple),
        hash_alone::<_, false>(IPNET, &arrays.ipnet),
        hash_alone::<_, true>(CONTROL, &arrays.ipnet),
        hash_alone::<_, false>(SLASH, &arrays.slash),
        hash_alone::<_, false>(AGAIN, &arrays.ipnet),
    ];
    let cell = Cell::new("Fx, hash alone", REPORTED);
    run(load, &[cell], &arms, smoke);
}

fn std_map_cell<P: Route>(load: &Workload<P>, arrays: &Arrays<P>, smoke: bool) {
    let Arrays { ids, .. } = arrays;
    let arms = [
        std_map::<_, false>(TUPLE, &arrays.tuple, ids),
        std_map::<_, false>(IPNET, &arrays.ipnet, ids),
        std_map::<_, true>(CONTROL, &arrays.ipnet, ids),
        std_map::<_, false>(SLASH, &arrays.slash, ids),
        std_map::<_, false>(AGAIN, &arrays.ipnet, ids),
    ];
    let cell = Cell::new("4-byte value, Fx, std HashMap, hit", REPORTED);
    run(load, &[cell], &arms, smoke);
}

/// The cells that every source of routes gets: `size` gives the number of keys.
fn source(
    name: &'static str,
    (v4, v6): (&[V4Prefix], &[V6Prefix]),
    mixed: &[Prefix],
    size: impl Fn(usize) -> usize,
    smoke: bool,
) {
    let load = Workload::new("200k IPv6 prefixes", name, v6, size(200_000));
    deciding(&load, &Arrays::new(&load), true, smoke);
    let load = Workload::new("1M IPv4 prefixes", name, v4, size(1_000_000));
    deciding(&load, &Arrays::new(&load), true, smoke);
    let count = size(1_000_000);
    let paths = routes::paths(&mut Random(3), mixed, count);
    let load = Workload::new("1M mixed paths", name, &paths, count);
    let arrays = Arrays::new(&load);
    deciding(&load, &arrays, false, smoke);
    required(&load, &arrays, smoke);
}

/// Times every cell and prints the results. `smoke` checks that every arm works, with small
/// tables and two rounds, and its times mean nothing.
pub fn run_all(public: Option<Public>, smoke: bool) -> Result<(), String> {
    let size = |keys: usize| if smoke { keys / 20 } else { keys };
    if let Some(public) = &public {
        let (v4, v6) = (size(1_100_000), size(220_000));
        if public.v4.len() < v4 || public.v6.len() < v6 {
            return Err(format!(
                "the public table is too small: this needs {v4} IPv4 and {v6} IPv6 networks"
            ));
        }
    }
    println!("# smoke: {}", if smoke { "yes" } else { "no" });
    println!("# hasher: {FX}");
    println!("# control groups: {GROUP_WIDTH}");
    match &public {
        Some(public) => {
            let (v4, v6) = (public.v4.len(), public.v6.len());
            println!("# public table: {v4} IPv4 and {v6} IPv6 networks");
        }
        None => println!("# public table: NOT RUN, no file was given"),
    }

    let mut random = Random(1);
    let v4 = routes::scattered_v4(&mut random, size(1_250_000));
    let v6 = routes::scattered_v6(&mut random, size(312_500));
    let shuffled = |v4: &[V4Prefix], v6: &[V6Prefix], random: &mut Random| {
        let v4 = v4.iter().copied().map(Prefix::V4);
        let mut mixed: Vec<Prefix> = v4.chain(v6.iter().copied().map(Prefix::V6)).collect();
        random.shuffle(&mut mixed);
        mixed
    };
    let mixed = shuffled(&v4, &v6, &mut random);
    source("scattered", (&v4, &v6), &mixed, size, smoke);
    if let Some(Public {
        v4: mut public_v4,
        v6: mut public_v6,
    }) = public
    {
        random.shuffle(&mut public_v4);
        random.shuffle(&mut public_v6);
        let mixed = shuffled(&public_v4, &public_v6, &mut random);
        source("public", (&public_v4, &public_v6), &mixed, size, smoke);
    }

    let count = size(60_000);
    let run: Vec<V6Prefix> = routes::v6_networks(0x2001_0db8 << 96, 64, count as u32).collect();
    let load = Workload::new("60k IPv6 /64s", CONSECUTIVE, &run, count);
    fx_cells::<_, 4>(&load, &Arrays::new(&load), REQUIRED, false, smoke);

    let few = 4096;
    let load = Workload::new("4k IPv6 prefixes", "scattered", &v6, few);
    fx_cells::<_, 4>(&load, &Arrays::new(&load), REPORTED, true, smoke);
    let load = Workload::new("4k IPv4 prefixes", "scattered", &v4, few);
    fx_cells::<_, 4>(&load, &Arrays::new(&load), REPORTED, true, smoke);
    let paths = routes::paths(&mut random, &mixed, size(1_000_000));
    let load = Workload::new("4k mixed paths", "scattered", &paths, few);
    fx_cells::<_, 4>(&load, &Arrays::new(&load), REPORTED, true, smoke);
    let v6_paths: Vec<V6Path> = paths
        .iter()
        .filter_map(|path| {
            if let Path::V6(path) = path {
                Some(*path)
            } else {
                None
            }
        })
        .collect();
    let load = Workload::new("4k IPv6 paths", "scattered", &v6_paths, few);
    fx_cells::<_, 4>(&load, &Arrays::new(&load), REPORTED, true, smoke);
    let v4_paths: Vec<V4Path> = paths
        .iter()
        .filter_map(|path| {
            if let Path::V4(path) = path {
                Some(*path)
            } else {
                None
            }
        })
        .collect();
    let load = Workload::new("4k IPv4 paths", "scattered", &v4_paths, few);
    fx_cells::<_, 4>(&load, &Arrays::new(&load), REPORTED, true, smoke);

    let load = Workload::new("200k IPv6 prefixes", "scattered", &v6, size(200_000));
    let arrays = Arrays::new(&load);
    hash_alone_cell(&load, &arrays, smoke);
    std_map_cell(&load, &arrays, smoke);
    let load = Workload::new("1M IPv4 prefixes", "scattered", &v4, size(1_000_000));
    let arrays = Arrays::new(&load);
    hash_alone_cell(&load, &arrays, smoke);
    std_map_cell(&load, &arrays, smoke);
    let load = Workload::new("1M mixed paths", "scattered", &paths, size(1_000_000));
    hash_alone_cell(&load, &Arrays::new(&load), smoke);
    println!("# end");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_listed_cells_have_a_limit_of_their_own() {
        for value in ["4", "128"] {
            let name = |keys: &str, end: &str| format!("200k {keys}, {value}-byte value, {end}");
            let scattered = "IPv6 prefixes, scattered";
            assert_eq!(limit(&name(scattered, "Fx, hit"), DECIDING), Some(1.2));
            for other in [
                name(scattered, "Fx, miss"),
                name(scattered, "std hasher, hit"),
                name("IPv6 prefixes, public", "Fx, hit"),
                format!("1M IPv4 prefixes, scattered, {value}-byte value, Fx, hit"),
            ] {
                assert_eq!(limit(&other, DECIDING), Some(1.15), "{other}");
                assert_eq!(limit(&other, REPORTED), None);
                assert_eq!(limit(&format!("{other} "), DECIDING), None);
            }
        }
        assert_eq!(
            limit(
                "60k IPv6 /64s, consecutive, 4-byte value, Fx, hit",
                REQUIRED
            ),
            Some(0.1)
        );
    }

    #[test]
    fn rounds_start_at_different_arms_and_visit_each_once() {
        for count in 4..=8 {
            let mut starts = Vec::new();
            for round in 0..5 {
                let mut arms: Vec<usize> = order(round, count).collect();
                starts.push(arms[0]);
                arms.sort_unstable();
                assert!(arms.into_iter().eq(0..count));
            }
            starts.sort_unstable();
            starts.dedup();
            assert_eq!(starts.len(), count.min(5));
        }
        assert!(order(1, 4).eq([1, 0, 3, 2]));
    }
}
