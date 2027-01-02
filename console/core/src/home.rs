//! The layout of a tehas home, `$TEHAS_HOME`: what is under `state/`,
//! `live/` and `run/`, and the two folders of the read interface. This is the one place that writes it. Home only hands
//! out paths: it reads no file, makes none and locks none.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// `state/cycles` relative to the home, for a message that names the
/// directory.
pub const CYCLES: &str = "state/cycles";

/// A tehas home, the directory that `TEHAS_HOME` names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Home {
    root: PathBuf,
}

/// A file or directory of a fixed name under `state/`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// The ids of the accounts the lists name.
    AccountIds,
    /// The analytics program's database.
    AnalyticsDb,
    /// Held while a program opens the analytics database.
    AnalyticsLock,
    /// The events the analytics program has not written yet, a file each.
    AnalyticsSpool,
    /// What says an issue was told what it wants to start, `<issue>.said`
    /// each.
    Approval,
    /// The store's backups.
    Backups,
    /// The login of the app the factory acts as.
    BotLogin,
    /// What the last poll logged of the branch check.
    BranchCheck,
    /// The commit the branch check was last read red on.
    BranchRed,
    /// The last result of `tehas check-product`.
    CheckProduct,
    /// What the cleaner said last of the folders that it kept, `clean-kept.json`.
    CleanKept,
    /// Held while `tehas clean` runs.
    CleanLock,
    /// The factory's code index, `index/`.
    CodeIndex,
    /// The tip the indexer last failed on.
    CodeIndexFailed,
    /// Held while the indexer runs.
    CodeIndexLock,
    /// The exit status the last run of the indexer left.
    CodeIndexRc,
    /// The commit and indexer image the code index was made from.
    CodeIndexState,
    /// When an update to a release in which a comment approves no start last
    /// found that one could before (Unix seconds), or `none` where the load
    /// said that none could (console/ops/src/update/carry.rs).
    CommentsEnded,
    /// The ask a poll is started on.
    DispatchAgain,
    /// Held while a poll reads.
    DispatchLock,
    /// Held while a person's `journal-settle` runs.
    ByHandLock,
    /// The start of the lock's hold a hanging poll was last said for.
    DispatchStuck,
    /// When the poll that holds the lock took it.
    DispatchTaken,
    /// Held while one start makes the egress proxy.
    EgressLock,
    /// The mark of a host's first install.
    FirstInstall,
    /// The gate's kept book: the issues a gate holds for want of an
    /// answer, `plugin` and `text` beside each (`plugin::gate`).
    GateHeld,
    /// The recent failures of GitHub calls.
    AdapterFailures,
    /// The log of the writes made to GitHub.
    AdapterWrites,
    /// The messages `tehas host-message` keeps.
    HostMessages,
    /// The open actions of the journal the last poll said it waits for.
    JournalWaits,
    /// The pins of the state labels to their node ids.
    LabelPins,
    /// The budgets, health states and failed calls of the code host's
    /// ledger (`ledger::FileLedger`).
    Ledger,
    /// Held while the ledger is written.
    LedgerLock,
    /// The containers that the last poll could not end (`left_containers`).
    LeftContainers,
    /// The limit `tehas limit` sets.
    Limit,
    /// Held while a command reads and writes the limit.
    LimitLock,
    /// Held while the MCP server's checkout is fetched.
    McpFetchLock,
    /// The flag `tehas pause` sets.
    Pause,
    /// Written once by `tehas update` beside a pause it carried from the
    /// old control issue (src/update/carry.rs).
    PauseCarried,
    /// The mark an upstream setup leaves when no adapter host answered and
    /// the project id could not be put on record: the first start of the
    /// poll with an answering host records it and takes the mark away.
    PinOwed,
    /// The day of model tokens per plugin, kept by core
    /// (`plugin::day::DayBook`).
    PluginDay,
    /// Held while the day book is written.
    PluginDayLock,
    /// The files of the plugins' tickets, kept for the cycles given them.
    PluginFiles,
    /// The removed plugins whose kept files the operator has not deleted yet.
    PluginForget,
    /// Why the containers' `gh` is not tehas-forge, by the last start.
    ContainerGh,
    /// The writes dev sessions sent on a person's own token.
    PersonWrites,
    /// When the platform was last fetched.
    PlatformFetch,
    /// The newest release, as last fetched.
    PlatformNewest,
    /// Held while the store publishes the live views.
    PublishLock,
    /// The record of a sandbox that cannot push.
    PushFault,
    /// The tree and the log of the push probe that runs now.
    PushProbe,
    /// Held while a push probe runs.
    PushProbeLock,
    /// The exit status of the last push probe the poll started, until a poll
    /// has said it.
    PushProbeRc,
    /// What the keeper of the read interface's access log last said of it.
    ReadKeeper,
    /// The files that the read server's mask was made from, each with the time of
    /// its last change then.
    ReadMasked,
    /// The local records of starts a read-only host made.
    ReadOnly,
    /// The writes a read-only host did not make.
    ReadOnlyLog,
    /// The ledger of the refinements of issues.
    Refined,
    /// Why the refreshes are held, as the last poll told it.
    RefreshHeld,
    /// The requests for a refresh of a branch, `<issue>.json` each.
    Refreshes,
    /// The releases the host has run.
    ReleaseHistory,
    /// The pi-rukas commit of the sandbox image, as last read.
    RukasImage,
    /// The pi-rukas commit last asked of upstream.
    RukasTarget,
    /// The record of the starts.
    Starts,
    /// The state store.
    StoreDb,
    /// Up to where the dispatcher has read the titles of the changed issues.
    TitlesRead,
    /// The hold that stops an update.
    UpdateHold,
    /// How long each tree of an issue has stood (`tree_ages`), written by the poll.
    TreeAges,
    /// Held while `tehas update` runs.
    UpdateLock,
    /// The follow-ups of an update not yet done.
    UpdatePending,
    /// The cleaner's record of its last upkeep.
    Upkeep,
    /// The signed vetted list a host before 2.3 accepted, its bytes as the
    /// signing repository released them. Read, never written: a host that
    /// goes back finds it as it left it.
    OlderVettedList,
    /// The signed vetted list the host accepted at its last `tehas update`,
    /// its bytes as the signing repository released them.
    VettedList,
    /// The Sigstore bundle that signs the accepted list.
    VettedBundle,
    /// A list a run fetched and has not accepted yet: it stands here until
    /// the checks pass, and a candidate that fails one is discarded from
    /// here.
    VettedListStaging,
    /// The bundle of that candidate.
    VettedBundleStaging,
}

