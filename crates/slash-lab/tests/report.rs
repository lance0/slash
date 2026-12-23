//! `report` has to know every G4 cell that `speed` prints, by name, role and limit.

use std::fmt::Write;
use std::fs;
use std::process::Command;

#[test]
fn the_report_accepts_the_cells_that_speed_prints() {
    let directory = std::env::temp_dir().join(format!("slash-lab-report-{}", std::process::id()));
    fs::create_dir(&directory).unwrap();
    let lab = |args: &[&str]| {
        let lab = Command::new(env!("CARGO_BIN_EXE_slash-lab"))
            .args(args)
            .current_dir(&directory)
            .output()
            .unwrap();
        let error = String::from_utf8(lab.stderr).unwrap();
        assert!(lab.status.success(), "{args:?}: {error}");
        String::from_utf8(lab.stdout).unwrap()
    };

    let mut routes = String::new();
    for net in 0..60_000_u32 {
        let [_, a, b, c] = net.to_be_bytes();
        writeln!(routes, "{}.{b}.{c}.0/24\n2001:db8:{net:x}::/48", 10 + a).unwrap();
    }
    fs::write(directory.join("routes.txt"), routes).unwrap();
    let cells = lab(&["speed", "--smoke", "routes.txt"]);

    let mut binaries = String::new();
    for align in 4..=6 {
        writeln!(binaries, "hash{align}  align-{align}/release/slash-lab").unwrap();
        let build = format!("# function alignment: {align}\n# binary: hash{align}\n{cells}");
        fs::write(directory.join(format!("build-{align}.tsv")), build).unwrap();
    }
    fs::write(directory.join("binaries.txt"), binaries).unwrap();
    fs::write(directory.join("inputs.txt"), "").unwrap();
    // The log covers no cell, so every one of them is invalid.
    fs::write(directory.join("watch.tsv"), "1\t0\t0\tnone\n").unwrap();
    let report = lab(&["report", "."]);
    assert!(report.contains("\n  33 INVALID\n"), "{report}");
    fs::remove_dir_all(&directory).unwrap();
}
