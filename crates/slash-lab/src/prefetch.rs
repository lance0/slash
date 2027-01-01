//! Lab-only experiment: does batching lookups with software prefetch hide memory latency?
//!
//! This is not part of the library and not part of design section 6. It compares the
//! sequential lookup loop of `speed.rs` with a batched path that hashes a batch of keys,
//! prefetches the hashbrown buckets they will probe, and then looks them up.
//!
//! hashbrown 0.17.2 exposes no raw bucket address for an unoccupied probe slot, so the
//! prefetch addresses come from hashbrown's internal bucket layout. The `raw` module
//! documents and checks every assumption. The lookup itself is still `HashTable::find`;
//! every result is checked against the expected id, and the sequential and batched paths
//! are compared directly before timing.

use std::hash::{BuildHasher, Hash};
use std::hint::black_box;
use std::time::{Duration, Instant};

use hashbrown::HashTable;
use rustc_hash::FxBuildHasher;
use slash_hash::Prefix;

use crate::routes::{self, Random};

const LOOKUPS: usize = 200_000;
const ABSENT: u32 = u32::MAX;
/// At least five rounds per group, and up to fifteen while a group is fast.
const ROUNDS: (usize, usize) = (5, 15);
const ENOUGH: Duration = Duration::from_millis(500);

const KIND_NONE: u8 = 0;
const KIND_SLOT: u8 = 1;
const KIND_CTRL: u8 = 2;
const KIND_BOTH: u8 = 3;

/// One row of a query array, as in `speed.rs`.
#[derive(Clone, Copy)]
#[repr(C)]
struct Query<K> {
    key: K,
    digest: u64,
}

/// What a table holds, as in `speed.rs`.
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

// The one part that reaches past hashbrown's public API. Lab-only.
#[allow(unsafe_code)]
mod raw {
    //! hashbrown 0.17.2 keeps its buckets in one allocation:
    //!
    //! ```text
    //! [pad, T_n, ..., T1, T0, | C0, C1, ..., Cn, extra ctrl bytes]
    //!                          ^
    //!                          `data_end` == control pointer
    //! ```
    //!
    //! Bucket `i`'s element starts at `data_end - (i + 1) * size_of::<T>()`, and the control
    //! byte for bucket `i` is at `ctrl + i`. A lookup starts probing at
    //! `hash as usize & (num_buckets() - 1)` and reads the control group there.
    //!
    //! The public API exposes `num_buckets`, `iter_buckets` (occupied indices) and
    //! `get_bucket` (a reference to an occupied bucket). `View::new` derives `data_end` from
    //! one occupied bucket, and checks the address formula on every occupied bucket in
    //! `verify_all` before any timing.

    use std::mem::size_of;

    use hashbrown::HashTable;

    pub struct View {
        ctrl: *const u8,
        mask: usize,
    }

    impl View {
        pub fn new<T>(table: &HashTable<T>) -> Self {
            let buckets = table.num_buckets();
            assert!(buckets.is_power_of_two(), "buckets are a power of two");
            let mut indices = table.iter_buckets();
            let index = indices.next().expect("a table to prefetch must hold a key");
            let slot = table
                .get_bucket(index)
                .expect("iter_buckets yields occupied buckets");
            let end = (slot as *const T as *const u8).wrapping_add((index + 1) * size_of::<T>());
            if let Some(other) = indices.next() {
                let slot = table
                    .get_bucket(other)
                    .expect("iter_buckets yields occupied buckets");
                let expected = end.wrapping_sub((other + 1) * size_of::<T>());
                assert_eq!(
                    slot as *const T as *const u8, expected,
                    "bucket layout changed"
                );
            }
            Self {
                ctrl: end,
                mask: buckets - 1,
            }
        }

        /// Checks the address formula for every occupied bucket. Cheap enough once per
        /// table, and catches a hashbrown layout change before timing.
        pub fn verify_all<T>(table: &HashTable<T>, view: &View) {
            let stride = size_of::<T>();
            assert_eq!(view.mask + 1, table.num_buckets());
            for index in table.iter_buckets() {
                let slot = table
                    .get_bucket(index)
                    .expect("iter_buckets yields occupied buckets");
                let expected = view.ctrl.wrapping_sub((index + 1) * stride);
                assert_eq!(
                    slot as *const T as *const u8, expected,
                    "bucket {index} is not where the prefetch expects it"
                );
            }
        }