impl State {
    /// The path relative to the home, for the consts that pin it.
    pub const fn relative(self) -> &'static str {
        match self {
            State::AccountIds => "state/account-ids",
            State::AnalyticsDb => "state/analytics.db",
            State::AnalyticsLock => "state/analytics.db.lock",
            State::AnalyticsSpool => "state/analytics.db.spool",
            State::Approval => "state/approval",
            State::Backups => "state/backup",
            State::BotLogin => "state/github/login",
            State::BranchCheck => "state/branch-check",
            State::BranchRed => "state/branch-red.json",
            State::CheckProduct => "state/check-product.json",
            State::CleanKept => "state/clean-kept.json",
            State::CleanLock => "state/clean.lock",
            State::CodeIndex => "state/index",
            State::CodeIndexFailed => "state/index.failed",
            State::CodeIndexLock => "state/index.lock",
            State::CodeIndexRc => "state/index.rc",
            State::CodeIndexState => "state/index.json",
            State::CommentsEnded => "state/approval-comments",
            State::DispatchAgain => "state/dispatch.again",
            State::DispatchLock => "state/dispatch.lock",
            State::ByHandLock => "state/by-hand.lock",
            State::DispatchStuck => "state/dispatch.stuck",
            State::DispatchTaken => "state/dispatch.taken",
            State::EgressLock => "state/egress.lock",
            State::FirstInstall => "state/first-install",
            State::GateHeld => "state/gate-held.json",
            State::AdapterFailures => "state/adapter-failures",
            State::AdapterWrites => "state/adapter-writes.log",
            State::HostMessages => "state/host-messages.json",
            State::JournalWaits => "state/journal-waits",
            State::LabelPins => "state/labels",
            State::Ledger => "state/ledger.json",
            State::LedgerLock => "state/ledger.lock",
            State::LeftContainers => "state/left-containers.json",
            State::Limit => "state/limit.json",
            State::LimitLock => "state/limit.lock",
            State::McpFetchLock => "state/mcp-fetch.lock",
            State::Pause => "state/pause.json",
            State::PauseCarried => "state/pause-carried",
            State::PinOwed => "state/project-pin-owed",
            State::PluginDay => "state/plugin-day.json",
            State::PluginDayLock => "state/plugin-day.lock",
            State::PluginFiles => "state/plugin-files",
            State::PluginForget => "state/plugin-forget",
            State::ContainerGh => "state/container-gh.json",
            State::PersonWrites => "state/person-writes.log",
            State::PlatformFetch => "state/platform-fetch",
            State::PlatformNewest => "state/platform-newest",
            State::PublishLock => "state/publish.lock",
            State::PushFault => "state/push-fault.json",
            State::PushProbe => "state/push-probe",
            State::PushProbeLock => "state/push-probe.lock",
            State::PushProbeRc => "state/push-probe.rc",
            State::ReadKeeper => "state/read-keeper.json",
            State::ReadMasked => "state/read-masked.json",
            State::ReadOnly => "state/read-only",
            State::ReadOnlyLog => "state/read-only.log",
            State::Refined => "state/refined.jsonl",
            State::RefreshHeld => "state/refresh/.held",
            State::Refreshes => "state/refresh",
            State::ReleaseHistory => "state/release-history",
            State::RukasImage => "state/rukas-image",
            State::RukasTarget => "state/rukas-target",
            State::Starts => "state/starts.json",
            State::StoreDb => "state/tehas.db",
            State::TitlesRead => "state/titles-read",
            State::UpdateHold => "state/update-hold",
            State::TreeAges => "state/tree-ages.json",
            State::UpdateLock => "state/update.lock",
            State::UpdatePending => "state/update-pending",
            State::Upkeep => "state/upkeep.json",
            State::OlderVettedList => "state/vetted/plugins.json",
            State::VettedList => "state/vetted/plugins-v2.json",
            State::VettedBundle => "state/vetted/plugins-v2.json.sig",
            State::VettedListStaging => "state/vetted/plugins-v2.json.new",
            State::VettedBundleStaging => "state/vetted/plugins-v2.json.sig.new",
        }
    }
}

