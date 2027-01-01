//! Code the workspace's programs share. Each part here holds one rule that
//! more than one program keeps, so the rule is written once.

pub mod access;
pub mod accounts;
pub mod adapter_fails;
pub mod approval;
pub mod asks;
pub mod attach_env;
pub mod blockers;
pub mod broken_off;
pub mod call;
pub mod carry;
pub mod clock;
pub mod credit;
pub mod cycle_notes;
pub mod depth;
pub mod disk;
pub mod driver;
pub mod egress;
pub mod end_fault;
pub mod entries;
pub mod env_file;
pub mod events;
pub mod exit;
pub mod features;
pub mod file;
pub mod finish_folder;
// The fuzz bodies of #3352, for the workspace in ../../fuzz, and the
// fixed corpora that run as unit tests at the foot of src/fuzz.rs. A
// build for shipping leaves them out.
#[cfg(any(feature = "fuzzing", test))]
#[doc(hidden)]
pub mod fuzz;
pub mod git_call;
pub mod git_pins;
pub mod grammar;
pub mod grant;
pub mod hold;
pub mod hold_reads;
pub mod home;
pub mod hostnet;
pub mod install;
pub mod issue_folders;
pub mod issue_hold;
pub mod issue_pull;
pub mod issue_read;
pub mod journal;
pub mod jq;
pub mod kept;
pub mod kinds;
pub mod label_pins;
pub mod lean_says;
pub mod ledger;
pub mod left_containers;
pub mod limit;
pub mod links;
pub mod lock;
pub mod log_line;
mod loose;
pub mod mask;
pub mod models;
pub mod opened_changes;
pub mod order;
pub mod out;
pub mod outcome;
pub mod outside;
pub mod owed;
pub mod own_changes;
pub mod parts;
pub mod pause;
pub mod person_log;
pub mod plan;
pub mod plugin;
pub mod poll_cost;
pub mod question;
pub mod queue_lists;
pub mod raise;
pub mod read_access;
pub mod read_folder;
pub mod read_front;
pub mod read_keys;
pub mod read_only;
pub mod refresh;
pub mod release;
pub mod retry;
pub mod rukas;
pub mod run_word;
pub mod runstream;
pub mod sandbox;
pub mod secret;
pub mod served;
pub mod session_credit;
pub mod settings;
pub mod size;
pub mod slice;
pub mod snapshot;
pub mod stack;
pub mod started_from;
pub mod starts;
pub mod sum;
pub mod tail;
pub mod testdir;
#[cfg(any(test, feature = "testing"))]
pub mod testing;
pub mod text;
pub mod textcheck;
pub mod time;
pub mod token_ask;
pub mod tree_ages;
pub mod units;
pub mod unread;
pub mod verb;
pub mod version;

/// The present moment, as a `SystemTime`: what stamps the day book's
/// asks and settles. Built from the one clock in `crate::time`, so no
/// host code outside it reads the host's clock.
fn moment() -> std::time::SystemTime {
    std::time::UNIX_EPOCH + std::time::Duration::from_millis(time::now_ms().max(0) as u64)
}
