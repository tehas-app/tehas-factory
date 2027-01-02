//! The line of sums a program is given holds the files of the factory's
//! folder: the test makes the line with a home of its own, and starts itself
//! again with the line and no home, as the MCP server's container has none.
//! The mask reads the home once for the run, so the test stands alone in its
//! own binary. The value is made up.

use tehas_core::testdir::TestDir;

const SECRET: &str = "9f3a6c1e5b7d2048a1c4e6f8093b5d7f2a4c6e80";
/// The shortest the mask holds, and one of a common length.
const SHORT: [&str; 2] = ["Hq7vNc3X", "Yd5Rn8Kx2Wq7Mj4T3Vb"];
const GIVEN: &str = "MASK_KEPT_LINE";
const SIG: &str = "MASK_KEPT_SIG";

/// The signature of a park that has the values in two of its words.
fn sig(secret: &str) -> String {
    let cap = format!("verify-failed:{secret}");
    tehas_core::question::park_sig("develop", &cap, "", "verify", SHORT[0])
}

#[test]
fn a_program_given_the_sums_alone_hides_the_client_secret_and_short_ones() {
    let text = format!("the answer: {SECRET}, {} {}.", SHORT[0], SHORT[1]);
    if let Ok(line) = std::env::var(GIVEN) {
        assert!(std::env::var_os("HOME").is_none());
        tehas_core::mask::set_sums(&line).expect("the line is one of sums");
        assert_eq!(tehas_core::mask::mask(&text), "the answer: ***, *** ***.");
        // The cycle knows the values and a server their sums: one signature.
        assert_eq!(std::env::var(SIG).as_ref(), Ok(&sig(SECRET)));
        assert_eq!(sig(SECRET), sig(SHORT[1]));
        return;
    }
    let home = TestDir::new("mask-kept-sums");
    let file = tehas_core::kept::CLIENT_SECRET.of_home(&home);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, format!("{SECRET}\n")).unwrap();
    let settings = format!("A_PASSWORD={}\nB_PASSWORD={}\n", SHORT[0], SHORT[1]);
    std::fs::write(tehas_core::kept::PRIVATE_ENV.of_home(&home), settings).unwrap();
    std::env::set_var("HOME", home.path());
    let line = tehas_core::mask::sums_line(&[7; 16]);
    assert!(!line.contains(SECRET) && SHORT.iter().all(|s| !line.contains(s)));
    let child = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "a_program_given_the_sums_alone_hides_the_client_secret_and_short_ones",
        ])
        .env_clear()
        .env(GIVEN, &line)
        .env(SIG, sig(SECRET))
        .output()
        .unwrap();
    assert!(
        child.status.success(),
        "{}",
        String::from_utf8_lossy(&child.stdout)
    );
}