/// A directory of a GitHub App token under `state/`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenDir {
    /// The app's own token, which goes to no container.
    App,
    /// A cycle's token, narrowed to the product repository.
    Cycle,
    /// The token of a planning turn and of a session.
    Session,
    /// The token the host's supervisor lends its own calls for a cycle, a
    /// planning turn and a session: the token of their containers with
    /// the reads of actions, checks and statuses beside it. Its folder is
    /// mounted in no container and no other ask is answered from it.
    Lend,
    /// The plugin gate's reads token. Its own folder since the gate's
    /// reads ask took the place of the old `--access` ask: a kept token
    /// of that ask, made for access questions with Metadata read, sits
    /// in `state/adapter-access` and can never answer the reads ask
    /// (tehas-app/tehas-factory#5226).
    Access,
    /// The token of the update's read of tehas's releases, with the
    /// installation and login of the release repository's owner beside it.
    Release,
    /// The tokens callers give their sessions, a directory for each login
    /// ([`Home::login_token_dir`]). Not the app's: a person's.
    Logins,
    /// The factory's own git signs its clone, fetch and read of origin
    /// with the token kept here: reads, nothing written
    /// (tehas-app/tehas-factory#5560). A TokenDir so the sweeps of setup
    /// reach it: a kept token of another App or repository is stale.
    GitRead,
    /// The token the factory's git pushes with: contents write, kept
    /// apart from the read token (tehas-app/tehas-factory#5560).
    GitPush,
}