        /// Start of bucket `hash`'s slot, where a hit matches its key.
        #[inline(always)]
        pub fn slot_ptr<T>(&self, hash: u64) -> *const u8 {
            let index = hash as usize & self.mask;
            // SAFETY: `index <= mask`, so the address is inside the table's data array.
            // The caller keeps the table alive while prefetching.
            unsafe { self.ctrl.sub((index + 1) * size_of::<T>()) }
        }

        /// Control byte of the first probe group.
        #[inline(always)]
        pub fn ctrl_ptr(&self, hash: u64) -> *const u8 {
            let index = hash as usize & self.mask;
            // SAFETY: control bytes cover `0..=mask` plus a full group after it.
            // The caller keeps the table alive while prefetching.
            unsafe { self.ctrl.add(index) }
        }
    }

    /// A read prefetch into L1. A no-op on targets with no prefetch chosen here.
    #[inline(always)]
    pub fn prefetch(ptr: *const u8) {
        #[cfg(target_arch = "aarch64")]
        unsafe {
            // SAFETY: PRFM is a hint and does not fault or write memory.
            core::arch::asm!(
                "prfm pldl1keep, [{ptr}]",
                ptr = in(reg) ptr,
                options(nostack, preserves_flags)
            );
        }
        #[cfg(target_arch = "x86_64")]
        unsafe {
            // SAFETY: prefetcht0 is a hint and does not fault or write memory.
            core::arch::x86_64::_mm_prefetch::<{ core::arch::x86_64::_MM_HINT_T0 }>(
                ptr as *const i8,
            );
        }
        #[cfg(not(any(target_arch = "aarch64", target_arch = "x86_64")))]
        {
            let _ = ptr;
        }
    }
}

/// Code that never runs. It moves the loop that follows it to another offset.
#[inline(always)]
fn shift() {
    if black_box(false) {
        for step in 0..black_box(3_u64) {
            black_box(step.wrapping_mul(black_box(5)));
        }
    }
}

/// The sequential loop of `speed.rs`, with Fx computed from the key.
#[inline(never)]
fn timed_sequential<K: Hash + Eq, const N: usize, const SHIFTED: bool>(
    table: &Table<K, N>,
    queries: &[Query<K>],
    ids: &[u32],
) -> usize {
    if SHIFTED {
        shift();
    }
    let mut wrong = 0;
    for (query, &id) in queries.iter().zip(ids) {
        let hash = FxBuildHasher.hash_one(&query.key);
        let found = table.find(hash, |slot| slot.key == query.key);
        wrong += usize::from(found.map_or(ABSENT, Slot::id) != id);
    }
    wrong
}

/// Hashes a batch of keys, prefetches their first table buckets, then looks them up.
///
/// `KIND` selects what to prefetch: the slot, the control byte of the first probe group,
/// both, or nothing (a batching control). Hashes are computed once and reused.
#[inline(never)]
fn timed_batch<
    K: Hash + Eq,
    const N: usize,
    const BATCH: usize,
    const KIND: u8,
    const SHIFTED: bool,
>(
    table: &Table<K, N>,
    view: &raw::View,
    queries: &[Query<K>],
    ids: &[u32],
) -> usize {
    if SHIFTED {
        shift();
    }
    let mut wrong = 0;
    let mut hashes = [0_u64; BATCH];
    for (queries, ids) in queries.chunks(BATCH).zip(ids.chunks(BATCH)) {
        let len = queries.len();
        for i in 0..len {
            let hash = FxBuildHasher.hash_one(&queries[i].key);
            hashes[i] = hash;
            if KIND & KIND_SLOT != 0 {
                raw::prefetch(view.slot_ptr::<Slot<K, N>>(hash));
            }
            if KIND & KIND_CTRL != 0 {
                raw::prefetch(view.ctrl_ptr(hash));
            }
        }
        for i in 0..len {
            let query = &queries[i];
            let found = table.find(hashes[i], |slot| slot.key == query.key);
            wrong += usize::from(found.map_or(ABSENT, Slot::id) != ids[i]);
        }
    }
    wrong
}

