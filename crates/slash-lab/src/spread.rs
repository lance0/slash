//! Do keys spread as well as random digests? The sets and limits are in design section 4.
//!
//! The simulator models where a hashbrown table puts each digest, and how many control groups
//! a lookup reads. hashbrown reads 16 slots at a time on x86-64 and 8 on aarch64, and that
//! changes the result, so every set runs with both on any machine.

use std::collections::HashSet;
use std::hash::{BuildHasherDefault, DefaultHasher};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};

use rustc_hash::FxBuildHasher;

use crate::baseline;
use crate::routes::{self, Key, Public, Random, Set};

/// Keep in step with Cargo.toml.
pub const FX: &str = "rustc-hash 2.1.4";
const STD: BuildHasherDefault<DefaultHasher> = BuildHasherDefault::new();

const STARTS: usize = 12;
const RANDOM_RUNS: usize = 8;
const GROUP_WIDTHS: [(usize, &str); 2] = [(16, "x86-64"), (8, "aarch64")];
const MAX_THREADS: usize = 16;

/// No random table comes near this. A run that reaches it stops and counts as infinite.
const MAX_GROUPS: usize = 256;

/// Averages over fewer keys than this are too noisy to judge.
const SMALL: usize = 1000;

/// How far the longest probe may go past random: 4 groups of 16, or 8 groups of 8.
const LONGEST_EXTRA_SLOTS: usize = 64;

/// Sets that break the mean or p99 limit under Fx and are accepted: group width, name, prefix
/// length, and the worst mean ratio and p99 difference allowed. Design section 4 gives the
/// reason. A set that passes has to leave the list.
const KNOWN: [(usize, &str, u8, f64, f64); 1] = [(8, "sequential IPv4 networks", 32, 1.42, 2.0)];

/// One way to hash a key.
struct Arm {
    name: &'static str,
    digest: fn(Key) -> u64,
    /// Whether breaking a limit fails the command.
    limited: bool,
}

const ARMS: [Arm; 4] = [
    Arm {
        name: "slash, Fx",
        digest: |key| baseline::slash(&FxBuildHasher, key),
        limited: true,
    },
    Arm {
        name: "slash, std",
        digest: |key| baseline::slash(&STD, key),
        limited: true,
    },
    Arm {
        name: "tuple, Fx",
        digest: |key| baseline::tuple(&FxBuildHasher, key),
        limited: false,
    },
    Arm {
        name: "ipnet, Fx",
        digest: |key| baseline::ipnet(&FxBuildHasher, key),
        limited: false,
    },
];

const PLAIN_WORDS: Arm = Arm {
    name: "plain words, Fx",
    digest: |key| baseline::plain_words(&FxBuildHasher, key),
    limited: false,
};

/// The mean and p99 ceilings of a line in `KNOWN`.
fn ceilings(set: &Set, arm: &Arm, group_width: usize) -> Option<(f64, f64)> {
    let line = (group_width, set.name, set.len?);
    KNOWN
        .iter()
        .find(|known| arm.name == ARMS[0].name && (known.0, known.1, known.2) == line)
        .map(|known| (known.3, known.4))
}

/// The mark on a slash line, and whether the command may still pass.
fn judge(ceilings: Option<(f64, f64)>, row: &Row) -> (&'static str, bool) {
    match ceilings {
        None if row.failed == 0 => ("", true),
        Some(_) if row.failed == 0 => ("STALE", false),
        Some((mean, p99)) if !row.broke_other && row.mean <= mean && row.p99 <= p99 => {
            ("KNOWN", true)
        }
        _ => ("FAIL", false),
    }
}