impl TokenDir {
    pub const ALL: [TokenDir; 9] = [
        TokenDir::App,
        TokenDir::Cycle,
        TokenDir::Session,
        TokenDir::Lend,
        TokenDir::Access,
        TokenDir::Release,
        TokenDir::Logins,
        TokenDir::GitRead,
        TokenDir::GitPush,
    ];

    /// The path relative to the home, for the consts and tests that pin it.
    pub const fn relative(self) -> &'static str {
        match self {
            TokenDir::App => "state/github",
            TokenDir::Cycle => "state/adapter-cycle",
            TokenDir::Session => "state/adapter-session",
            TokenDir::Lend => "state/adapter-lend",
            TokenDir::Access => "state/adapter-read",
            TokenDir::Release => "state/adapter-release",
            TokenDir::Logins => "state/adapter-logins",
            TokenDir::GitRead => "state/git-read",
            TokenDir::GitPush => "state/git-push",
        }
    }
}

/// A view the factory publishes under `live/`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Live {
    /// What waits for a start, and why.
    Demand,
    /// The disk the factory uses.
    Disk,
    /// The dispatcher's last decision.
    Dispatch,
    /// The ten last ends of cycles.
    Endings,
    /// The epics and their issues.
    Epics,
    /// The checks of the host's health.
    Health,
    /// The platform's release, as last fetched.
    Platform,
    /// The plugins granted a menu, and their views.
    Plugins,
    /// The previews and the disk they use.
    Previews,
    /// The pi-rukas the sandbox runs, and upstream.
    Rukas,
    /// The cycles running now.
    Running,
    /// The queue and the cycles of the product.
    Status,
}

impl Live {
    /// The file's name in `live/`, for a writer that joins it to the directory.
    pub const fn name(self) -> &'static str {
        match self {
            Live::Demand => "demand.json",
            Live::Disk => "disk.json",
            Live::Dispatch => "dispatch.json",
            Live::Endings => "endings.json",
            Live::Epics => "epics.json",
            Live::Health => "health.json",
            Live::Platform => "platform.json",
            Live::Plugins => "plugins.json",
            Live::Previews => "previews.json",
            Live::Rukas => "rukas.json",
            Live::Running => "running.json",
            Live::Status => "status.json",
        }
    }
}

/// A socket's directory under `run/`, one for each socket.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Socket {
    /// Where `tehas-mcp-fetch.socket` listens: a connection asks for a fetch
    /// of the MCP server's checkout.
    McpFetch,
    /// Where `tehas-read front` listens for the read server's connections
    /// (`crate::read_front`). It holds that socket alone.
    ReadFront,
}

impl Socket {
    const fn relative(self) -> &'static str {
        match self {
            Socket::McpFetch => "run/mcp-fetch",
            Socket::ReadFront => "run/read-front",
        }
    }
}

impl Home {
    pub fn new(root: impl Into<PathBuf>) -> Home {
        Home { root: root.into() }
    }

    /// A home whose paths join as `format!("{home}/state/...")` does: an
    /// empty home still names `/state/...`, not a path under the cwd.
    pub fn of_text(home: &str) -> Home {
        Home::new(format!("{home}/"))
    }

    /// TEHAS_HOME as `var_os` reads it; None when unset or empty.
    pub fn from_env() -> Option<Home> {
        from_var(std::env::var_os("TEHAS_HOME"))
    }

    /// The home of a command that loads no settings: TEHAS_HOME, else `tehas`
    /// under HOME, as a login that never sourced the host's environment has
    /// it. None when neither is set.
    pub fn of_host() -> Option<Home> {
        of_vars(std::env::var_os("TEHAS_HOME"), std::env::var_os("HOME"))
    }

    /// The home itself, for what is not part of this layout.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// `logs/dispatch.log`: the factory's log, where the dispatcher, each
    /// cycle and `tehas stop` write their lines and their events.
    pub fn factory_log(&self) -> PathBuf {
        self.root.join("logs").join("dispatch.log")
    }