/// The results of the batched path, for checking against the sequential path.
#[inline(never)]
fn batch_ids<K: Hash + Eq, const N: usize, const BATCH: usize, const KIND: u8>(
    table: &Table<K, N>,
    view: &raw::View,
    queries: &[Query<K>],
) -> Vec<u32> {
    let mut out = Vec::with_capacity(queries.len());
    let mut hashes = [0_u64; BATCH];
    for chunk in queries.chunks(BATCH) {
        let len = chunk.len();
        for i in 0..len {
            let hash = FxBuildHasher.hash_one(&chunk[i].key);
            hashes[i] = hash;
            if KIND & KIND_SLOT != 0 {
                raw::prefetch(view.slot_ptr::<Slot<K, N>>(hash));
            }
            if KIND & KIND_CTRL != 0 {
                raw::prefetch(view.ctrl_ptr(hash));
            }
        }
        for i in 0..len {
            let query = &chunk[i];
            let found = table.find(hashes[i], |slot| slot.key == query.key);
            out.push(found.map_or(ABSENT, Slot::id));
        }
    }
    out
}

/// Nanoseconds for each of `count` operations. Stops if any result was wrong.
fn time(count: usize, work: impl FnOnce() -> usize) -> f64 {
    let start = Instant::now();
    let wrong = black_box(work());
    let nanos = start.elapsed().as_nanos();
    assert_eq!(wrong, 0, "wrong results out of {count}");
    nanos as f64 / count as f64
}

/// The routes of one table, and some that are not in it. Same scheme as `speed.rs`.
struct Workload<P> {
    name: &'static str,
    present: Vec<P>,
    absent: Vec<P>,
    order: Vec<u32>,
}

impl<P: Copy> Workload<P> {
    fn new(name: &'static str, routes: &[P], size: usize) -> Self {
        assert!(routes.len() >= size, "{name}: too few routes");
        let (present, absent) = routes.split_at(size);
        let absent = &absent[..absent.len().min(size)];
        assert!(!absent.is_empty(), "{name}: no routes for misses");
        let mut random = Random(size as u64);
        let mut order = Vec::new();
        while order.len() < size.max(LOOKUPS) {
            let mut pass: Vec<u32> = (0..size as u32).collect();
            random.shuffle(&mut pass);
            order.append(&mut pass);
        }
        Self {
            name,
            present: present.to_vec(),
            absent: absent.to_vec(),
            order,
        }
    }
}

struct Queries<K> {
    present: Vec<Query<K>>,
    hits: Vec<Query<K>>,
    misses: Vec<Query<K>>,
}

