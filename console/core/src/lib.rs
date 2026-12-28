//! Code the workspace's programs share. Each part here holds one rule that
//! more than one program keeps, so the rule is written once.

pub mod access;
pub mod accounts;
#[cfg(feature = "mask")]
pub mod adapter_fails;
#[cfg(feature = "mask")]
pub mod approval;
#[cfg(feature = "mask")]
pub mod asks;
pub mod attach_env;
pub mod blockers;
#[cfg(feature = "mask")]
pub mod call;
pub mod carry;
#[cfg(feature = "mask")]
pub mod clock;
#[cfg(feature = "mask")]
pub mod credit;
pub mod cycle_notes;
pub mod depth;
pub mod disk;
pub mod driver;
pub mod egress;
#[cfg(feature = "mask")]
pub mod end_fault;
pub mod env_file;
pub mod events;
pub mod exit;
pub mod features;
pub mod file;
// The fuzz bodies of #3352, for the workspace in ../../fuzz, and the
// fixed corpora that run as unit tests at the foot of src/fuzz.rs. A
// build for shipping leaves them out.
#[cfg(any(feature = "fuzzing", test))]
#[doc(hidden)]
pub mod fuzz;
pub mod grammar;
pub mod grant;
pub mod hold;
#[cfg(feature = "mask")]
pub mod hold_reads;
pub mod home;
pub mod hostnet;
pub mod install;
pub mod issue_hold;
pub mod issue_pull;
#[cfg(feature = "mask")]
pub mod issue_read;
#[cfg(feature = "mask")]
pub mod journal;
pub mod jq;
pub mod kept;
pub mod kinds;
pub mod label_pins;
pub mod lean_says;
pub mod ledger;
pub mod limit;
pub mod lock;
mod loose;
#[cfg(feature = "mask")]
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
#[cfg(feature = "mask")]
pub mod question;
pub mod queue_lists;
#[cfg(feature = "mask")]
pub mod raise;
pub mod read_folder;
pub mod read_front;
pub mod read_keys;
pub mod read_only;
pub mod refresh;
pub mod release;
#[cfg(feature = "mask")]
pub mod retry;
pub mod rukas;
pub mod runstream;
pub mod sandbox;
pub mod secret;
#[cfg(feature = "mask")]
pub mod session_credit;
pub mod settings;
#[cfg(feature = "mask")]
pub mod size;
pub mod slice;
pub mod snapshot;
pub mod stack;
pub mod starts;
pub mod sum;
pub mod tail;
pub mod testdir;
#[cfg(any(test, feature = "testing"))]
pub mod testing;
pub mod text;
pub mod textcheck;
pub mod time;
#[cfg(feature = "mask")]
pub mod token_ask;
pub mod units;
#[cfg(feature = "mask")]
pub mod verb;
pub mod version;

/// The present moment, as a `SystemTime`: what stamps the day book's
/// asks and settles. Built from the one clock in `crate::time`, so no
/// host code outside it reads the host's clock.
fn moment() -> std::time::SystemTime {
    std::time::UNIX_EPOCH + std::time::Duration::from_millis(time::now_ms().max(0) as u64)
}
