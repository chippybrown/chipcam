//! Masso with an automatic tool changer: the program is written as the shop's Fusion post
//! (massoERBv04.cps) and the programs it made for the router write it:
//! "G90 G94 G17 / G21 / G28 G91 Z0. / G90" to open; between tools "G28 G91 Z0. / G90 / M5 / M1 /
//! T.. M6 / T.. (the next tool, preloaded) / S.. M3 / G4 P4500 / G54"; and at the end
//! "M5 / G28 G91 Z0. / G90 / G28 G91 X0. Y0. / G90 / M30". No M0 pause when every tool has a number.

use chipcam_engine::ops::{Move, Operation, Pass, Tool, ToolKind, job_gcode_post};
use chipcam_engine::setup::{Dialect, MachineSetup, Post, Setup, SpindleStart, ToolChange};

fn op(name: &str, number: Option<u32>, rpm: f64) -> Operation {
    let moves = vec![Move { to: [5.0, 5.0, -1.0], rapid: false }, Move { to: [25.0, 5.0, -1.0], rapid: false }];
    Operation {
        name: name.into(),
        // A tool's name comes from its geometry, so each number gets its own diameter; no number: a V-bit.
        tool: match number {
            Some(n) => Tool { kind: ToolKind::EndMill, diameter: 2.0 + n as f64, number, rpm, ..Tool::default() },
            None => Tool { kind: ToolKind::VBit, angle_deg: 60.0, rpm, ..Tool::default() },
        },
        passes: vec![Pass { moves }],
        warnings: Vec::new(),
        dwell_s: 0.0,
    }
}

/// A Masso machine as a Machine Setup saved before the ATC dialect would have it: the default
/// tool change (a pause) and spindle start (a pause).
fn masso(machine: MachineSetup) -> Post {
    Post::from_setup(&Setup { machine: Some(MachineSetup { dialect: Dialect::Masso, ..machine }), ..Setup::default() }, 5.0)
}

fn lines(g: &str) -> Vec<&str> {
    g.lines().filter(|l| !l.starts_with('(')).collect()
}

fn index(l: &[&str], at: usize, want: &str) -> usize {
    l[at..].iter().position(|x| *x == want).map(|i| i + at).unwrap_or_else(|| panic!("no {want:?} after line {at} in {l:#?}"))
}

#[test]
fn a_three_tool_program_has_the_shops_header_tool_changes_and_footer() {
    let ops = [op("Rough", Some(2), 18000.0), op("Finish", Some(5), 20000.0), op("Engrave", Some(12), 12000.0)];
    let g = job_gcode_post(&ops, "ATC job", &masso(MachineSetup::default()), None);
    let l = lines(&g);
    // Header: modal setup, units, Z home.
    assert_eq!(&l[..4], ["G90 G94 G17", "G21", "G28 G91 Z0.", "G90"], "{g}");
    // First tool: spindle off, change, preload of the next tool, speed, spin-up wait, work offset.
    let i = 4;
    assert_eq!(&l[i..i + 6], ["M5", "T2 M6", "T5", "S18000 M3", "G4 P4500", "G54"], "{g}");
    // Between tools: Z home, absolute again, spindle off, optional stop, then the same.
    let j = index(&l, i + 6, "T5 M6");
    assert_eq!(&l[j - 4..j + 5], ["G28 G91 Z0.", "G90", "M5", "M1", "T5 M6", "T12", "S20000 M3", "G4 P4500", "G54"], "{g}");
    let k = index(&l, j + 1, "T12 M6");
    // The last tool preloads the first, to be ready for the next run.
    assert_eq!(&l[k - 4..k + 5], ["G28 G91 Z0.", "G90", "M5", "M1", "T12 M6", "T2", "S12000 M3", "G4 P4500", "G54"], "{g}");
    // Footer.
    let n = l.len();
    assert_eq!(&l[n - 6..], ["M5", "G28 G91 Z0.", "G90", "G28 G91 X0. Y0.", "G90", "M30"], "{g}");
    // A numbered ATC program never stops for the operator or writes the GRBL M3 S form.
    assert!(!l.contains(&"M0"), "{g}");
    assert!(!g.contains("M3 S"), "{g}");
    assert!(!g.contains("MSG"), "{g}");
    // Every T.. M6 is the library's number, nothing is made up.
    let m6: Vec<&&str> = l.iter().filter(|x| x.ends_with(" M6")).collect();
    assert_eq!(m6, [&"T2 M6", &"T5 M6", &"T12 M6"]);
}

