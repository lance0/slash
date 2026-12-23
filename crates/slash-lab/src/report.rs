//! Judges three builds of `speed` by the rules in design section 6, and prints every cell.

use std::fmt;
use std::fs;
use std::path::Path;

use crate::speed::{AGAIN, CONTROL, HEADROOM, IDEAL, IPNET, SLASH};

/// The function alignments of the three builds: 16, 32 and 64 bytes.
const BUILDS: [&str; 3] = ["4", "5", "6"];

/// The least that a noise bar can be, and what it adds to what was measured.
const LEAST_BAR: f64 = 0.02;
const POINT: f64 = 0.01;

/// The sibling core counts as busy above this share of the time.
const BUSY: f64 = 0.02;
/// The driver looks once a second. A longer gap than this hides too much.
const LONGEST_GAP: u64 = 5000;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Verdict {
    Pass,
    Fail,
    Inconclusive,
    Invalid,
}

impl fmt::Display for Verdict {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Pass => "PASS",
            Self::Fail => "FAIL",
            Self::Inconclusive => "INCONCLUSIVE",
            Self::Invalid => "INVALID",
        })
    }
}

/// One cell in one build. Each number is an arm's median over the median of `ipnet`.
#[derive(Clone, Copy)]
struct Measured {
    slash: f64,
    again: f64,
    control: f64,
    valid: bool,
}

/// How far a cell can move for no reason: the most that the valid builds show.
fn noise_bar(builds: &[Measured]) -> f64 {
    let valid = builds.iter().filter(|build| build.valid);
    valid.fold(LEAST_BAR, |bar, build| {
        let same_code = (build.again - 1.0).abs() + POINT;
        let layout = (build.control - 1.0).abs() + POINT;
        bar.max(same_code).max(layout)
    })
}

/// Holds slash's time to `limit` times that of `ipnet`.
fn judge(limit: f64, builds: &[Measured]) -> Verdict {
    let valid = || builds.iter().filter(|build| build.valid);
    let past = limit * (1.0 + noise_bar(builds));
    if valid().count() < BUILDS.len() {
        Verdict::Invalid
    } else if valid().all(|build| build.slash <= limit) {
        Verdict::Pass
    } else if valid().all(|build| build.slash > past) {
        Verdict::Fail
    } else {
        Verdict::Inconclusive
    }
}

/// G4 passes only if every one of its cells does.
fn overall(cells: &[Verdict], complete: bool) -> Verdict {
    if cells.contains(&Verdict::Fail) {
        Verdict::Fail
    } else if !complete || cells.is_empty() || cells.contains(&Verdict::Invalid) {
        Verdict::Invalid
    } else if cells.contains(&Verdict::Inconclusive) {
        Verdict::Inconclusive
    } else {
        Verdict::Pass
    }
}

/// Whether slash won or lost, for a cell that has no limit.
fn effect(builds: &[Measured]) -> &'static str {
    let bar = noise_bar(builds);
    if builds.iter().filter(|build| build.valid).count() < BUILDS.len() {
        "INVALID"
    } else if builds.iter().all(|build| build.slash > 1.0 + bar) {
        "slash is slower"
    } else if builds.iter().all(|build| build.slash < 1.0 - bar) {
        "slash is faster"
    } else {
        "no clear difference"
    }
}

/// What the driver saw at one moment.
struct Sample {
    time: u64,
    load: f64,
    compilers: u32,
    /// How long the sibling core has worked since boot, in hundredths of a second. `None` if
    /// the core has no sibling.
    busy: Option<u64>,
}

fn samples(text: &str) -> Option<Vec<Sample>> {
    let sample = |line: &str| {
        let mut fields = line.split('\t');
        Some(Sample {
            time: fields.next()?.parse().ok()?,
            load: fields.next()?.parse().ok()?,
            compilers: fields.next()?.parse().ok()?,
            busy: match fields.next()? {
                "-" => None,
                ticks => Some(ticks.parse().ok()?),
            },
        })
    };
    text.lines().map(sample).collect()
}