    /// `state/`, for code that makes, mounts or sweeps the directory. A name
    /// in it is a `State`.
    pub fn state_dir(&self) -> PathBuf {
        self.root.join("state")
    }

    pub fn state(&self, s: State) -> PathBuf {
        self.root.join(s.relative())
    }

    /// `state/cycles`, where a cycle's notes are.
    pub fn cycles_dir(&self) -> PathBuf {
        self.root.join(CYCLES)
    }

    /// `state/cycles/<issue>.<note>`, the note named by
    /// `crate::cycle_notes::Note`.
    pub fn cycle_note(&self, issue: impl Into<i128>, note: impl AsRef<str>) -> PathBuf {
        let issue = issue.into();
        let note = note.as_ref();
        self.cycles_dir().join(format!("{issue}.{note}"))
    }

    /// `state/plan-<issue>.json<end>`, with `end` such as `""` or `".out"`.
    pub fn plan_file(&self, issue: u64, end: &str) -> PathBuf {
        self.state_dir().join(format!("plan-{issue}.json{end}"))
    }

    /// `state/plan-start`, where the records of the plans' starts are.
    pub fn plan_starts(&self) -> PathBuf {
        self.state_dir().join("plan-start")
    }

    /// `state/plan-start/<issue>.json`, the record of a plan's start.
    pub fn plan_start(&self, issue: u64) -> PathBuf {
        self.plan_starts().join(format!("{issue}.json"))
    }

    /// `state/refresh/<issue>.json`, the request for a refresh of an issue's
    /// branch.
    pub fn refresh_request(&self, issue: u64) -> PathBuf {
        self.state(State::Refreshes).join(format!("{issue}.json"))
    }

    /// `state/refresh/<issue>.said`, what says an issue's hold was told.
    pub fn refresh_said(&self, issue: u64) -> PathBuf {
        self.state(State::Refreshes).join(format!("{issue}.said"))
    }

    /// `state/approval/<issue>.said`: the key of what the issue was told it
    /// wants to start.
    pub fn approval_said(&self, issue: u64) -> PathBuf {
        self.state(State::Approval).join(format!("{issue}.said"))
    }

    /// `state/approval/<issue>.refine`: there once the issue was told what
    /// `tehas:refine` does.
    pub fn refine_said(&self, issue: u64) -> PathBuf {
        self.state(State::Approval).join(format!("{issue}.refine"))
    }

    /// `state/dev/<name>.lock`, what `tehas dev` holds for a clone's session.
    pub fn dev_lock(&self, name: &str) -> PathBuf {
        self.state_dir().join("dev").join(format!("{name}.lock"))
    }

    pub fn token_dir(&self, t: TokenDir) -> PathBuf {
        self.root.join(t.relative())
    }

    /// `state/adapter-logins/<login>`, the token directory of one caller's
    /// login, as the caller of it has folded and checked the login.
    pub fn login_token_dir(&self, login: &str) -> PathBuf {
        self.token_dir(TokenDir::Logins).join(login)
    }

    /// `live/`, the views the factory publishes, for the mount and the MCP
    /// server's `live:`.
    pub fn live_dir(&self) -> PathBuf {
        self.root.join("live")
    }

    pub fn live(&self, l: Live) -> PathBuf {
        self.live_dir().join(l.name())
    }

    /// `live/console-<issue>.txt`, a cycle's console.
    pub fn live_console(&self, issue: u64) -> PathBuf {
        self.live_dir().join(format!("console-{issue}.txt"))
    }

    /// `live/console-<issue>.txt.now`, what the cycle's console shows now.
    pub fn live_console_now(&self, issue: u64) -> PathBuf {
        self.live_dir().join(format!("console-{issue}.txt.now"))
    }

    /// The host side of a socket's directory. The container side is the
    /// mount's, not the home's.
    pub fn socket_dir(&self, s: Socket) -> PathBuf {
        self.root.join(s.relative())
    }

