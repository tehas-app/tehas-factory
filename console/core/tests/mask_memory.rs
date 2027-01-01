//! A long line of a log costs the mask a bounded memory, whatever stands in it: the log
//! server reads one of 16 MiB in a container of 256 MiB. Each line is masked in a program
//! of its own, for the memory is that of the whole process.

use std::process::Command;
use tehas_core::mask;

const CASE: &str = "MADEUP_CASE";

/// A value, what fills the line, and its end. Every value is made up.
const CASES: [(&str, &str, &str); 5] = [
    ("Zq9x4417", "Zq9x4417", r"\n"),
    ("Zq9x4417", r"Zq9x441\u0037", ""),
    ("Zq9x4417", r"Zq9x441\u0037 ", ""),
    ("////////", r"\/", ""),
    ("pa\"ss wo-4417", r"a \\ word, ", r#"pa\"ss wo-4417"#),
];

/// The most of the process so far, in MiB.
fn most() -> usize {
    let text = std::fs::read_to_string("/proc/self/status").unwrap();
    let line = text.lines().find_map(|line| line.strip_prefix("VmHWM:"));
    let words = line.unwrap().split_whitespace();
    words.into_iter().next().unwrap().parse::<usize>().unwrap() >> 10
}

#[test]
fn a_long_line_with_escapes_takes_a_bounded_memory() {
    if let Ok(case) = std::env::var(CASE) {
        return masked(CASES[case.parse::<usize>().unwrap()]);
    }
    let name = "a_long_line_with_escapes_takes_a_bounded_memory";
    let started = (0..CASES.len()).map(|case| {
        let mut program = Command::new(std::env::current_exe().unwrap());
        program.args(["--exact", name, "--nocapture"]);
        program
            .env(CASE, case.to_string())
            .env("HOME", "/nonexistent");
        program
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap()
    });
    for program in started.collect::<Vec<_>>() {
        let out = program.wait_with_output().unwrap();
        let said = String::from_utf8_lossy(&out.stdout);
        assert!(out.status.success() && said.contains("1 passed"), "{said}");
    }
}

/// The way of the log server: the values as sums, the bytes of the file held, its lines
/// masked as one window.
fn masked((value, unit, end): (&str, &str, &str)) {
    mask::set_sums(&mask::sums_line_of(&[value.to_string()], &[6; 16])).unwrap();
    let mut file = Vec::with_capacity(16 << 20);
    while file.len() + unit.len() + end.len() <= 16 << 20 {
        file.extend_from_slice(unit.as_bytes());
    }
    file.extend_from_slice(end.as_bytes());
    let lines = vec![String::from_utf8_lossy(&file).into_owned()];
    let out = mask::mask_lines(&lines).0;
    let most = most();
    tehas_core::outln!("{unit:?}: {most} MiB with {} bytes", file.len());
    assert!(!out[0].contains("4417") && !out[0].contains(r"\/"));
    assert!(most < 224, "{unit:?}: {most} MiB");
}