/// Runs every set and prints the results. False if a slash key broke a limit that
/// `KNOWN` does not excuse, if one in `KNOWN` broke none, or if plain words passed.
pub fn run(public: Option<&Public>) -> bool {
    println!("{FX} and the standard DefaultHasher, next to random digests.");
    println!("Each line is the worst of {STARTS} random starts and three loads.");
    println!("mean is a ratio, and the rest are differences. Limits: mean 1.10, p99 +1,");
    println!("longest +{LONGEST_EXTRA_SLOTS} slots, false tags +0.05, no repeats. Hits only.");
    println!("KNOWN: breaks a limit and is listed in the design. STALE: listed, but passes.");
    println!("inf: a probe passed {MAX_GROUPS} groups. -: too few keys to average.");

    let hostile_addresses: Vec<Key> = routes::hostile_addresses()
        .map(|key| Key::Addr(key.into()))
        .collect();
    let hostile_paths: Vec<Key> = routes::hostile_paths()
        .map(|key| Key::Path(key.into()))
        .collect();
    let digests = |keys: &[Key], arm: &Arm| {
        let digests: Vec<u64> = keys.iter().map(|&key| (arm.digest)(key)).collect();
        distinct(&digests)
    };
    let [fx, std, ..] = &ARMS;
    println!("\nHostile sets, no limit:");
    println!(
        "  {} addresses have {} digest under Fx and {} under std.",
        hostile_addresses.len(),
        digests(&hostile_addresses, fx),
        digests(&hostile_addresses, std)
    );
    println!(
        "  {} short IPv6 paths have {} digest under Fx and {} under std.",
        hostile_paths.len(),
        digests(&hostile_paths, fx),
        digests(&hostile_paths, std)
    );

    let mut sets = routes::structured();
    match public {
        Some(public) => {
            let (v4, v6) = (public.v4.len(), public.v6.len());
            println!("Public table: {v4} IPv4 and {v6} IPv6 networks. Each start shuffles it.");
            sets.extend(public.sets());
        }
        None => println!("The public table was NOT RUN: no file was given."),
    }
    let twenty = routes::v6_twenties();
    let mut verdicts = Vec::new();
    let mut passed = true;
    for (group_width, target) in GROUP_WIDTHS {
        println!("\nControl groups of {group_width}, as on {target}");
        println!(
            "{:<36}{:<16}{:>6}{:>7}{:>9}{:>12}{:>12}{:>9}{:>8}",
            "set", "key", "mean", "p99", "longest", "false tags", "on misses", "repeats", "failed"
        );
        let mut jobs: Vec<(&Set, &Arm)> = Vec::new();
        for set in &sets {
            jobs.extend(ARMS.iter().map(|arm| (set, arm)));
        }
        jobs.push((&twenty, &PLAIN_WORDS));
        let rows = in_parallel(&jobs, |(set, arm)| check(set, arm, group_width));

        let mut broken = 0;
        for ((set, arm), row) in jobs.iter().zip(&rows) {
            let (mark, ok) = if arm.limited {
                judge(ceilings(set, arm, group_width), row)
            } else {
                ("", true)
            };
            row.print(set, arm, mark);
            broken += usize::from(!ok);
        }
        let plain_words_failed = rows.last().is_some_and(|row| row.failed > 0);
        passed &= broken == 0 && plain_words_failed;
        verdicts.push(if broken > 0 {
            format!("FAIL on {target}: {broken} lines are marked FAIL or STALE")
        } else if !plain_words_failed {
            format!("FAIL on {target}: plain words passed, so the limits prove nothing")
        } else {
            format!("PASS on {target}: slash is within every limit, apart from any KNOWN line")
        });
    }
    println!("\n{}", verdicts.join("\n"));
    passed
}

/// The worst result of one set and arm, next to random digests.
#[derive(Default)]
struct Row {
    small: bool,
    mean: f64,
    p99: f64,
    longest: f64,
    false_tags: f64,
    false_tags_on_misses: f64,
    repeats: usize,
    /// How many starts broke a limit.
    failed: usize,
    /// Whether any start broke a limit other than the mean and p99.
    broke_other: bool,
}

