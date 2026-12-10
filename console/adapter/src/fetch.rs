//! The fetch-only run of 10.8: the one-shot the timer starts, and
//! `tehas update` starts through the instance's rule, under the adapter
//! host's user, with no port calls, no token and no component loaded.
//! It takes its job from the spool the login user writes and nothing
//! comes on a command line (the unit's word, and 10.5's).
//!
//! The jobs that spool holds come with the staging of `tehas update`
//! (#3327), which is where the job's format is written. Until that
//! format exists there is nothing to fetch: an empty spool is the run
//! going well, and a spool that holds a job of no known format is
//! refused, not fetched, so no bytes move on what the host cannot read.

use crate::config::Config;

/// One pass of the fetch-only run: Ok when there was nothing to fetch,
/// and the host's word of why there was, or why the spool would not
/// open, when there was.
pub fn run(cfg: &Config) -> Result<(), String> {
    let spool = cfg.run.join("fetch");
    let entries = std::fs::read_dir(&spool)
        .map_err(|why| format!("the fetch spool {} does not open: {why}", spool.display()))?;
    let mut jobs: Vec<String> = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|why| format!("the fetch spool does not read: {why}"))?;
        jobs.push(entry.file_name().to_string_lossy().into_owned());
    }
    if jobs.is_empty() {
        eprintln!(
            "adapter: the fetch spool of instance {} is empty; nothing to fetch",
            cfg.id
        );
        return Ok(());
    }
    jobs.sort();
    Err(format!(
        "the fetch spool holds {}, and no fetch job format is defined until tehas update's staging writes one (#3327): a job the host cannot read is refused, not fetched",
        jobs.join(", ")
    ))
}
