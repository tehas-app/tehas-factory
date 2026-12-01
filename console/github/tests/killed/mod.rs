//! A runner over another whose chosen calls are made by a real program
//! under `Bounded`: it prints what the other runner answers, or printed as
//! it failed, and is then killed. So a test reads what the adapter makes of
//! a killed call through the runner a host uses.

use tehas_core::forge::{Bounded, Failed, GhRunner};
use tehas_core::testdir::TestDir;

pub struct Killed {
    inner: Box<dyn GhRunner>,
    at: fn(&[&str]) -> bool,
    dir: TestDir,
}

/// `inner`, with each call `at` picks killed after it printed its answer.
pub fn killed(inner: Box<dyn GhRunner>, at: fn(&[&str]) -> bool) -> Killed {
    let dir = TestDir::new("killed-gh");
    tehas_core::testing::write_exe(dir.join("gh"), "#!/bin/sh\ncat \"$1\"\nkill -KILL $$\n")
        .unwrap();
    Killed { inner, at, dir }
}

impl GhRunner for Killed {
    fn run(&mut self, args: &[&str]) -> Result<String, String> {
        self.run_answer(args).map_err(|f| f.why)
    }

    fn run_input(&mut self, args: &[&str], input: &str) -> Result<String, String> {
        self.inner.run_input(args, input)
    }

    fn run_answer(&mut self, args: &[&str]) -> Result<String, Failed> {
        let got = self.inner.run_answer(args);
        if !(self.at)(args) {
            return got;
        }
        let printed = match &got {
            Ok(out) => out.clone(),
            Err(Failed {
                answer: Some(out), ..
            }) => out.clone(),
            Err(_) => return got,
        };
        let (answer, program) = (self.dir.join("answer"), self.dir.join("gh"));
        std::fs::write(&answer, printed).unwrap();
        let mut gh = Bounded::new(
            program.to_str().unwrap(),
            std::time::Duration::from_secs(10),
        );
        gh.run_answer(&[answer.to_str().unwrap()])
    }
}
