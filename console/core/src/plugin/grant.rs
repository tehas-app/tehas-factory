//! The grants a plugin may ask for, and nothing else.
//!
//! The standard's §5 says it plainly (`tehas-standard` `v3/plugins.md:214-216`):
//! "A plugin **asks** by name in `asks`; a grant gives a value only on a
//! host. Names are `name` or `name:<value>`. A host refuses a name it does
//! not know." Its conformance rule (`:20-23`) reads a plain statement of what
//! a host does as a MUST, so refusing an unknown name is required, not
//! courteous: a manifest that asks `weather:` must fail here rather than
//! install and be granted nothing in silence.
//!
//! What a name *earns* is decided elsewhere. Nothing is granted from a
//! manifest (`docs/specs/2026-11-25-plugins-2.0.0-operator.md:841-848`): for
//! our own plugins the signed vetted entry is the grant, and for a
//! third-party plugin a person approves each destination by name. This module
//! only knows the words, so that a plugin's author learns the difference
//! before the host runs anything.
//!
//! The list is the standard's §5, common and admin-given, plus the two the
//! operator's own specs add. §5 `:228` says a host may add its own and lists
//! them in its spec; these are ours, and the provenance of every name is the
//! comment beside it. `view:<id>` and `skill:<id>` are host additions, not
//! §5 names: `docs/specs/2026-11-21-plugins-v2.md:65,68` and
//! `docs/specs/2026-11-21-plugins-v2-chats.md:49`. The standard lists
//! neither, which it is wrong about and has been told.

/// The most characters a parameterised name's value may hold.
const VALUE_MAX: usize = 64;

/// The names of `live:`, floating 5.5. Four, so a plugin's at most 4 asks
/// follow from each being asked once.
const LIVE: [&str; 4] = ["status", "running", "analytics", "plugins"];

/// The days of `clock:`, from `mon`.
pub const DAYS: [&str; 7] = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];

/// The longest `every:` period, 720h, in minutes.
const EVERY_MAX: u64 = 720 * 60;

/// The names with no value on them, each §5's at the line noted.
const PLAIN: [&str; 18] = [
    "product",         // :217
    "history",         // :217
    "files",           // :217
    "cycles",          // :217
    "issues",          // :217
    "pages",           // :217
    "keep",            // :219, a private /state
    "model:images",    // :220-221, a name of its own, not a token count
    "feed:advisories", // :219, and named again below by its shape
    "industry:logs",   // :219
    "view",            // :221
    "menu",            // :221
    "record",          // :222
    "issue:draft",     // :222
    "issue:advisory",  // :235-239
    "net:", // :223, written so by the standard; in 2.1 only an adapter reaches the network (operator :872)
    "http", // :227, an adapter's alone; the manifest's kind decides
    "viewer:login", // :224-227
];

/// Whether `word` is a grant 2.0 knows. The reason says what a near miss
/// wanted, so `feed:` alone and `feed:mesh` do not come back the same.
pub fn check(word: &str) -> Result<(), String> {
    if PLAIN.contains(&word) {
        return Ok(());
    }
    let Some((front, value)) = word.split_once(':') else {
        return Err(not_a_grant());
    };
    if value.is_empty() {
        return Err(format!("{front}: wants a value after the colon"));
    }
    if value.len() > VALUE_MAX {
        return Err(format!("{front}: its value is over {VALUE_MAX} characters"));
    }
    match front {
        // :220. A token budget for one run.
        "model" if is_number(value) => Ok(()),
        // :221 and 6.3, and this reader's pairing of an entry to its id.
        // `skill:` and `view:` are the host's own, from its v2 specs.
        "action" | "tool" | "view" | "skill" if super::is_action_id(value) => Ok(()),
        // :218. Which feeds exist is the host's and the vetted entry's, so
        // only that the name is a word is checked here.
        "feed" if is_value(value) => Ok(()),
        // Floating 5.5: a closed list; a later minor may add a name.
        "live" if LIVE.contains(&value) => Ok(()),
        "live" => Err(format!("live: {value} is not one of {}", LIVE.join(", "))),
        // :219.
        "industry" if is_value(value) => Ok(()),
        // Floating 1.6. The laws over all of a plugin's asks, one kind, four
        // words, 24 times a day and the floor with `model`, are the
        // manifest reader's.
        "every" => every(value).map(|_| ()),
        "clock" => clock(value).map(|_| ()),
        // :222 and :231. The policy an admin attaches to a gate
        // (`hook:before:<event>=<policy>`) is the grant's, never a
        // manifest's, so a `=` in an ask names nothing.
        "hook" if is_hook(value) => Ok(()),
        // :233.
        "phase" if super::is_action_id(value) => Ok(()),
        // :234.
        "answer" if is_value(value) => Ok(()),
        // :648, §14.
        "device" if is_value(value) => Ok(()),
        _ => Err(not_a_grant()),
    }
}