impl<K: Copy + Hash> Queries<K> {
    fn new<P: Copy>(load: &Workload<P>, key: impl Fn(P) -> K) -> Self {
        let routes = load.present.iter().chain(&load.absent);
        let mut present: Vec<Query<K>> = routes
            .map(|&route| {
                let key = key(route);
                let digest = FxBuildHasher.hash_one(key);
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

struct Ids {
    present: Vec<u32>,
    hits: Vec<u32>,
    misses: Vec<u32>,
}

impl Ids {
    fn new<P>(load: &Workload<P>, queries: &Queries<P>) -> Self {
        Self {
            present: (0..load.present.len() as u32).collect(),
            hits: load.order.clone(),
            misses: vec![ABSENT; queries.misses.len()],
        }
    }
}

/// Fills a table at the same capacity as `speed.rs`: `with_capacity(present.len())`.
fn filled<K: Hash + Eq + Copy, const N: usize>(queries: &Queries<K>, ids: &Ids) -> Table<K, N> {
    let mut table = Table::with_capacity(queries.present.len());
    let capacity = table.capacity();
    for (query, &id) in queries.present.iter().zip(&ids.present) {
        table.insert_unique(query.digest, Slot::new(query.key, id), |slot| {
            FxBuildHasher.hash_one(slot.key)
        });
    }
    assert_eq!(table.capacity(), capacity);
    table
}

fn run_seq<K: Hash + Eq + Copy, const N: usize, const SHIFTED: bool>(
    queries: &Queries<K>,
    ids: &Ids,
) -> [f64; 2] {
    let table = filled::<K, N>(queries, ids);
    let hit = time(queries.hits.len(), || {
        timed_sequential::<K, N, SHIFTED>(&table, &queries.hits, &ids.hits)
    });
    let miss = time(queries.misses.len(), || {
        timed_sequential::<K, N, SHIFTED>(&table, &queries.misses, &ids.misses)
    });
    [hit, miss]
}

fn run_batch<K: Hash + Eq + Copy, const N: usize, const BATCH: usize, const KIND: u8>(
    queries: &Queries<K>,
    ids: &Ids,
) -> [f64; 2] {
    let table = filled::<K, N>(queries, ids);
    let view = raw::View::new(&table);
    let hit = time(queries.hits.len(), || {
        timed_batch::<K, N, BATCH, KIND, false>(&table, &view, &queries.hits, &ids.hits)
    });
    let miss = time(queries.misses.len(), || {
        timed_batch::<K, N, BATCH, KIND, false>(&table, &view, &queries.misses, &ids.misses)
    });
    [hit, miss]
}

/// Checks that the prefetch addresses are right for every occupied bucket, and that the
/// batched lookup returns exactly what the sequential lookup returns for every query.
fn verify<K: Hash + Eq + Copy, const N: usize>(
    load: &Workload<K>,
    queries: &Queries<K>,
    ids: &Ids,
) {
    let table = filled::<K, N>(queries, ids);
    let view = raw::View::new(&table);
    raw::View::verify_all(&table, &view);
    let mut checked = [0_usize; 2];
    for (cell, (queries, want)) in [(&queries.hits, &ids.hits), (&queries.misses, &ids.misses)]
        .into_iter()
        .enumerate()
    {
        let seq: Vec<u32> = queries
            .iter()
            .map(|query| {
                let hash = FxBuildHasher.hash_one(query.key);
                table
                    .find(hash, |slot| slot.key == query.key)
                    .map_or(ABSENT, Slot::id)
            })
            .collect();
        let batched = batch_ids::<K, N, 32, KIND_BOTH>(&table, &view, queries);
        assert_eq!(&seq, want, "{}: sequential result is wrong", load.name);
        assert_eq!(
            &batched, &seq,
            "{}: batched result differs from sequential",
            load.name
        );
        checked[cell] = queries.len();
    }
    assert!(checked[0] > 0 && checked[1] > 0);
}

fn median(mut values: Vec<f64>) -> f64 {
    values.sort_by(f64::total_cmp);
    let mid = values.len() / 2;
    if values.len() % 2 == 1 {
        values[mid]
    } else {
        (values[mid - 1] + values[mid]) / 2.0
    }
}

/// The order of arms in one round: each round starts with the next arm, and every second
/// one goes backward from there. Same scheme as `speed.rs`.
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

type RoundFn<'a> = Box<dyn Fn() -> [f64; 2] + 'a>;

fn run_group<K: Copy + Hash + Eq, const N: usize>(
    load: &Workload<K>,
    queries: &Queries<K>,
    ids: &Ids,
    smoke: bool,
) {
    verify::<K, N>(load, queries, ids);
    let arms: Vec<(&'static str, RoundFn)> = vec![
        (
            "sequential",
            Box::new(|| run_seq::<K, N, false>(queries, ids)),
        ),
        (
            "layout control",
            Box::new(|| run_seq::<K, N, true>(queries, ids)),
        ),
        (
            "batch 32, no prefetch",
            Box::new(|| run_batch::<K, N, 32, KIND_NONE>(queries, ids)),
        ),
        (
            "batch 8, slot+ctrl",
            Box::new(|| run_batch::<K, N, 8, KIND_BOTH>(queries, ids)),
        ),
        (
            "batch 16, slot+ctrl",
            Box::new(|| run_batch::<K, N, 16, KIND_BOTH>(queries, ids)),
        ),
        (
            "batch 32, slot+ctrl",
            Box::new(|| run_batch::<K, N, 32, KIND_BOTH>(queries, ids)),
        ),
        (
            "batch 64, slot+ctrl",
            Box::new(|| run_batch::<K, N, 64, KIND_BOTH>(queries, ids)),
        ),
        (
            "batch 128, slot+ctrl",
            Box::new(|| run_batch::<K, N, 128, KIND_BOTH>(queries, ids)),
        ),
        (
            "batch 32, slot only",
            Box::new(|| run_batch::<K, N, 32, KIND_SLOT>(queries, ids)),
        ),
        (
            "batch 32, ctrl only",
            Box::new(|| run_batch::<K, N, 32, KIND_CTRL>(queries, ids)),
        ),
    ];
    let (least, most) = if smoke { (2, 2) } else { ROUNDS };
    let mut times: Vec<Vec<[f64; 2]>> = vec![Vec::new(); arms.len()];
    let clock = Instant::now();
    let mut rounds = 0;
    for round in 0..most {
        if round >= least && clock.elapsed() > ENOUGH {
            break;
        }
        for arm in order(round, arms.len()) {
            times[arm].push((arms[arm].1)());
        }
        rounds = round + 1;
    }
    assert_eq!(rounds, times[0].len());
    println!(
        "# {}: verified {} hit and {} miss lookups against the sequential path",
        load.name,
        queries.hits.len(),
        queries.misses.len()
    );
    for (cell, what) in [(0, "hit"), (1, "miss")] {
        let base = median(times[0].iter().map(|t| t[cell]).collect());
        println!("{}, {N}-byte value, {what} [rounds: {rounds}]", load.name);
        println!("  {:<26}{:>9}{:>9}", "arm", "ns/op", "vs seq");
        for ((name, _), arm) in arms.iter().zip(times.iter()) {
            let ns = median(arm.iter().map(|t| t[cell]).collect());
            println!("  {name:<26}{ns:>9.3}{:>9.3}", ns / base);
        }
    }
}

fn both_values<P: Copy + Hash + Eq>(load: &Workload<P>, smoke: bool) {
    let queries = Queries::new(load, |route| route);
    let ids = Ids::new(load, &queries);
    run_group::<P, 4>(load, &queries, &ids, smoke);
    run_group::<P, 128>(load, &queries, &ids, smoke);
}

/// Runs the whole prefetch experiment. `smoke` runs tiny tables and two rounds, only to
/// check that every arm works; its times mean nothing.
pub fn run(smoke: bool) -> Result<(), String> {
    let size = |keys: usize| if smoke { keys / 50 } else { keys };
    let few = if smoke { 256 } else { 4_096 };

    println!("# prefetch lab experiment, lab only, on hashbrown 0.17.2 layout");
    println!(
        "# host: {}-{}, control groups: {}",
        std::env::consts::ARCH,
        std::env::consts::OS,
        crate::GROUP_WIDTH
    );
    println!("# smoke: {}", if smoke { "yes" } else { "no" });
    println!("# prefetch: prfm pldl1keep (aarch64) / prefetcht0 (x86-64)");

    let mut random = Random(1);
    let v4 = routes::scattered_v4(&mut random, size(1_250_000));
    let v6 = routes::scattered_v6(&mut random, size(312_500));
    let mut mixed: Vec<Prefix> = v4
        .iter()
        .copied()
        .map(Prefix::V4)
        .chain(v6.iter().copied().map(Prefix::V6))
        .collect();
    random.shuffle(&mut mixed);
    // More paths than the table holds, so mixed paths have misses like the other sets.
    let paths = routes::paths(&mut Random(3), &mixed, size(1_250_000));

    let load = Workload::new("1M mixed paths", &paths, size(1_000_000));
    both_values(&load, smoke);
    let load = Workload::new("1M IPv4 prefixes", &v4, size(1_000_000));
    both_values(&load, smoke);
    let load = Workload::new("200k IPv6 prefixes", &v6, size(200_000));
    both_values(&load, smoke);
    let load = Workload::new("4k IPv4 prefixes", &v4, few);
    both_values(&load, smoke);
    let load = Workload::new("4k mixed paths", &paths, few);
    both_values(&load, smoke);
    println!("# end");
    Ok(())
}
