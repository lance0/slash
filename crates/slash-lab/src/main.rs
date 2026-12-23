//! Measurements for `slash-hash`, as design sections 4 and 6 define them.
//!
//! `spread` checks how keys spread in a table. `memory` counts the bytes that a table takes.

mod baseline;
mod routes;
mod spread;

use std::collections::hash_map::RandomState;
use std::hash::Hash;
use std::process::ExitCode;

use slash_hash::{Path, Prefix, V4Path, V4Prefix, V6Path, V6Prefix};

#[cfg(not(target_pointer_width = "64"))]
compile_error!("Fx differs on 32-bit targets, and slash claims nothing for them");

/// How many control bytes hashbrown reads at once: 16 with SSE2, and 8 on other 64-bit
/// targets. A table also has this many extra ones at the end.
const GROUP_WIDTH: usize = if cfg!(target_feature = "sse2") { 16 } else { 8 };

fn main() -> ExitCode {
    let command = std::env::args().nth(1);
    let passed = match command.as_deref() {
        Some("spread") => spread::run(),
        Some("memory") => memory(),
        _ => {
            eprintln!("usage: slash-lab spread|memory");
            return ExitCode::from(2);
        }
    };
    if passed {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

/// Fills a set with each key type and compares the bytes with design section 6.
fn memory() -> bool {
    let v4: Vec<V4Prefix> = routes::v4_networks(0x0a00_0000, 24, 1_000_000).collect();
    let v6: Vec<V6Prefix> = routes::v6_networks(0x2001_0db8 << 96, 48, 200_000).collect();
    let v4_path = |prefix| V4Path::new(prefix, 7);
    let v6_path = |prefix| V6Path::new(prefix, 7);

    println!("Bytes allocated by a hashbrown set, with control groups of {GROUP_WIDTH}\n");
    println!(
        "{:<26}{:>10}{:>12}{:>12}{:>10}",
        "key", "key bytes", "measured", "expected", "MiB"
    );
    // The sizes and bucket counts are written out, so that a change to either shows up.
    let (million, few) = (1 << 21, 1 << 18);
    let rows = [
        row("IPv4 tuple", 5, million, &v4, baseline::v4_tuple),
        row("IPv4 ipnet", 5, million, &v4, baseline::v4_net),
        row("IPv4 slash", 5, million, &v4, |prefix| prefix),
        row("IPv4 tuple + u32", 12, million, &v4, |prefix| {
            (baseline::v4_tuple(prefix), 7_u32)
        }),
        row("IPv4 ipnet + u32", 12, million, &v4, |prefix| {
            (baseline::v4_net(prefix), 7_u32)
        }),
        row("IPv4 slash path", 9, million, &v4, v4_path),
        row("IPv6 tuple", 17, few, &v6, baseline::v6_tuple),
        row("IPv6 ipnet", 17, few, &v6, baseline::v6_net),
        row("IPv6 slash", 17, few, &v6, |prefix| prefix),
        row("IPv6 tuple + u32", 24, few, &v6, |prefix| {
            (baseline::v6_tuple(prefix), 7_u32)
        }),
        row("IPv6 ipnet + u32", 24, few, &v6, |prefix| {
            (baseline::v6_net(prefix), 7_u32)
        }),
        row("IPv6 slash path", 21, few, &v6, v6_path),
        row("mixed ipnet", 18, million, &v4, |prefix| {
            ipnet::IpNet::V4(baseline::v4_net(prefix))
        }),
        row("mixed slash", 18, million, &v4, Prefix::V4),
        row("mixed ipnet + u32", 24, million, &v4, |prefix| {
            (ipnet::IpNet::V4(baseline::v4_net(prefix)), 7_u32)
        }),
        row("mixed slash path", 22, million, &v4, |prefix| {
            Path::V4(v4_path(prefix))
        }),
    ];
    let passed = rows.iter().all(|&exact| exact);
    let verdict = if passed { "PASS" } else { "FAIL" };
    println!("\n{verdict}: every table should take exactly the expected bytes");
    passed
}

/// Prints one table's size. True if it is exact.
fn row<P: Copy, K: Hash + Eq>(
    name: &str,
    key_size: usize,
    buckets: usize,
    prefixes: &[P],
    key: impl Fn(P) -> K,
) -> bool {
    let before = counting::allocated();
    let set: hashbrown::HashSet<K, RandomState> =
        prefixes.iter().map(|&prefix| key(prefix)).collect();
    let measured = counting::allocated() - before;
    assert_eq!(set.len(), prefixes.len());

    let expected = buckets * (key_size + 1) + GROUP_WIDTH;
    let mark = if measured == expected { "" } else { "  WRONG" };
    let mib = measured as f64 / f64::from(1 << 20);
    println!("{name:<26}{key_size:>10}{measured:>12}{expected:>12}{mib:>10.2}{mark}");
    measured == expected
}

/// Counts the bytes that the program holds.
#[allow(unsafe_code)]
mod counting {
    use std::alloc::{GlobalAlloc, Layout, System};
    use std::sync::atomic::{AtomicUsize, Ordering};

    static ALLOCATED: AtomicUsize = AtomicUsize::new(0);

    #[global_allocator]
    static COUNTING: Counting = Counting;

    struct Counting;

    // SAFETY: both methods pass their arguments to the system allocator unchanged.
    // The default `realloc` calls them, so it is counted too.
    unsafe impl GlobalAlloc for Counting {
        unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
            ALLOCATED.fetch_add(layout.size(), Ordering::Relaxed);
            // SAFETY: the caller keeps the contract of `alloc`.
            unsafe { System.alloc(layout) }
        }

        unsafe fn dealloc(&self, block: *mut u8, layout: Layout) {
            ALLOCATED.fetch_sub(layout.size(), Ordering::Relaxed);
            // SAFETY: the caller keeps the contract of `dealloc`.
            unsafe { System.dealloc(block, layout) }
        }
    }

    pub fn allocated() -> usize {
        ALLOCATED.load(Ordering::Relaxed)
    }
}