impl Row {
    fn print(&self, set: &Set, arm: &Arm, mark: &str) {
        print!(
            "{:<31}{:<5}{:<16}",
            set.name,
            set.len.map_or(String::new(), |len| format!("/{len}")),
            arm.name
        );
        if self.small {
            print!(
                "{:>6}{:>7}{:>+9.1}{:>12}{:>12}",
                "-", "-", self.longest, "-", "-"
            );
        } else {
            print!(
                "{:>6.3}{:>+7.1}{:>+9.1}{:>+12.3}{:>+12.3}",
                self.mean, self.p99, self.longest, self.false_tags, self.false_tags_on_misses
            );
        }
        println!("{:>9}{:>5}/{STARTS}  {mark}", self.repeats, self.failed);
    }
}

/// Runs one set from every start and holds it to the limits in design section 4.
fn check(set: &Set, arm: &Arm, group_width: usize) -> Row {
    let mut random = Random(set.len.map_or(0, u64::from));
    let count = set.keys(&mut random).len();
    let size = 1 << count.ilog2();
    let fills = [
        (size, size * 2),
        (size * 3 / 4, size),
        (size * 7 / 8 - 1, size),
    ];
    let costs = |digests: &[u64]| {
        fills.map(|(present, buckets)| cost(digests, present, buckets, group_width))
    };
    let runs: Vec<[Cost; 3]> = (0..RANDOM_RUNS)
        .map(|_| costs(&(0..count).map(|_| random.next()).collect::<Vec<_>>()))
        .collect();
    let baselines = [0, 1, 2].map(|fill| Cost::average(runs.iter().map(|run| run[fill])));

    let longest_extra = (LONGEST_EXTRA_SLOTS / group_width) as f64;
    let mut row = Row {
        small: count < SMALL,
        ..Row::default()
    };
    for _ in 0..STARTS {
        let keys = set.keys(&mut random);
        let digests: Vec<u64> = keys.into_iter().map(arm.digest).collect();
        let repeats = count - distinct(&digests);
        let mut within = true;
        let mut broke_other = repeats > 0;
        row.repeats = row.repeats.max(repeats);
        for (fill, (cost, random)) in costs(&digests).iter().zip(&baselines).enumerate() {
            // Just under the growth load, the longest probe is too noisy to judge.
            if fill < 2 {
                row.longest = row.longest.max(cost.longest - random.longest);
                broke_other |= cost.longest > random.longest + longest_extra;
            }
            if row.small {
                continue;
            }
            row.mean = row.mean.max(cost.mean / random.mean);
            row.p99 = row.p99.max(cost.p99 - random.p99);
            row.false_tags = row.false_tags.max(cost.false_tags - random.false_tags);
            row.false_tags_on_misses = row
                .false_tags_on_misses
                .max(cost.false_tags_on_misses - random.false_tags_on_misses);
            broke_other |= cost.false_tags > random.false_tags + 0.05;
            within &= cost.mean <= random.mean * 1.10 && cost.p99 <= random.p99 + 1.0;
        }
        row.failed += usize::from(!within || broke_other);
        row.broke_other |= broke_other;
    }
    row
}

/// What lookups in one table cost. All but the last field are for keys in the table.
#[derive(Clone, Copy)]
struct Cost {
    mean: f64,
    p99: f64,
    longest: f64,
    false_tags: f64,
    false_tags_on_misses: f64,
}

impl Cost {
    const INFINITE: Self = Self {
        mean: f64::INFINITY,
        p99: f64::INFINITY,
        longest: f64::INFINITY,
        false_tags: f64::INFINITY,
        false_tags_on_misses: f64::INFINITY,
    };

    fn average(costs: impl Iterator<Item = Self> + Clone) -> Self {
        let average = |field: fn(Self) -> f64| {
            costs.clone().map(field).sum::<f64>() / costs.clone().count() as f64
        };
        Self {
            mean: average(|cost| cost.mean),
            p99: average(|cost| cost.p99),
            longest: average(|cost| cost.longest),
            false_tags: average(|cost| cost.false_tags),
            false_tags_on_misses: average(|cost| cost.false_tags_on_misses),
        }
    }
}