/// Why a word is not a grant. The list is not shown: it is the standard's
/// §5 and the host's own, and a plugin's author reads those, not a host's
/// error text.
fn not_a_grant() -> String {
    "is not a grant 2.0 knows, of the standard's §5 and the host's own list".to_string()
}

/// A value of lower-case letters, digits and `._-`.
fn is_value(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"._-".contains(&b))
}

/// A token count, as `model:<tokens>` wants.
fn is_number(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

/// Whether `word` is a token budget, `model:<tokens>`: the ask the 1h floor
/// of `every:` follows.
pub fn is_model_budget(word: &str) -> bool {
    word.strip_prefix("model:").is_some_and(is_number)
}

/// A schedule word, read: `every:` in minutes, or `clock:` as a set of days
/// (bit 0 `mon` to bit 6 `sun`) and minutes of the day.
#[derive(Debug, PartialEq, Eq)]
pub enum Schedule {
    Every(u32),
    Clock { days: u8, times: Vec<u16> },
}

/// The schedule `word` asks, or `None` when it is not a well formed
/// `every:` or `clock:` word.
pub fn schedule(word: &str) -> Option<Schedule> {
    match word.split_once(':')? {
        ("every", v) => every(v).ok().map(Schedule::Every),
        ("clock", v) => clock(v)
            .ok()
            .map(|(days, times)| Schedule::Clock { days, times }),
        _ => None,
    }
}

/// `<n>m` or `<n>h`, 1m to 720h, in its largest whole unit. The minutes.
fn every(v: &str) -> Result<u32, String> {
    let split = v.find(|c: char| !c.is_ascii_digit()).unwrap_or(v.len());
    let (n, unit) = v.split_at(split);
    if n.is_empty() {
        return Err("every: expected <n>m or <n>h, such as every:5m".to_string());
    }
    if unit.is_empty() {
        return Err(format!("every: {v} has no unit, and means every:{v}h"));
    }
    let per = match unit {
        "m" => 1,
        "h" => 60,
        _ => return Err(format!("every: the unit is m or h, not {unit}")),
    };
    let minutes = n.parse::<u64>().ok().and_then(|n| n.checked_mul(per));
    let minutes = match minutes {
        Some(0) => return Err("every: the period is at least 1m".to_string()),
        Some(m) if m <= EVERY_MAX => m,
        _ => return Err("every: the period is at most 720h".to_string()),
    };
    let one = if minutes % 60 == 0 {
        format!("{}h", minutes / 60)
    } else {
        format!("{minutes}m")
    };
    if one != v {
        return Err(format!("every: {v} is written every:{one}"));
    }
    Ok(minutes as u32)
}

/// `<days>@<times>`: the days as bits, and the times as minutes of the day.
fn clock(v: &str) -> Result<(u8, Vec<u16>), String> {
    let Some((days, times)) = v.split_once('@') else {
        return Err("clock: expected <days>@<times>, such as clock:mon-fri@06:00".to_string());
    };
    let mut set = 0u8;
    if days == "daily" {
        set = 0x7f;
    } else {
        for item in days.split(',') {
            let (a, b) = match item.split_once('-') {
                Some((a, b)) => (day(a), day(b)),
                None => (day(item), day(item)),
            };
            let (Some(a), Some(b)) = (a, b) else {
                return Err(format!(
                    "clock: {item} is not daily, a day of mon to sun or a range of them"
                ));
            };
            if item.contains('-') && a >= b {
                return Err(format!("clock: the range {item} does not run forward"));
            }
            for (d, name) in DAYS.iter().enumerate().take(b + 1).skip(a) {
                if set & (1 << d) != 0 {
                    return Err(format!("clock: {name} is named twice"));
                }
                set |= 1 << d;
            }
        }
    }
    let mut minutes = Vec::new();
    for t in times.split(',') {
        let m = time(t).ok_or_else(|| format!("clock: {t} is not a time of 00:00 to 23:59"))?;
        if minutes.contains(&m) {
            return Err(format!("clock: {t} is named twice"));
        }
        minutes.push(m);
    }
    Ok((set, minutes))
}

fn day(s: &str) -> Option<usize> {
    DAYS.iter().position(|d| *d == s)
}

/// `HH:MM`, 24-hour, as minutes of the day.
fn time(t: &str) -> Option<u16> {
    let (h, m) = t.split_once(':')?;
    let two = |s: &str| (s.len() == 2 && is_number(s)).then(|| s.parse::<u16>().ok())?;
    let (h, m) = (two(h)?, two(m)?);
    (h < 24 && m < 60).then_some(h * 60 + m)
}

/// `<when>:<event>`, as `hook:` wants. Which points exist is part 5's list
/// and the gate's knowledge, so only the shape is here.
fn is_hook(s: &str) -> bool {
    match s.split_once(':') {
        Some((when, event)) => is_value(when) && is_value(event),
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::{check, is_model_budget, schedule, Schedule, PLAIN};

    fn ok(word: &str) {
        assert_eq!(check(word), Ok(()), "{word}");
    }

    fn refused(word: &str) -> String {
        match check(word) {
            Ok(()) => panic!("{word} was accepted"),
            Err(why) => why,
        }
    }

    /// Every name of the list is accepted. The list is the reader's whole
    /// knowledge of what a plugin may ask, so it is checked in full rather
    /// than by samples.
    #[test]
    fn every_name_of_the_list_is_a_grant() {
        for word in PLAIN {
            ok(word);
        }
        for word in [
            "model:2000",
            "action:refresh",
            "tool:find",
            "view:energy",
            "skill:grill",
            "feed:mesh",
            "feed:host",
            "live:status",
            "every:1m",
            "clock:daily@06:00",
            "clock:mon-fri@06:00",
            "hook:after:change.offered",
            "hook:before:change.offered",
            "phase:review",
            "answer:review",
            "device:camera",
        ] {
            ok(word);
        }
    }

    /// A name the list does not hold is refused. `feed` with no colon and
    /// `viewer` with no `:login` are the two a plugin's author is likeliest
    /// to write, so they are named here and not left to the general case.
    #[test]
    fn a_name_the_host_does_not_know_is_refused() {
        for word in [
            "weather",
            "wheather",
            "feed",
            "viewer",
            "gate:verify",
            "needs:specs",
        ] {
            assert!(
                refused(word).starts_with("is not a grant"),
                "{word}: {}",
                refused(word)
            );
        }
    }

    /// The near miss that matters: a parameterised name with nothing on it.
    /// `feed:notes` is a grant and `feed:` is not, so a manifest cannot ask
    /// its way to every feed by naming the front alone. The counter-assertion
    /// is in the same test: the bare front is refused where the named feed is
    /// accepted.
    #[test]
    fn a_parameterised_name_needs_its_value() {
        for front in [
            "feed", "live", "every", "model", "action", "skill", "view", "clock",
        ] {
            let bare = format!("{front}:");
            assert!(
                refused(&bare).starts_with(&format!("{front}: wants a value")),
                "{bare}: {}",
                refused(&bare)
            );
        }
        ok("feed:notes");
        ok("model:1000");
        ok("skill:notes");
    }

    /// The value of each parameterised name keeps to its shape, so a stray
    /// word does not become a grant by landing after a colon.
    #[test]
    fn a_parameterised_name_wants_its_value_of_the_right_shape() {
        let not = [
            "model:many",
            "action:Refresh",
            "skill:grill/me",
            "feed:MEsh",
            "phase:1",
        ];
        for word in not {
            assert!(
                refused(word).starts_with("is not a grant"),
                "{word}: {}",
                refused(word)
            );
        }
        let long = format!("every:{}1", "1".repeat(super::VALUE_MAX));
        assert!(refused(&long).starts_with("every: its value"));
    }

    /// A gate's policy belongs to the admin's grant, not to a manifest, and a
    /// point needs both its sides.
    #[test]
    fn a_hook_names_its_point_and_not_its_policy() {
        ok("hook:before:change.offered");
        for word in [
            "hook:before:change.offered=hold",
            "hook:after",
            "hook::change.offered",
            "hook:after:",
        ] {
            assert!(
                refused(word).starts_with("is not a grant"),
                "{word}: {}",
                refused(word)
            );
        }
    }

    /// The two host additions, which the standard omits and the registry
    /// depends on: without them a skills-only plugin asks nothing the host
    /// knows, and a view of its own cannot be asked for at all.
    #[test]
    fn the_host_adds_its_own_names() {
        ok("skill:course");
        ok("skill:levels");
        ok("view:host");
        for word in ["skills:course", "views:host"] {
            assert!(refused(word).starts_with("is not a grant"), "{word}");
        }
    }

    fn refused_for(word: &str, field: &str) -> String {
        let why = refused(word);
        assert!(why.starts_with(&format!("{field}: ")), "{word}: {why}");
        why
    }

    /// Floating 5.5: the names are a closed list of four, and a near miss
    /// such as `live:cycles` is refused naming the field.
    #[test]
    fn live_names_are_the_closed_list() {
        for word in [
            "live:status",
            "live:running",
            "live:analytics",
            "live:plugins",
        ] {
            ok(word);
        }
        for word in [
            "live:cycles",
            "live:Status",
            "live:status.json",
            "live:queue",
        ] {
            refused_for(word, "live");
        }
    }

    /// Floating 1.6: the period runs from 1m to 720h.
    #[test]
    fn every_runs_from_1m_to_720h() {
        for word in [
            "every:1m",
            "every:59m",
            "every:90m",
            "every:1h",
            "every:720h",
        ] {
            ok(word);
        }
        assert!(refused_for("every:0m", "every").contains("at least 1m"));
        assert!(refused_for("every:0h", "every").contains("at least 1m"));
        assert!(refused_for("every:721h", "every").contains("at most 720h"));
        assert!(refused_for("every:43201m", "every").contains("at most 720h"));
        let huge = format!("every:{}h", "9".repeat(40));
        assert!(refused_for(&huge, "every").contains("at most 720h"));
    }

    /// Floating 1.6: the unit is m or h, and a bare number is refused with
    /// the word it meant.
    #[test]
    fn every_takes_minutes_or_hours() {
        assert!(refused_for("every:30s", "every").contains("m or h"));
        assert!(refused_for("every:1d", "every").contains("m or h"));
        assert!(refused_for("every:6", "every").contains("every:6h"));
        assert!(refused_for("every:m", "every").contains("every:5m"));
        assert!(refused_for("every:-1m", "every").contains("every:5m"));
    }

    /// Floating 1.6: one schedule has one spelling, its largest whole unit.
    #[test]
    fn every_is_written_in_its_largest_whole_unit() {
        assert!(refused_for("every:60m", "every").contains("every:1h"));
        assert!(refused_for("every:120m", "every").contains("every:2h"));
        assert!(refused_for("every:05m", "every").contains("every:5m"));
        assert!(refused_for("every:01h", "every").contains("every:1h"));
        ok("every:90m");
        ok("every:2h");
    }

    /// Floating 1.6: days are `daily`, or a list of `mon` to `sun` and
    /// forward ranges of them, each day named once.
    #[test]
    fn clock_days_are_daily_or_a_list_of_mon_to_sun() {
        for word in [
            "clock:daily@06:00",
            "clock:mon@06:00",
            "clock:mon-fri@06:00",
            "clock:mon,wed,fri@06:00",
            "clock:mon-wed,sat-sun@06:00",
        ] {
            ok(word);
        }
        for word in [
            "clock:tue-mon@06:00",
            "clock:mon-mon@06:00",
            "clock:monday@06:00",
            "clock:daily,mon@06:00",
            "clock:mon,mon@06:00",
            "clock:mon-fri,wed@06:00",
            "clock:mon,@06:00",
            "clock:@06:00",
            "clock:Mon@06:00",
        ] {
            refused_for(word, "clock");
        }
    }

    /// Floating 1.6: times are 24-hour `HH:MM` from 00:00 to 23:59, with no
    /// seconds, each named once.
    #[test]
    fn clock_times_are_hh_mm_from_00_00_to_23_59() {
        ok("clock:daily@00:00");
        ok("clock:daily@23:59");
        ok("clock:daily@06:00,18:00");
        for word in [
            "clock:daily@24:00",
            "clock:daily@12:60",
            "clock:daily@6:00",
            "clock:daily@06:00:00",
            "clock:daily@0600",
            "clock:daily@06:00,06:00",
            "clock:daily@06:00,",
            "clock:daily@",
            "clock:daily",
            "clock:06:00",
        ] {
            refused_for(word, "clock");
        }
    }

    /// The typed reading the manifest's laws count with.
    #[test]
    fn a_schedule_word_reads_as_its_schedule() {
        assert_eq!(schedule("every:90m"), Some(Schedule::Every(90)));
        assert_eq!(schedule("every:2h"), Some(Schedule::Every(120)));
        assert_eq!(
            schedule("clock:mon-wed,sun@18:00,06:30"),
            Some(Schedule::Clock {
                days: 0b100_0111,
                times: vec![1080, 390]
            })
        );
        assert_eq!(schedule("every:60m"), None);
        assert_eq!(schedule("product"), None);
        assert!(is_model_budget("model:1000"));
        assert!(!is_model_budget("model:images"));
        assert!(!is_model_budget("product"));
    }
}