/// Why a build does not count for a cell that ran from `start` to `end`, if it doesn't.
fn problem(samples: &[Sample], start: u64, end: u64) -> Option<String> {
    let first = samples.iter().rposition(|sample| sample.time <= start);
    let last = samples.iter().position(|sample| sample.time >= end);
    let (Some(first), Some(last)) = (first, last) else {
        return Some("the log does not cover it".into());
    };
    let seen = &samples[first..=last];
    if seen
        .windows(2)
        .any(|pair| pair[1].time - pair[0].time > LONGEST_GAP)
    {
        return Some("the log has a gap".into());
    }
    if seen.iter().any(|sample| sample.compilers > 0) {
        return Some("a compiler ran".into());
    }
    let (first, last) = (&samples[first], &samples[last]);
    let ticks = last.busy?.saturating_sub(first.busy?);
    let share = (ticks * 10) as f64 / (last.time - first.time).max(1) as f64;
    (share > BUSY).then(|| format!("the sibling core was {:.0}% busy", share * 100.0))
}

/// One cell from one build.
struct Cell {
    name: String,
    role: String,
    limit: Option<f64>,
    start: u64,
    end: u64,
    rounds: usize,
    /// Each arm's median, in nanoseconds.
    arms: Vec<(String, f64)>,
}

impl Cell {
    fn median(&self, arm: &str) -> Option<f64> {
        let found = self.arms.iter().find(|(name, _)| name == arm);
        found.map(|&(_, median)| median)
    }
}

struct Build {
    /// The lines that start with `#`. They have to be the same in every build.
    header: Vec<String>,
    cells: Vec<Cell>,
}

impl Build {
    fn parse(text: &str) -> Option<Self> {
        let (header, lines): (Vec<&str>, Vec<&str>) =
            text.lines().partition(|line| line.starts_with('#'));
        let mut cells: Vec<Cell> = Vec::new();
        for line in lines {
            let fields: Vec<&str> = line.split('\t').collect();
            let [name, role, limit, start, end, arm, ref rounds @ ..] = fields[..] else {
                return None;
            };
            if cells.last().is_none_or(|cell| cell.name != name) {
                cells.push(Cell {
                    name: name.into(),
                    role: role.into(),
                    limit: match limit {
                        "-" => None,
                        limit => Some(limit.parse().ok()?),
                    },
                    start: start.parse().ok()?,
                    end: end.parse().ok()?,
                    rounds: rounds.len(),
                    arms: Vec::new(),
                });
            }
            let rounds: Result<Vec<f64>, _> = rounds.iter().map(|time| time.parse()).collect();
            let median = median(rounds.ok()?)?;
            cells.last_mut()?.arms.push((arm.into(), median));
        }
        // The last line is there only if the run got to its end.
        (header.last() == Some(&"# end")).then(|| Self {
            header: header.into_iter().map(String::from).collect(),
            cells,
        })
    }
}

fn median(mut times: Vec<f64>) -> Option<f64> {
    times.sort_by(f64::total_cmp);
    let middle = times.len() / 2;
    match times.len() % 2 {
        1 => Some(times[middle]),
        _ => Some(f64::midpoint(
            *times.get(middle.checked_sub(1)?)?,
            times[middle],
        )),
    }
}

/// Reads what the driver left in `directory` and prints the report. False unless G4 passes.
/// A smoke run can't pass or fail.
pub fn run(directory: &str) -> Result<bool, String> {
    let read = |name: &str| {
        let path = Path::new(directory).join(name);
        fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()))
    };
    let mut builds = Vec::new();
    for build in BUILDS {
        let name = format!("build-{build}.tsv");
        let parsed = Build::parse(&read(&name)?);
        builds.push(parsed.ok_or_else(|| format!("{name} is not a complete run"))?);
    }
    let [first, rest @ ..] = &builds[..] else {
        unreachable!("there are three builds")
    };
    let names = |build: &Build| -> Vec<String> {
        build.cells.iter().map(|cell| cell.name.clone()).collect()
    };
    let alike = |other: &Build| other.header == first.header && names(other) == names(first);
    if !rest.iter().all(alike) {
        return Err("the builds did not run the same cells on the same tables".into());
    }
    let samples = samples(&read("watch.tsv")?).ok_or("watch.tsv has a bad line")?;
    let smoke = first.header.iter().any(|line| line == "# smoke: yes");
    let public = !first.header.iter().any(|line| line.contains("NOT RUN"));

    println!("Speed of slash against ipnet, by the rules in design section 6\n");
    for line in &first.header {
        println!("{line}");
    }
    print!("\n{}\n{}", read("binaries.txt")?, read("inputs.txt")?);
    let highest = samples.iter().map(|sample| sample.load).fold(0.0, f64::max);
    let compilers = samples.iter().filter(|sample| sample.compilers > 0).count();
    println!(
        "Load was at most {highest}. A compiler was running in {compilers} of {} samples.",
        samples.len()
    );
    println!("\nMedian nanoseconds per operation, then the ratio to ipnet, for function");
    println!("alignments of 16, 32 and 64 bytes. Below 1 is faster than ipnet. The headroom");
    println!("and ideal-spread arms are estimates, and not limits.");

    let mut verdicts = Vec::new();
    for index in 0..first.cells.len() {
        let cells: Vec<&Cell> = builds.iter().map(|build| &build.cells[index]).collect();
        verdicts.extend(print_cell(&cells, &samples)?);
    }

    let verdict = overall(&verdicts, public && !smoke);
    println!("\nG4 cells:");
    for kind in [
        Verdict::Pass,
        Verdict::Fail,
        Verdict::Inconclusive,
        Verdict::Invalid,
    ] {
        let count = verdicts.iter().filter(|&&verdict| verdict == kind).count();
        println!("{count:>4} {kind}");
    }
    if !public {
        println!("The public cells were NOT RUN, so G4 can't pass.");
    }
    if smoke {
        println!("\nG4: none. This was a smoke run, and its times mean nothing.");
        return Ok(true);
    }
    println!("\nG4: {verdict}");
    Ok(verdict == Verdict::Pass)
}