/// Fills a table with the first `present` digests and looks each one up. Then looks up some
/// of the others as misses.
fn cost(digests: &[u64], present: usize, buckets: usize, group_width: usize) -> Cost {
    let (present, rest) = digests.split_at(present);
    let absent = &rest[..rest.len().min(present.len() / 4)];
    let mut table = Table::new(buckets, group_width);
    let Some(slots) = present
        .iter()
        .map(|&digest| table.insert(digest))
        .collect::<Option<Vec<_>>>()
    else {
        return Cost::INFINITE;
    };

    let hits = present.iter().zip(slots);
    let hits: Vec<Lookup> = hits
        .map(|(&digest, slot)| table.find(digest, Some(slot)))
        .collect();
    let misses: usize = absent
        .iter()
        .map(|&digest| table.find(digest, None).false_tags)
        .sum();
    let mut groups: Vec<usize> = hits.iter().map(|hit| hit.groups).collect();
    groups.sort_unstable();
    let count = present.len() as f64;
    Cost {
        mean: groups.iter().sum::<usize>() as f64 / count,
        p99: groups[groups.len() * 99 / 100] as f64,
        longest: groups[groups.len() - 1] as f64,
        false_tags: hits.iter().map(|hit| hit.false_tags).sum::<usize>() as f64 / count,
        // All 65,536 IPv4 /16s fill the first table, which leaves none to miss.
        false_tags_on_misses: misses as f64 / absent.len().max(1) as f64,
    }
}

/// The control bytes of a hashbrown table.
struct Table {
    tags: Vec<u8>,
    group_width: usize,
}

#[derive(Debug, PartialEq)]
struct Lookup {
    /// Control groups read.
    groups: usize,
    /// Other keys whose tag matched, so that the table had to compare them.
    false_tags: usize,
}

impl Table {
    /// Not a tag, because those have 7 bits.
    const EMPTY: u8 = 0xff;

    fn new(buckets: usize, group_width: usize) -> Self {
        assert!(buckets.is_power_of_two());
        Self {
            tags: vec![Self::EMPTY; buckets],
            group_width,
        }
    }

    /// The top 7 bits.
    fn tag(digest: u64) -> u8 {
        (digest >> 57) as u8
    }

    /// The slots in the `nth` group that a digest probes. Each step is one group longer.
    fn group(&self, digest: u64, nth: usize) -> impl Iterator<Item = usize> {
        let mask = self.tags.len() - 1;
        let start = (digest as usize & mask) + self.group_width * nth * (nth + 1) / 2;
        (start..start + self.group_width).map(move |slot| slot & mask)
    }

    /// Takes the first empty slot, or gives up after `MAX_GROUPS`.
    fn insert(&mut self, digest: u64) -> Option<usize> {
        let slot = (0..MAX_GROUPS)
            .flat_map(|nth| self.group(digest, nth))
            .find(|&slot| self.tags[slot] == Self::EMPTY)?;
        self.tags[slot] = Self::tag(digest);
        Some(slot)
    }

    /// Looks for the key in slot `target`, or for one that is not in the table.
    fn find(&self, digest: u64, target: Option<usize>) -> Lookup {
        let mut false_tags = 0;
        for nth in 0.. {
            let mut last = false;
            for slot in self.group(digest, nth) {
                if Some(slot) == target {
                    last = true;
                    break;
                }
                false_tags += usize::from(self.tags[slot] == Self::tag(digest));
                last |= self.tags[slot] == Self::EMPTY;
            }
            if last {
                return Lookup {
                    groups: nth + 1,
                    false_tags,
                };
            }
        }
        unreachable!("no load fills the table")
    }
}

fn distinct(digests: &[u64]) -> usize {
    digests.iter().collect::<HashSet<_>>().len()
}