    /// `read/`, the keys and the certificate of the read interface. Its
    /// files are `crate::read_folder`'s.
    pub fn read_dir(&self) -> PathBuf {
        self.root.join("read")
    }

    /// `read-log/`, the kept log of the read interface, which no container
    /// is given.
    pub fn read_log_dir(&self) -> PathBuf {
        self.root.join("read-log")
    }

    /// `run/`, where the cycles' copies of the code are made today, as
    /// `<kind>-<issue>-<pid>`.
    pub fn code_copies(&self) -> PathBuf {
        self.root.join("run")
    }
}

fn of_vars(tehas: Option<OsString>, user: Option<OsString>) -> Option<Home> {
    from_var(tehas).or_else(|| from_var(user).map(|h| Home::new(h.root().join("tehas"))))
}

fn from_var(v: Option<OsString>) -> Option<Home> {
    v.filter(|v| !v.is_empty()).map(Home::new)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn h() -> Home {
        Home::new("/h")
    }

    fn at(p: PathBuf) -> String {
        p.display().to_string()
    }

    #[test]
    fn the_home_is_its_root() {
        assert_eq!(h().root(), Path::new("/h"));
        assert_eq!(at(h().state_dir()), "/h/state");
        assert_eq!(at(Home::new("").state_dir()), "state");
        assert_eq!(at(h().live_dir()), "/h/live");
        assert_eq!(at(h().read_dir()), "/h/read");
        assert_eq!(at(h().read_log_dir()), "/h/read-log");
    }

    #[test]
    fn a_home_of_text_joins_as_text() {
        assert_eq!(at(Home::of_text("").state_dir()), "/state");
        assert_eq!(
            at(Home::of_text("").live(Live::Running)),
            "/live/running.json"
        );
        assert_eq!(
            at(Home::of_text("/h").state(State::Limit)),
            "/h/state/limit.json"
        );
        assert_eq!(at(Home::of_text("/h/").state_dir()), "/h//state");
        assert_eq!(
            at(Home::of_text("/h").cycle_note(9, "cid")),
            "/h/state/cycles/9.cid"
        );
    }

    #[test]
    fn an_unset_or_empty_variable_is_no_home() {
        assert_eq!(from_var(None), None);
        assert_eq!(from_var(Some(OsString::new())), None);
        assert_eq!(from_var(Some("/h".into())), Some(h()));
    }

    #[test]
    fn a_host_with_no_tehas_home_has_it_under_the_users() {
        let some = |v: &str| Some(OsString::from(v));
        assert_eq!(of_vars(some("/h"), some("/u")), Some(h()));
        for unset in [None, some("")] {
            let of = of_vars(unset.clone(), some("/u"));
            assert_eq!(of, Some(Home::new("/u/tehas")));
            assert_eq!(of_vars(unset, some("")), None);
        }
    }

    #[test]
    fn each_state_name_is_its_file() {
        let cases = [
            (State::AccountIds, "/h/state/account-ids"),
            (State::AnalyticsDb, "/h/state/analytics.db"),
            (State::AnalyticsLock, "/h/state/analytics.db.lock"),
            (State::AnalyticsSpool, "/h/state/analytics.db.spool"),
            (State::Approval, "/h/state/approval"),
            (State::Backups, "/h/state/backup"),
            (State::BotLogin, "/h/state/github/login"),
            (State::BranchCheck, "/h/state/branch-check"),
            (State::BranchRed, "/h/state/branch-red.json"),
            (State::CheckProduct, "/h/state/check-product.json"),
            (State::CleanKept, "/h/state/clean-kept.json"),
            (State::CleanLock, "/h/state/clean.lock"),
            (State::CodeIndex, "/h/state/index"),
            (State::CodeIndexFailed, "/h/state/index.failed"),
            (State::CodeIndexLock, "/h/state/index.lock"),
            (State::CodeIndexRc, "/h/state/index.rc"),
            (State::CodeIndexState, "/h/state/index.json"),
            (State::CommentsEnded, "/h/state/approval-comments"),
            (State::DispatchAgain, "/h/state/dispatch.again"),
            (State::DispatchLock, "/h/state/dispatch.lock"),
            (State::ByHandLock, "/h/state/by-hand.lock"),
            (State::DispatchStuck, "/h/state/dispatch.stuck"),
            (State::DispatchTaken, "/h/state/dispatch.taken"),
            (State::EgressLock, "/h/state/egress.lock"),
            (State::FirstInstall, "/h/state/first-install"),
            (State::GateHeld, "/h/state/gate-held.json"),
            (State::AdapterFailures, "/h/state/adapter-failures"),
            (State::AdapterWrites, "/h/state/adapter-writes.log"),
            (State::HostMessages, "/h/state/host-messages.json"),
            (State::JournalWaits, "/h/state/journal-waits"),
            (State::LabelPins, "/h/state/labels"),
            (State::Ledger, "/h/state/ledger.json"),
            (State::LedgerLock, "/h/state/ledger.lock"),
            (State::LeftContainers, "/h/state/left-containers.json"),
            (State::Limit, "/h/state/limit.json"),
            (State::LimitLock, "/h/state/limit.lock"),
            (State::McpFetchLock, "/h/state/mcp-fetch.lock"),
            (State::Pause, "/h/state/pause.json"),
            (State::PluginDay, "/h/state/plugin-day.json"),
            (State::PluginDayLock, "/h/state/plugin-day.lock"),
            (State::PluginFiles, "/h/state/plugin-files"),
            (State::PluginForget, "/h/state/plugin-forget"),
            (State::ContainerGh, "/h/state/container-gh.json"),
            (State::PersonWrites, "/h/state/person-writes.log"),
            (State::PlatformFetch, "/h/state/platform-fetch"),
            (State::PlatformNewest, "/h/state/platform-newest"),
            (State::PublishLock, "/h/state/publish.lock"),
            (State::PushFault, "/h/state/push-fault.json"),
            (State::PushProbe, "/h/state/push-probe"),
            (State::PushProbeLock, "/h/state/push-probe.lock"),
            (State::PushProbeRc, "/h/state/push-probe.rc"),
            (State::ReadOnly, "/h/state/read-only"),
            (State::ReadKeeper, "/h/state/read-keeper.json"),
            (State::ReadMasked, "/h/state/read-masked.json"),
            (State::ReadOnlyLog, "/h/state/read-only.log"),
            (State::Refined, "/h/state/refined.jsonl"),
            (State::RefreshHeld, "/h/state/refresh/.held"),
            (State::Refreshes, "/h/state/refresh"),
            (State::ReleaseHistory, "/h/state/release-history"),
            (State::RukasImage, "/h/state/rukas-image"),
            (State::RukasTarget, "/h/state/rukas-target"),
            (State::Starts, "/h/state/starts.json"),
            (State::StoreDb, "/h/state/tehas.db"),
            (State::TitlesRead, "/h/state/titles-read"),
            (State::UpdateHold, "/h/state/update-hold"),
            (State::TreeAges, "/h/state/tree-ages.json"),
            (State::UpdateLock, "/h/state/update.lock"),
            (State::UpdatePending, "/h/state/update-pending"),
            (State::Upkeep, "/h/state/upkeep.json"),
            (State::OlderVettedList, "/h/state/vetted/plugins.json"),
            (State::VettedList, "/h/state/vetted/plugins-v2.json"),
            (State::VettedBundle, "/h/state/vetted/plugins-v2.json.sig"),
            (
                State::VettedListStaging,
                "/h/state/vetted/plugins-v2.json.new",
            ),
            (
                State::VettedBundleStaging,
                "/h/state/vetted/plugins-v2.json.sig.new",
            ),
        ];
        for (s, want) in cases {
            assert_eq!(at(h().state(s)), want, "{s:?}");
        }
    }

    #[test]
    fn a_cycle_note_is_beside_its_number() {
        assert_eq!(at(h().cycles_dir()), "/h/state/cycles");
        assert_eq!(at(h().cycle_note(7, "lock")), "/h/state/cycles/7.lock");
        assert_eq!(
            at(h().cycle_note(7, "end-failed.json")),
            "/h/state/cycles/7.end-failed.json"
        );
        assert_eq!(
            at(h().cycle_note(-1_i64, "lock")),
            "/h/state/cycles/-1.lock"
        );
    }

    #[test]
    fn a_plan_file_is_named_for_its_issue() {
        assert_eq!(at(h().plan_file(7, "")), "/h/state/plan-7.json");
        assert_eq!(at(h().plan_file(7, ".out")), "/h/state/plan-7.json.out");
        assert_eq!(at(h().plan_starts()), "/h/state/plan-start");
        assert_eq!(at(h().plan_start(7)), "/h/state/plan-start/7.json");
        assert_eq!(at(h().refresh_request(7)), "/h/state/refresh/7.json");
        assert_eq!(at(h().refresh_said(7)), "/h/state/refresh/7.said");
        assert_eq!(at(h().approval_said(7)), "/h/state/approval/7.said");
        assert_eq!(at(h().refine_said(7)), "/h/state/approval/7.refine");
    }

    #[test]
    fn each_live_view_is_its_file() {
        let cases = [
            (Live::Demand, "/h/live/demand.json"),
            (Live::Disk, "/h/live/disk.json"),
            (Live::Dispatch, "/h/live/dispatch.json"),
            (Live::Endings, "/h/live/endings.json"),
            (Live::Epics, "/h/live/epics.json"),
            (Live::Health, "/h/live/health.json"),
            (Live::Platform, "/h/live/platform.json"),
            (Live::Plugins, "/h/live/plugins.json"),
            (Live::Previews, "/h/live/previews.json"),
            (Live::Rukas, "/h/live/rukas.json"),
            (Live::Running, "/h/live/running.json"),
            (Live::Status, "/h/live/status.json"),
        ];
        for (l, want) in cases {
            assert_eq!(at(h().live(l)), want, "{l:?}");
        }
    }

    #[test]
    fn a_dev_lock_is_named_for_its_clone() {
        assert_eq!(at(h().dev_lock("frank")), "/h/state/dev/frank.lock");
    }

    #[test]
    fn a_console_is_named_for_its_issue() {
        assert_eq!(at(h().live_console(5)), "/h/live/console-5.txt");
        assert_eq!(at(h().live_console_now(5)), "/h/live/console-5.txt.now");
    }

    #[test]
    fn each_socket_has_its_directory() {
        assert_eq!(at(h().socket_dir(Socket::McpFetch)), "/h/run/mcp-fetch");
        assert_eq!(at(h().socket_dir(Socket::ReadFront)), "/h/run/read-front");
        assert_eq!(at(h().code_copies()), "/h/run");
    }

    #[test]
    fn each_token_dir_is_its_directory() {
        let cases = [
            (TokenDir::App, "/h/state/github"),
            (TokenDir::Cycle, "/h/state/adapter-cycle"),
            (TokenDir::Session, "/h/state/adapter-session"),
            (TokenDir::Lend, "/h/state/adapter-lend"),
            (TokenDir::Access, "/h/state/adapter-read"),
            (TokenDir::Release, "/h/state/adapter-release"),
            (TokenDir::Logins, "/h/state/adapter-logins"),
            (TokenDir::GitRead, "/h/state/git-read"),
            (TokenDir::GitPush, "/h/state/git-push"),
        ];
        for (t, want) in cases {
            assert_eq!(at(h().token_dir(t)), want, "{t:?}");
        }
        assert_eq!(
            TokenDir::ALL.map(|t| t.relative()),
            [
                "state/github",
                "state/adapter-cycle",
                "state/adapter-session",
                "state/adapter-lend",
                "state/adapter-read",
                "state/adapter-release",
                "state/adapter-logins",
                "state/git-read",
                "state/git-push"
            ]
        );
        assert_eq!(
            at(h().login_token_dir("alice")),
            "/h/state/adapter-logins/alice"
        );
    }
}
