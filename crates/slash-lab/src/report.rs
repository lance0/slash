//! Judges three builds of `speed` by the rules in design section 6, and prints every cell.

use std::fmt;
use std::fs;
use std::path::Path;

use crate::speed::{self, AGAIN, CONTROL, HEADROOM, IDEAL, IPNET, ROUNDS, SLASH};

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
    sibling: Sibling,
}

/// The other half of the measured core.
#[derive(Clone, Copy, PartialEq)]
enum Sibling {
    /// The driver found that there is none.
    None,
    /// How long it has worked since boot, in hundredths of a second.
    Busy(u64),
    /// There is one, and its time could not be read.
    Unknown,
}

fn samples(text: &str) -> Option<Vec<Sample>> {
    let sample = |line: &str| {
        let mut fields = line.split('\t');
        Some(Sample {
            time: fields.next()?.parse().ok()?,
            load: fields.next()?.parse().ok()?,
            compilers: fields.next()?.parse().ok()?,
            sibling: match fields.next()? {
                "none" => Sibling::None,
                "unknown" => Sibling::Unknown,
                ticks => Sibling::Busy(ticks.parse().ok()?),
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
    if seen.iter().all(|sample| sample.sibling == Sibling::None) {
        return None;
    }
    let mut ticks = Vec::new();
    for sample in seen {
        let Sibling::Busy(busy) = sample.sibling else {
            return Some("the sibling core's time is unknown".into());
        };
        ticks.push(busy);
    }
    let (first, last) = (&samples[first], &samples[last]);
    let ticks = ticks[ticks.len() - 1].saturating_sub(ticks[0]);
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
    /// Which of `BUILDS` it is, and the SHA-256 of the binary. The driver writes both.
    align: String,
    binary: String,
    /// The other lines that start with `#`. They have to be the same in every build.
    header: Vec<String>,
    cells: Vec<Cell>,
}

impl Build {
    fn parse(text: &str) -> Result<Self, String> {
        let (header, lines): (Vec<&str>, Vec<&str>) =
            text.lines().partition(|line| line.starts_with('#'));
        // The last line is there only if the run got to its end.
        if text.lines().last() != Some("# end") {
            return Err("the run stopped early".into());
        }
        let field = |name: &str| {
            let found = header.iter().find_map(|line| line.strip_prefix(name));
            found
                .map(String::from)
                .ok_or(format!("no line with {name:?}"))
        };
        let (align, binary) = (field(ALIGN)?, field(BINARY)?);
        let mut build = Self {
            align,
            binary,
            header: header
                .iter()
                .filter(|line| !line.starts_with(ALIGN) && !line.starts_with(BINARY))
                .map(|line| line.to_string())
                .collect(),
            cells: Vec::new(),
        };
        for line in lines {
            let (cell, arm, median) = parse_line(line).ok_or(format!("a bad line: {line}"))?;
            let name = &cell.name;
            match build.cells.iter_mut().find(|other| other.name == *name) {
                None => build.cells.push(Cell {
                    arms: vec![(arm, median)],
                    ..cell
                }),
                Some(other) => {
                    let of = |cell: &Cell| {
                        let Cell {
                            limit, start, end, ..
                        } = *cell;
                        (cell.role.clone(), limit, start, end, cell.rounds)
                    };
                    if of(other) != of(&cell) {
                        return Err(format!("{name}: {arm} did not run like the other arms"));
                    }
                    if other.median(&arm).is_some() {
                        return Err(format!("{name}: {arm} is there twice"));
                    }
                    other.arms.push((arm, median));
                }
            }
        }
        build.check()?;
        Ok(build)
    }

    fn is_smoke(&self) -> bool {
        self.header.iter().any(|line| line == "# smoke: yes")
    }

    fn has_public(&self) -> bool {
        !self.header.iter().any(|line| line.contains("NOT RUN"))
    }

    /// Whether these are the cells, limits and rounds that design section 6 asks for.
    fn check(&self) -> Result<(), String> {
        for Cell {
            name,
            role,
            limit,
            rounds,
            ..
        } in &self.cells
        {
            let expected = speed::limit(name, role);
            if *limit != expected {
                return Err(format!(
                    "{name}: the limit is {limit:?} and not {expected:?}"
                ));
            }
            if *rounds < ROUNDS.0 && !self.is_smoke() {
                return Err(format!("{name}: only {rounds} rounds"));
            }
        }
        // A cell under a name that G4 doesn't know has no limit, so it can't stand in for one.
        for gated in speed::g4_cells(self.has_public()) {
            let found = |cell: &Cell| cell.name == gated.name && cell.role == gated.role;
            if !self.cells.iter().any(found) {
                return Err(format!("no G4 cell {:?}", gated.name));
            }
        }
        Ok(())
    }
}

/// How the lines start that the driver puts into each file.
const ALIGN: &str = "# function alignment: ";
const BINARY: &str = "# binary: ";

/// One arm of a cell, and its median. The cell has no arms yet.
fn parse_line(line: &str) -> Option<(Cell, String, f64)> {
    let fields: Vec<&str> = line.split('\t').collect();
    let [name, role, limit, start, end, arm, ref rounds @ ..] = fields[..] else {
        return None;
    };
    let times: Result<Vec<f64>, _> = rounds.iter().map(|time| time.parse()).collect();
    let times = times.ok()?;
    if !times.iter().all(|time| time.is_finite() && *time > 0.0) {
        return None;
    }
    let cell = Cell {
        name: name.into(),
        role: role.into(),
        limit: match limit {
            "-" => None,
            limit => Some(limit.parse().ok()?),
        },
        start: start.parse().ok()?,
        end: end.parse().ok()?,
        rounds: times.len(),
        arms: Vec::new(),
    };
    Some((cell, arm.into(), median(times)?))
}

/// Reads the output of the three builds, in the order of `BUILDS`. `binaries` is the list that
/// was made when they were built.
fn parse_all(texts: &[String], binaries: &str) -> Result<Vec<Build>, String> {
    let mut builds: Vec<Build> = Vec::new();
    for (align, text) in BUILDS.iter().zip(texts) {
        let build = Build::parse(text).map_err(|error| format!("build {align}: {error}"))?;
        let listed = format!("{}  align-{align}/", build.binary);
        if build.align != *align || !binaries.lines().any(|line| line.starts_with(&listed)) {
            return Err(format!("build {align}: another binary made this file"));
        }
        if builds.iter().any(|other| other.binary == build.binary) {
            return Err(format!("build {align}: the same binary as another build"));
        }
        if let Some(first) = builds.first() {
            let cells = |build: &Build| -> Vec<(String, Vec<String>)> {
                let arms = |cell: &Cell| cell.arms.iter().map(|(arm, _)| arm.clone()).collect();
                let cells = build.cells.iter();
                cells.map(|cell| (cell.name.clone(), arms(cell))).collect()
            };
            if build.header != first.header || cells(&build) != cells(first) {
                return Err(format!(
                    "build {align}: not the cells and tables of the first"
                ));
            }
        }
        builds.push(build);
    }
    Ok(builds)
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
    let texts: Result<Vec<String>, String> = BUILDS
        .iter()
        .map(|build| read(&format!("build-{build}.tsv")))
        .collect();
    let binaries = read("binaries.txt")?;
    let builds = parse_all(&texts?, &binaries)?;
    let first = &builds[0];
    let samples = samples(&read("watch.tsv")?).ok_or("watch.tsv has a bad line")?;
    let (smoke, public) = (first.is_smoke(), first.has_public());

    println!("Speed of slash against ipnet, by the rules in design section 6\n");
    for line in &first.header {
        println!("{line}");
    }
    print!("\n{binaries}\n{}", read("inputs.txt")?);
    let highest = samples.iter().map(|sample| sample.load).fold(0.0, f64::max);
    let compilers = samples.iter().filter(|sample| sample.compilers > 0).count();
    println!(
        "Load was at most {highest}. A compiler was running in {compilers} of {} samples.",
        samples.len()
    );
    if samples.iter().all(|sample| sample.sibling == Sibling::None) {
        println!("The measured core has no sibling.");
    }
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
    use crate::speed::{DECIDING, EXCEPTION, LIMIT};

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
        assert_eq!(judge(LIMIT, &builds([0.9, 1.0, 1.15])), Verdict::Pass);
        assert_ne!(judge(LIMIT, &builds([0.9, 1.0, 1.151])), Verdict::Pass);
        // Ten times faster, and not quite.
        assert_eq!(judge(0.1, &builds([0.1, 0.03, 0.05])), Verdict::Pass);
        assert_ne!(judge(0.1, &builds([0.101, 0.03, 0.05])), Verdict::Pass);
    }

    #[test]
    fn fails_only_past_the_noise_bar_in_every_build() {
        assert_eq!(judge(LIMIT, &builds([1.19, 1.3, 1.2])), Verdict::Fail);
        assert_eq!(judge(0.1, &builds([0.104, 0.2, 0.2])), Verdict::Fail);
    }

    #[test]
    fn is_inconclusive_when_builds_disagree_or_noise_could_explain_it() {
        // Past the limit in every build, but in one by less than 3%.
        assert_eq!(
            judge(LIMIT, &builds([1.18, 1.3, 1.3])),
            Verdict::Inconclusive
        );
        assert_eq!(
            judge(LIMIT, &builds([1.1, 1.3, 1.3])),
            Verdict::Inconclusive
        );
    }

    #[test]
    fn is_invalid_with_fewer_than_three_valid_builds() {
        for slash in [[1.0; 3], [1.5; 3], [1.0, 1.16, 1.5]] {
            let mut builds = builds(slash);
            builds[1].valid = false;
            assert_eq!(judge(LIMIT, &builds), Verdict::Invalid);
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
    fn an_unknown_sibling_spoils_a_cell_and_a_missing_one_does_not() {
        let problem = |sibling: [&str; 3]| {
            let [a, b, c] = sibling;
            let log = format!("1000\t1\t0\t{a}\n2000\t1\t0\t{b}\n3000\t1\t0\t{c}\n");
            problem(&samples(&log).unwrap(), 1500, 2500)
        };
        let unknown = Some("the sibling core's time is unknown".to_string());
        assert_eq!(problem(["none"; 3]), None);
        assert_eq!(problem(["50"; 3]), None);
        assert_eq!(problem(["unknown"; 3]), unknown);
        assert_eq!(problem(["50", "unknown", "50"]), unknown);
        assert_eq!(problem(["50", "50", "none"]), unknown);
        assert!(samples("1000\t1\t0\t-\n").is_none());
    }

    const BINARIES: &str = "a  align-4/x\nb  align-5/x\nc  align-6/x\n";

    /// Three complete files with the 33 cells of G4 and one more.
    fn files() -> Vec<String> {
        let mut cells = String::new();
        let gated = speed::g4_cells(true).into_iter();
        let gated = gated.map(|cell| (cell.name, cell.role, cell.limit.to_string()));
        for (name, role, limit) in gated.chain([("other".into(), "required", "-".into())]) {
            for arm in [IPNET, CONTROL, SLASH, AGAIN] {
                cells += &format!("{name}\t{role}\t{limit}\t10\t20\t{arm}\t3\t1\t2\t5\t4\n");
            }
        }
        let file = |(align, binary)| {
            format!("{ALIGN}{align}\n{BINARY}{binary}\n# smoke: no\n{cells}# end\n")
        };
        BUILDS.into_iter().zip(["a", "b", "c"]).map(file).collect()
    }

    /// The error after the same change to every file.
    fn error(change: impl Fn(&str) -> String) -> String {
        let files: Vec<String> = files().iter().map(|file| change(file)).collect();
        parse_all(&files, BINARIES).err().unwrap_or_default()
    }

    #[test]
    fn reads_medians_from_complete_runs() {
        let builds = parse_all(&files(), BINARIES).unwrap();
        assert_eq!(builds[2].cells.len(), 34);
        assert_eq!(builds[2].cells[0].median(SLASH), Some(3.0));
        let limits = |limit| {
            let cells = builds[2].cells.iter();
            cells.filter(|cell| cell.limit == Some(limit)).count()
        };
        assert_eq!(
            [limits(LIMIT), limits(EXCEPTION.1), limits(0.1)],
            [30, 2, 1]
        );
    }

    #[test]
    fn refuses_a_run_that_lacks_a_g4_cell_in_every_build() {
        let without = |file: &str| {
            let lines = file.lines().filter(|line| {
                !line.starts_with("1M IPv4 prefixes, public, 4-byte value, Fx, miss\t")
            });
            lines.map(|line| format!("{line}\n")).collect()
        };
        assert!(error(without).contains("no G4 cell"));
        assert!(error(|file| file.replace("# end\n", "")).contains("stopped early"));
    }

    #[test]
    fn refuses_another_cell_in_place_of_a_g4_cell() {
        let cell = "1M IPv4 prefixes, public, 4-byte value, Fx, miss\tdeciding\t1.15\t";
        for other in [
            "1M IPv4 prefixes, public, 4-byte value, Fx, miss again\tdeciding\t1.15\t",
            "1M IPv4 prefixes, public, 4-byte value, Fx, miss\trequired\t1.15\t",
            "1M IPv4 prefixes, public, 4-byte value, Fx, miss again\tdeciding\t-\t",
            "1M IPv4 prefixes, public, 4-byte value, Fx, miss\trequired\t-\t",
        ] {
            assert_ne!(error(|file| file.replace(cell, other)), "", "{other}");
        }
        // A public cell under the name of a second scattered one.
        let public =
            error(|file| file.replace("1M mixed paths, public,", "1M mixed paths, scattered,"));
        assert_ne!(public, "");
    }

    #[test]
    fn refuses_an_arm_that_is_there_twice() {
        let twice = |file: &str| {
            file.replace(
                "1M IPv4 prefixes, public, 4-byte value, Fx, miss\tdeciding\t1.15\t10\t20\tipnet again",
                "1M IPv4 prefixes, public, 4-byte value, Fx, miss\tdeciding\t1.15\t10\t20\tslash",
            )
        };
        assert!(error(twice).contains("slash is there twice"));
    }

    #[test]
    fn refuses_the_exception_on_any_other_cell_and_the_usual_limit_on_it() {
        for (name, limit, wrong) in [
            (
                "1M IPv4 prefixes, public, 4-byte value, Fx, miss",
                "1.15",
                "1.2",
            ),
            (EXCEPTION.0[0], "1.2", "1.15"),
            (EXCEPTION.0[1], "1.2", "1.15"),
        ] {
            let line = |limit| format!("{name}\t{DECIDING}\t{limit}\t");
            let error = error(|file| file.replace(&line(limit), &line(wrong)));
            assert!(error.contains(&format!("{name}: the limit is")), "{error}");
        }
    }

    #[test]
    fn refuses_other_limits_windows_and_rounds() {
        let cell = "1M IPv4 prefixes, public, 4-byte value, Fx, miss\tdeciding\t1.15\t10\t20";
        let slash = &format!("{cell}\tslash\t3\t1\t2\t5\t4");
        // The whole cell has another limit, and then none.
        assert!(
            error(|file| file.replace(
                cell,
                "1M IPv4 prefixes, public, 4-byte value, Fx, miss\tdeciding\t1.5\t10\t20"
            ))
            .contains("limit")
        );
        assert!(
            error(|file| file.replace(
                cell,
                "1M IPv4 prefixes, public, 4-byte value, Fx, miss\tdeciding\t-\t10\t20"
            ))
            .contains("limit")
        );
        // One arm differs from the others.
        for other in [
            "1M IPv4 prefixes, public, 4-byte value, Fx, miss\tdeciding\t1.5\t10\t20\tslash\t3\t1\t2\t5\t4",
            "1M IPv4 prefixes, public, 4-byte value, Fx, miss\tdeciding\t1.15\t11\t20\tslash\t3\t1\t2\t5\t4",
            "1M IPv4 prefixes, public, 4-byte value, Fx, miss\tdeciding\t1.15\t10\t20\tslash\t3\t1\t2\t5\t4\t6",
        ] {
            assert!(error(|file| file.replace(slash, other)).contains("did not run like"));
        }
        for time in ["0", "-1", "inf", "NaN", "x"] {
            let bad = format!("{cell}\tslash\t3\t1\t2\t5\t{time}");
            assert!(error(|file| file.replace(slash, &bad)).contains("a bad line"));
        }
        assert!(error(|file| file.replace("\t5\t4\n", "\n")).contains("only 3 rounds"));
    }

    #[test]
    fn refuses_one_file_copied_or_an_unknown_binary() {
        let file = files().swap_remove(0);
        let copies = vec![file; 3];
        assert!(
            parse_all(&copies, BINARIES)
                .err()
                .unwrap()
                .contains("another binary")
        );
        let same = error(|file| file.replace("# binary: b", "# binary: a"));
        assert!(same.contains("another binary"));
        assert!(parse_all(&files(), "a  align-4/x\n").is_err());
    }
}