/// Prints one cell from every build. Gives a verdict if the cell belongs to G4.
fn print_cell(cells: &[&Cell], samples: &[Sample]) -> Result<Option<Verdict>, String> {
    let first = cells[0];
    let rounds: Vec<String> = cells.iter().map(|cell| cell.rounds.to_string()).collect();
    let rounds = rounds.join(", ");
    println!("\n{} [{}, rounds: {rounds}]", first.name, first.role);
    let missing = |arm: &str| format!("{}: no {arm} arm", first.name);
    // One arm's median in each build, over that of another arm.
    let ratios = |arm: &str, base: &str| -> Result<Vec<f64>, String> {
        let ratio = |cell: &&Cell| Some(cell.median(arm)? / cell.median(base)?);
        cells
            .iter()
            .map(|cell| ratio(cell).ok_or_else(|| missing(arm)))
            .collect()
    };
    for (arm, _) in &first.arms {
        print!("  {arm:<16}");
        for cell in cells {
            print!("{:>9.2}", cell.median(arm).ok_or_else(|| missing(arm))?);
        }
        print!("   ");
        for ratio in ratios(arm, IPNET)? {
            print!("{ratio:>8.3}");
        }
        println!();
    }

    let problems: Vec<Option<String>> = cells
        .iter()
        .map(|cell| problem(samples, cell.start, cell.end))
        .collect();
    let (slash, again) = (ratios(SLASH, IPNET)?, ratios(AGAIN, IPNET)?);
    let control = ratios(CONTROL, IPNET)?;
    let measured: Vec<Measured> = (0..cells.len())
        .map(|build| Measured {
            slash: slash[build],
            again: again[build],
            control: control[build],
            valid: problems[build].is_none(),
        })
        .collect();
    for (build, problem) in BUILDS.iter().zip(&problems) {
        if let Some(problem) = problem {
            println!("  build {build} is INVALID here: {problem}");
        }
    }
    let shifts = control.iter().map(|ratio| (ratio - 1.0) * 100.0);
    let shifts: Vec<String> = shifts.map(|shift| format!("{shift:+.1}%")).collect();
    let bar = if measured.iter().any(|build| build.valid) {
        format!("{:.1}%", noise_bar(&measured) * 100.0)
    } else {
        "unknown".into()
    };
    let shifts = shifts.join(" ");
    println!("  noise bar {bar}, layout control's shift {shifts}");
    if first.median(HEADROOM).is_some() {
        for (arm, what) in [
            (HEADROOM, "no hash to compute"),
            (IDEAL, "ideal spread too"),
        ] {
            let speeds: Vec<String> = ratios(SLASH, arm)?
                .iter()
                .map(|speed| format!("{speed:.2}x"))
                .collect();
            println!(
                "  estimate, {what}: {} the speed of slash",
                speeds.join(" ")
            );
        }
    }
    let Some(limit) = first.limit else {
        println!("  {}", effect(&measured));
        return Ok(None);
    };
    let verdict = judge(limit, &measured);
    println!("  G4, at most {limit} of ipnet's time: {verdict}");
    Ok(Some(verdict))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A noise bar of 3%: the layout control moved by 2%.
    fn builds(slash: [f64; 3]) -> [Measured; 3] {
        slash.map(|slash| Measured {
            slash,
            again: 0.995,
            control: 1.02,
            valid: true,
        })
    }

    #[test]
    fn passes_only_within_the_limit_in_every_build() {
        assert_eq!(judge(1.15, &builds([0.9, 1.0, 1.15])), Verdict::Pass);
        assert_ne!(judge(1.15, &builds([0.9, 1.0, 1.151])), Verdict::Pass);
        // Ten times faster, and not quite.
        assert_eq!(judge(0.1, &builds([0.1, 0.03, 0.05])), Verdict::Pass);
        assert_ne!(judge(0.1, &builds([0.101, 0.03, 0.05])), Verdict::Pass);
    }

    #[test]
    fn fails_only_past_the_noise_bar_in_every_build() {
        assert_eq!(judge(1.15, &builds([1.19, 1.3, 1.2])), Verdict::Fail);
        assert_eq!(judge(0.1, &builds([0.104, 0.2, 0.2])), Verdict::Fail);
    }

    #[test]
    fn is_inconclusive_when_builds_disagree_or_noise_could_explain_it() {
        // Past the limit in every build, but in one by less than 3%.
        assert_eq!(
            judge(1.15, &builds([1.18, 1.3, 1.3])),
            Verdict::Inconclusive
        );
        assert_eq!(judge(1.15, &builds([1.1, 1.3, 1.3])), Verdict::Inconclusive);
    }

    #[test]
    fn is_invalid_with_fewer_than_three_valid_builds() {
        for slash in [[1.0; 3], [1.5; 3], [1.0, 1.16, 1.5]] {
            let mut builds = builds(slash);
            builds[1].valid = false;
            assert_eq!(judge(1.15, &builds), Verdict::Invalid);
            assert_eq!(effect(&builds), "INVALID");
        }
    }

    #[test]
    fn noise_bar_is_the_largest_part_of_the_worst_valid_build() {
        let mut quiet = builds([1.0; 3]);
        assert!((noise_bar(&quiet) - 0.03).abs() < 1e-9);
        quiet[2].again = 0.95;
        assert!((noise_bar(&quiet) - 0.06).abs() < 1e-9);
        quiet[2].valid = false;
        assert!((noise_bar(&quiet) - 0.03).abs() < 1e-9);
        let still = builds([1.0; 3]).map(|build| Measured {
            again: 1.0,
            control: 1.0,
            ..build
        });
        assert!((noise_bar(&still) - 0.02).abs() < 1e-9);
    }

    #[test]
    fn g4_needs_every_cell() {
        use Verdict::*;
        assert_eq!(overall(&[Pass, Pass], true), Pass);
        assert_eq!(overall(&[Pass, Inconclusive], true), Inconclusive);
        assert_eq!(overall(&[Inconclusive, Invalid], true), Invalid);
        assert_eq!(overall(&[Invalid, Fail], true), Fail);
        // No public table, or nothing at all.
        assert_eq!(overall(&[Pass, Pass], false), Invalid);
        assert_eq!(overall(&[], true), Invalid);
    }

    #[test]
    fn a_compiler_or_a_busy_sibling_spoils_only_the_cells_it_overlaps() {
        let log = "1000\t1.5\t0\t50\n2000\t1.5\t0\t50\n3000\t1.5\t1\t51\n\
                   4000\t1.5\t0\t51\n5000\t1.5\t0\t61\n11000\t1.5\t0\t61\n";
        let samples = samples(log).unwrap();
        let problem = |start, end| problem(&samples, start, end).unwrap_or_default();
        assert_eq!(problem(1100, 1900), "");
        // The compiler shows at 3000, so the seconds on both sides are in doubt.
        assert_eq!(problem(1100, 2100), "a compiler ran");
        assert_eq!(problem(3100, 3900), "a compiler ran");
        assert_eq!(problem(4000, 4500), "the sibling core was 10% busy");
        assert_eq!(problem(5000, 6000), "the log has a gap");
        assert_eq!(problem(500, 1500), "the log does not cover it");
        assert_eq!(problem(10000, 12000), "the log does not cover it");
    }

    #[test]
    fn reads_medians_and_refuses_a_run_that_stopped_early() {
        let text = "# smoke: no\ncell\tdeciding\t1.15\t10\t20\tslash\t3\t1\t2\n";
        assert!(Build::parse(text).is_none());
        let build = Build::parse(&format!("{text}# end\n")).unwrap();
        assert_eq!(build.cells[0].median("slash"), Some(2.0));
        assert_eq!(build.cells[0].limit, Some(1.15));
    }
}