/// Runs every job and keeps the results in order.
fn in_parallel<J: Sync, R: Send + Sync>(jobs: &[J], work: impl Fn(&J) -> R + Sync) -> Vec<R> {
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get().min(MAX_THREADS));
    let next = AtomicUsize::new(0);
    let results: Vec<OnceLock<R>> = jobs.iter().map(|_| OnceLock::new()).collect();
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                loop {
                    let index = next.fetch_add(1, Ordering::Relaxed);
                    let Some(job) = jobs.get(index) else { break };
                    results[index].get_or_init(|| work(job));
                }
            });
        }
    });
    let results = results.into_iter().map(OnceLock::into_inner);
    results
        .map(|result| result.expect("every job ran"))
        .collect()
}

#[cfg(test)]
mod tests {
    use hashbrown::HashTable;

    use super::*;
    use crate::GROUP_WIDTH;

    /// The real table compares exactly the keys that the simulator says share a tag. It only
    /// does so if tags, probe order, slots and group width are all right.
    #[test]
    fn simulator_matches_hashbrown() {
        let mut random = Random(1);
        let addresses = routes::v4_networks(0xc000_0200, 32, 8192);
        let sequential: Vec<u64> = addresses
            .map(|prefix| (ARMS[0].digest)(Key::Prefix(prefix.into())))
            .collect();
        let few_tags = (0..8192).map(|_| random.next() & !(0x7e << 56)).collect();
        for digests in [sequential, few_tags] {
            let (present, absent) = digests.split_at(3500);
            let mut table = Table::new(4096, GROUP_WIDTH);
            let mut real = HashTable::with_capacity(present.len());
            assert_eq!(real.capacity(), 4096 / 8 * 7);
            let mut slots = Vec::new();
            for &digest in present {
                slots.push(table.insert(digest));
                real.insert_unique(digest, digest, |&digest| digest);
            }
            let compared = |digest: u64| {
                let mut compared = 0;
                let found = real.find(digest, |&other| {
                    compared += 1;
                    other == digest
                });
                compared - usize::from(found.is_some())
            };
            for (&digest, slot) in present.iter().zip(slots) {
                assert!(slot.is_some());
                assert_eq!(table.find(digest, slot).false_tags, compared(digest));
            }
            for &digest in absent {
                assert_eq!(table.find(digest, None).false_tags, compared(digest));
            }
        }
    }

    #[test]
    fn known_patterns_are_excused_only_up_to_their_ceilings() {
        let row = |failed, mean, p99, broke_other| Row {
            failed,
            mean,
            p99,
            broke_other,
            ..Row::default()
        };
        let known = Some((1.4, 2.0));
        assert_eq!(judge(None, &row(0, 1.0, 0.0, false)), ("", true));
        assert_eq!(judge(None, &row(12, 1.4, 2.0, false)), ("FAIL", false));
        assert_eq!(judge(known, &row(12, 1.4, 2.0, false)), ("KNOWN", true));
        assert_eq!(judge(known, &row(0, 1.0, 0.0, false)), ("STALE", false));
        // Past the mean ceiling, past the p99 ceiling, and a break of another limit.
        assert_eq!(judge(known, &row(12, 1.5, 2.0, false)), ("FAIL", false));
        assert_eq!(judge(known, &row(12, 1.4, 3.0, false)), ("FAIL", false));
        assert_eq!(judge(known, &row(12, 1.4, 2.0, true)), ("FAIL", false));
    }

    /// Each entry excuses one line. A misspelled one would excuse none.
    #[test]
    fn every_known_pattern_names_one_line() {
        let sets = routes::structured();
        let mut excused = Vec::new();
        for (group_width, _) in GROUP_WIDTHS {
            for set in &sets {
                for arm in &ARMS {
                    if ceilings(set, arm, group_width).is_some() {
                        excused.push(arm.name);
                    }
                }
            }
        }
        assert_eq!(excused, ["slash, Fx"; KNOWN.len()]);
    }

    #[test]
    fn names_the_pinned_fx() {
        let (name, version) = FX.split_once(' ').unwrap();
        let pin = format!("{name} = \"={version}\"");
        assert!(include_str!("../Cargo.toml").contains(&pin));
    }
}