#[test]
fn the_spindle_wait_is_milliseconds_and_the_machine_setups_own_wait_wins() {
    let ops = [op("A", Some(1), 18000.0)];
    // Spindle start left at a pause (the saved default): an ATC program waits 4.5 s instead of M0.
    let g = job_gcode_post(&ops, "t", &masso(MachineSetup::default()), None);
    assert!(g.contains("G4 P4500\n") && !g.contains("M0"), "{g}");
    // A wait the Machine Setup sets is the one written, in milliseconds.
    let g = job_gcode_post(
        &ops,
        "t",
        &masso(MachineSetup { spindle_start: Some(SpindleStart::Wait), spindle_delay_s: 6.0, ..MachineSetup::default() }),
        None,
    );
    assert!(g.contains("G4 P6000\n") && !g.contains("G4 P4500"), "{g}");
    // Spindle start set to none writes no wait at all.
    let g = job_gcode_post(&ops, "t", &masso(MachineSetup { spindle_start: Some(SpindleStart::None), ..MachineSetup::default() }), None);
    assert!(!g.contains("G4"), "{g}");
}

#[test]
fn masso_always_changes_tools_with_m6_even_from_an_old_pause_setup() {
    let post = masso(MachineSetup { tool_change: ToolChange::Pause, ..MachineSetup::default() });
    assert_eq!(post.tool_change, ToolChange::M6);
    let g = job_gcode_post(&[op("A", Some(3), 18000.0), op("B", Some(4), 18000.0)], "t", &post, None);
    assert!(g.contains("T3 M6\n") && g.contains("T4 M6\n") && !g.contains("M0"), "{g}");
}

#[test]
fn one_tool_at_two_speeds_changes_no_tool() {
    let g = job_gcode_post(&[op("A", Some(1), 18000.0), op("B", Some(1), 16000.0)], "t", &masso(MachineSetup::default()), None);
    let l = lines(&g);
    assert_eq!(l.iter().filter(|x| x.ends_with(" M6")).count(), 1, "{g}");
    // No preload (the only tool), no second M1, a speed change is a new S.. M3 and wait without G54 again.
    assert!(!g.contains("M1\n") && !l.contains(&"T1"), "{g}");
    assert_eq!(l.iter().filter(|x| **x == "G54").count(), 1, "{g}");
    assert!(l.contains(&"S16000 M3"), "{g}");
}

#[test]
fn a_tool_with_no_number_still_stops_for_a_hand_change_but_a_numbered_one_does_not() {
    let g = job_gcode_post(&[op("A", Some(1), 18000.0), op("Hand", None, 18000.0)], "t", &masso(MachineSetup::default()), None);
    // The numberless tool can't be called: it is the one M0, with its message, and no preload of it.
    assert_eq!(g.matches("\nM0\n").count(), 1, "{g}");
    assert!(g.contains("(MSG, Load the 60deg V-bit by hand"), "{g}");
    assert!(!lines(&g).iter().any(|x| x.starts_with("T") && !x.ends_with("M6")), "{g}");
}

#[test]
fn tool_numbers_outside_the_atc_are_warned_about_once_at_the_top() {
    let ops = [op("A", Some(16), 18000.0), op("Laser", Some(111), 18000.0), op("B", Some(17), 18000.0), op("C", Some(0), 18000.0), op("D", Some(17), 18000.0)];
    let g = job_gcode_post(&ops, "t", &masso(MachineSetup::default()), None);
    let warnings: Vec<&str> = g.lines().filter(|l| l.contains("WARNING")).collect();
    assert_eq!(warnings.len(), 2, "{g}");
    assert!(warnings[0].contains("tool 17") && warnings[1].contains("tool 0"), "{warnings:?}");
    // They come before the program's own first line of code.
    let first_code = g.lines().position(|l| l.starts_with("G90")).unwrap();
    assert!(g.lines().position(|l| l.contains("WARNING")).unwrap() < first_code);
    // T1-T16 and the T111 laser are fine.
    let ok = job_gcode_post(&ops[..2], "t", &masso(MachineSetup::default()), None);
    assert!(!ok.contains("WARNING"), "{ok}");
}

#[test]
fn inches_only_change_the_units_line() {
    use chipcam_engine::setup::Units;
    let g = job_gcode_post(&[op("A", Some(1), 18000.0)], "t", &masso(MachineSetup { units: Units::Inch, ..MachineSetup::default() }), None);
    let l = lines(&g);
    assert_eq!(&l[..4], ["G90 G94 G17", "G20", "G28 G91 Z0.", "G90"], "{g}");
}

#[test]
fn other_controllers_are_not_changed() {
    for d in [Dialect::Grbl, Dialect::Mach, Dialect::LinuxCnc, Dialect::Marlin] {
        let post = Post::from_setup(&Setup { machine: Some(MachineSetup { dialect: d, ..MachineSetup::default() }), ..Setup::default() }, 5.0);
        let g = job_gcode_post(&[op("A", Some(1), 18000.0), op("B", Some(2), 18000.0)], "t", &post, None);
        assert!(!g.contains("G28") && !g.contains("G54") && !g.contains("G94") && !g.contains("M1\n"), "{d:?}\n{g}");
    }
}
