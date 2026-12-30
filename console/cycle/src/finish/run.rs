//! The run: what the kept workspace holds, the rebase of its branch in a
//! repository of the run's own, the push of a new branch, and the draft pull
//! request.
//!
//! The rules, in the order they stop a run:
//!
//! 1. the workspace is there and is a repository, whose `.git` names no other folder
//!    ([`super::store`]), and holds the issue's branch;
//! 2. the remote holds the default branch, and the commit the workspace stood at
//!    has room beside it;
//! 3. nothing of the workspace is uncommitted, because nobody has checked work
//!    that was never committed, and the branch has a commit over the default one;
//! 4. the name the work would be pushed to is not on the remote, and the issue
//!    has no open pull request of the factory's own;
//! 5. every commit of the branch has room, and it brings no new file kept with
//!    git-lfs;
//! 6. no merge on the branch holds anything but what git makes of its parents, for
//!    a rebase leaves merges out; and the rebase of the branch's commits onto the
//!    remote's default branch is clean and leaves a commit;
//! 7. the push of the new name is accepted, and GitHub answers for the draft.
//!
//! No git of the host runs in the workspace. A cycle's container wrote all of it, its
//! `.git/config` included, and git honours that file's programs (filters, a
//! signing program, a credential helper, an ssh command) and its remote URL in
//! every command run there. The run makes a repository of its own in its
//! scratch and takes the workspace's commits by `git fetch <workspace>/.git`: the
//! serving side of that fetch, `git upload-pack`, runs in a container that has the
//! workspace alone ([`super::sender`]), and without the image for it no
//! workspace is read. The working tree is read by a `status` of the
//! run's repository with the workspace as its work tree. The push goes to the
//! plan's remote, never to a URL the workspace names. The workspace is read and
//! never written, so the branch the cycle left stands where the cycle left it.
//!
//! The branch is laid out in the run's repository under the host's own config,
//! and with git's own merge ([`programs`]).
//!
//! What a branch comes to on the disk is counted before it is written, and a
//! rebase writes a file anew for each commit, so the run's folder has one
//! [`Limit`] for the whole run and each call that writes is watched against it.
//! It is what the workspace's objects take and 512 MiB for the fetch of them;
//! then half of the free disk for what the project gained; and from there what
//! the default branch holds and 512 MiB, for all that follows, with the copies of
//! git-lfs that were counted.

use super::cmd::{asked, dir_exists, missing, Done, Host, GROWN};
use super::lfs;
use super::look::{Look, Own};
use super::plan::{body, branch_shaped, title, Finished, Plan};
use super::scratch::Scratch;
use super::store;
use super::{programs, Ports};
use crate::host_git::{needs_memory, Call, Limit, Read, Room, MOST_ENTRIES};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use tehas_core::accounts::{folded, noreply};
use tehas_core::issue_pull::{issue_of_head, names_change};
use tehas_core::own_changes::{in_parts, Failed};
use tehas_core::sandbox::READER_MIB;
use tehas_ports::{
    Access, BlueprintNo, Body, Bound, Branch, ChangeFilter, ChangeStates, NewChange, Outcome, Sent,
    Unread, OPEN_PULLS_PAGES_MAX,
};

/// Where the run's repository keeps the workspace's refs: its branches under
/// `refs/kept/heads/` and its `HEAD` as `refs/kept/HEAD`.
const KEPT_HEADS: &str = "refs/kept/heads/";
const KEPT_HEAD: &str = "refs/kept/HEAD";

/// The most of the workspace's `info/exclude` the run copies.
const EXCLUDE_MAX: u64 = 1 << 16;

/// A step the run could not do: the rule's own sentence, which the issue is
/// told, and what the command said, which only the log keeps.
pub struct Why {
    pub(super) why: String,
    pub(super) said: String,
}

impl Why {
    pub(super) fn new(why: impl Into<String>) -> Why {
        Why {
            why: why.into(),
            said: String::new(),
        }
    }

    /// The command's first line, cut to 300 characters, kept apart from the
    /// rule: on a conflict it quotes a commit subject the cycle wrote. The rule
    /// takes only the words of `end_fault::words`, which say whether GitHub
    /// failed, and those of the run about a call that it ended at its time. A
    /// command that met its bound of memory stands before any rule: it answered
    /// nothing.
    pub(super) fn said(mut self, d: &Done) -> Why {
        if let Some(memory) = Why::of_memory(&d.err) {
            self.why = memory.why;
        } else if let Some(late) = d.late() {
            self.why = format!("{}: {late}", self.why);
        }
        if let Some(w) = d.said() {
            let words = tehas_core::end_fault::words(&w);
            if !words.is_empty() {
                self.why = format!("{} ({words})", self.why);
            }
            self.said = w.chars().take(300).collect();
        }
        self
    }

    /// The refusal of a call that met its bound of memory, if its words `err` say so.
    pub(super) fn of_memory(err: &str) -> Option<Why> {
        Some(Why::needs(&needs_memory(err)?))
    }

    /// The refusal of a branch that met the bound of memory which `met` names.
    fn needs(met: &str) -> Why {
        Why::by_hand(format!(
            "the branch needs more memory than a finish has: {met}"
        ))
    }

    /// The refusal of a branch that only a person can finish.
    pub(super) fn by_hand(why: impl std::fmt::Display) -> Why {
        Why::new(format!(
            "{why}. Take the branch \
             out by hand, as \"Taking work out of a kept workspace\" of the \
             troubleshooting page says, and open the pull request yourself. The \
             workspace stays"
        ))
    }

    /// A refusal after the push: the branch stands on the remote, and rule 4
    /// refuses every later run while it does, so the refusal names it and what
    /// clears it. The branch is not deleted: gh may have opened the pull request
    /// even when it said nothing the run could read, and a deleted head would
    /// close it.
    fn stands(mut self, pushed: &str) -> Why {
        self.why = format!(
            "{}; {pushed} was pushed and stands on the remote: open its pull request \
             by hand, or delete the branch before finish is asked again",
            self.why
        );
        self
    }

    /// The same of a push whose end nobody read.
    fn may_stand(mut self, pushed: &str) -> Why {
        self.why = format!(
            "{}; {pushed} may stand on the remote: look there, and open its pull request \
             by hand or delete the branch before finish is asked again",
            self.why
        );
        self
    }

    /// A refusal of a rule that needs no command's words.
    fn only(why: impl Into<String>) -> Why {
        Why::new(why)
    }
}

trait Say {
    fn let_say(self, why: &str) -> Result<String, Why>;
}

impl Say for Done {
    fn let_say(self, why: &str) -> Result<String, Why> {
        if !self.ok() {
            return Err(Why::new(why).said(&self));
        }
        Ok(self.out)
    }
}

/// A call of git that only reads the run's repository.
fn read(h: &mut dyn Host, repo: &Path, what: Read, args: &[&str]) -> Done {
    let words = [what.words(), args].concat();
    git(h, repo, &words, Call::Reads(what))
}

/// A call of git that may write into the run's folder, as every one that is no
/// [`Read`] does, under the one limit of that folder. The refusal of a call that
/// was ended because it came to more.
fn write(h: &mut dyn Host, repo: &Path, limit: &Limit, args: &[&str]) -> Result<Done, Why> {
    let done = git(h, repo, args, Call::Writes(limit));
    if done.status.is_none() && done.err.starts_with(GROWN) {
        let most = limit.most();
        return Err(Why::only(format!(
            "what git writes for the branch is more than a run has room for, {} files and folders or {} MiB in all. The workspace stays",
            most.entries,
            most.bytes >> 20
        )));
    }
    Ok(done)
}

/// `git -C <repo>` and then `args`: every git call of a run is asked of the run's
/// own repository. The words go through [`super::cmd::asked`], so hooks and
/// fsmonitor are pinned off on every one of them as well, and no filter or merge
/// driver of the host's config is started by an attribute ([`programs`]). A call
/// they cannot be kept out of is not made.
fn git(h: &mut dyn Host, repo: &Path, args: &[&str], call: Call) -> Done {
    let mut ask = |first: Vec<String>, args: &[&str], call: Call| {
        let mut all = first;
        all.extend(["-C".to_string(), repo.display().to_string()]);
        all.extend(args.iter().map(|s| s.to_string()));
        h.run("git", &asked(all), repo, call)
    };
    let names = |args: &[&str]| {
        let words = [Read::Names.words(), args].concat();
        ask(vec![], &words, Call::Reads(Read::Names))
    };
    let lfs = args.contains(&"status");
    let file = repo.with_file_name(if lfs { "programs-read" } else { "programs" });
    match programs::off(names, &file, lfs) {
        Ok(words) => ask(words, args, call),
        Err(why) => missing(&why),
    }
}

/// The run: everything the rules of this file decide, and the scratch it takes
/// back with it.
pub fn run(plan: &Plan, h: &mut dyn Host, ports: &mut Ports) -> Finished {
    if let Some(why) = cannot_tell_own(ports) {
        return Finished::refused(why);
    }
    let workspace = plan.workspace();
    if !dir_exists(&workspace) {
        return Finished::refused(format!("{} is not a directory", workspace.display()));
    }
    if let Some(why) = h.unready() {
        return Finished::refused(why);
    }
    let scratch = Scratch::new(
        plan.scratch_parent(),
        format!("{}-{}", plan.workspace_name(), plan.issue),
    );
    let dir = match scratch.dir() {
        Ok(d) => d,
        Err(e) => return Finished::refused(e),
    };
    let stop = h.stop();
    let outcome = in_scratch(plan, h, ports, &workspace, &dir.path, &stop);
    // Whatever the run did, its repository goes with it: a tree the rebase left
    // mid flight is the run's own and belongs to no one else.
    h.clean(&dir.path);
    let outcome = outcome.map_err(|mut why| {
        if stop.load(Ordering::SeqCst) {
            why.why = format!("the finish was stopped: {}", why.why);
        }
        why
    });
    match outcome {
        Ok(url) => Finished {
            url,
            why: String::new(),
            said: String::new(),
        },
        Err(why) => Finished {
            said: why.said,
            ..Finished::refused(why.why)
        },
    }
}

/// Why the factory's own changes cannot be told apart, if they cannot. A
/// run that cannot tell them counts none as its own and could open a second
/// draft, so it refuses before anything is read.
fn cannot_tell_own(ports: &Ports) -> Option<String> {
    let lead = "the factory's own pull requests cannot be told";
    if ports.bot_id.is_none() {
        return Some(format!(
            "{lead}: no user id is recorded for the bot's account in state/account-ids"
        ));
    }
    ports
        .accounts
        .unread()
        .map(|line| format!("{lead}: {line}"))
}

/// Rules 1 to 7, asked of the run's repository under `dir`.
fn in_scratch(
    plan: &Plan,
    h: &mut dyn Host,
    ports: &mut Ports,
    workspace: &Path,
    dir: &Path,
    stop: &AtomicBool,
) -> Result<String, Why> {
    let mut limit = Limit::new(dir, store::room(workspace, stop)?);
    let own = taken(h, workspace, dir, &limit)?;
    let repo = own.path();
    let branch = issue_branch_of(
        &read(
            h,
            repo,
            Read::Refs,
            &["--format=%(refname:lstrip=3)", KEPT_HEADS],
        )
        .let_say("its branches could not be read")?,
        plan.issue,
    )
    .ok_or_else(|| {
        Why::only(format!(
            "{} holds no branch of issue #{}",
            workspace.display(),
            plan.issue
        ))
    })?;
    let pushed = plan.branch();
    let look = Look::new(&own, stop);
    preflight(plan, h, ports, workspace, &look, &branch, &mut limit)?;
    rebase_push_open(plan, h, ports, &look, &branch, &pushed, &limit)
}

/// The run's repository, `<dir>/repo`, holding the workspace's branches and
/// `HEAD` under `refs/kept/` and its `info/exclude`, with `origin` the plan's
/// remote. Nothing of the workspace's config comes with them. A workspace has
/// TEHAS_CLONE_DEPTH commits of history, and git refuses refs whose shallow
/// roots it would have to take unless asked with `--update-shallow`. The fetch
/// of the remote's default branch then brings what it gained since, down to
/// the commit the cycle started from, which the workspace holds.
///
/// The workspace's objects stay the one pack they come in, which the sending side
/// makes with git's own numbers ([`super::sender`]), and the limit of the run's
/// folder holds for it.
///
/// The fetch reads what the container wrote, so its sending side runs in a
/// container that has the workspace and no other folder of the host
/// ([`super::sender`]); one that failed is ended. The fetch names the workspace's
/// `.git` itself and has git take that folder or nothing: asked for the workspace,
/// git takes the workspace's own root, or a folder beside, for a repository where
/// `.git` is not a sound one.
pub(super) fn taken(
    h: &mut dyn Host,
    workspace: &Path,
    dir: &Path,
    limit: &Limit,
) -> Result<Own, Why> {
    apart(h, workspace)?;
    is_folder(workspace)?;
    let own = Own::new(dir).map_err(Why::only)?;
    let repo = own.path();
    write(h, repo, limit, &["init", "--quiet"])?
        .let_say("the run's repository could not be made")?;
    let from = workspace.join(".git").display().to_string();
    let heads = format!("+refs/heads/*:{KEPT_HEADS}*");
    let head = format!("+HEAD:{KEPT_HEAD}");
    let sender = h.sender(workspace);
    let sent = write(
        h,
        repo,
        limit,
        &[
            "-c",
            "fetch.unpackLimit=1",
            "-c",
            "transfer.unpackLimit=1",
            "fetch",
            "--quiet",
            "--no-tags",
            "--update-shallow",
            "--upload-pack",
            &sender,
            &from,
            &head,
            &heads,
        ],
    );
    if !sent.as_ref().is_ok_and(Done::ok) {
        h.end_sender();
    }
    let sent = sent?;
    if let Some(said) = not_started(&sent) {
        return Err(Why {
            why: "the container that reads its workspace could not be started".to_string(),
            said,
        });
    }
    // The host ends a process that passes the memory of its container so.
    if !sent.ok() && sent.err.contains(" died of signal 9") {
        let met = format!("the container that reads the workspace may hold {READER_MIB} MiB, and git was ended there");
        return Err(Why::needs(&met).said(&sent));
    }
    let why = match sent.err.contains(NO_REPOSITORY) {
        true => "is no git repository",
        false => "could not be read to its end",
    };
    sent.let_say(&format!("{} {why}", workspace.display()))?;
    is_folder(workspace)?;
    copy_exclude(workspace, repo);
    Ok(own)
}

/// Whether the workspace's `.git` is a folder and no link to one. git starts its
/// sending side for a folder alone, so this is asked before the fetch and after it.
fn is_folder(workspace: &Path) -> Result<(), Why> {
    if dir_exists(&workspace.join(".git")) {
        return Ok(());
    }
    Err(Why::only(format!(
        "{} is no git repository",
        workspace.display()
    )))
}

/// git's words for a folder that is no repository.
const NO_REPOSITORY: &str = " does not appear to be a git repository";

/// What docker said when it could not start the sending side, which git tells
/// apart from a folder that is no repository in no other way.
fn not_started(sent: &Done) -> Option<String> {
    let line = sent.err.lines().find(|l| l.starts_with("docker: "))?;
    let line = tehas_core::text::masked(line);
    (!sent.ok()).then(|| line.chars().take(300).collect())
}

/// Whether the workspace is alone: no container that runs has it mounted, so
/// nobody writes it while it is read and while its files are compared.
fn apart(h: &mut dyn Host, workspace: &Path) -> Result<(), Why> {
    let held = h
        .holders(workspace)
        .let_say("docker could not say whether a container still has its workspace")?;
    if !held.trim().is_empty() {
        return Err(Why::only(
            "a container still has its workspace: ask again once that has ended",
        ));
    }
    Ok(())
}

/// The workspace's `.git/info/exclude` copied as text into the run's
/// repository, so the files the cycle kept out of git are not read as
/// uncommitted work. A link or anything but a plain file is not followed.
fn copy_exclude(workspace: &Path, repo: &Path) {
    let git_dir = workspace.join(".git");
    if !dir_exists(&git_dir) || !dir_exists(&git_dir.join("info")) {
        return;
    }
    let Ok((text, _)) = tehas_core::file::read_regular(&git_dir.join("info/exclude"), EXCLUDE_MAX)
    else {
        return;
    };
    let to = repo.join(".git/info");
    if std::fs::create_dir_all(&to).is_ok() {
        let _ = std::fs::write(to.join("exclude"), text);
    }
}

/// The kept workspace's branch: lean's `lean/issue-<n>`, or `feature/issue-<n>`
/// with the optional slug an older cycle gave it, as the grammar of
/// src/finish/plan.rs reads it. The first name of a `for-each-ref` answer that
/// is the issue's. A name that is no branch name is not the issue's branch, so a
/// `feature/issue-7-` or a name of another issue's number is not taken for it.
pub fn issue_branch_of(names: &str, n: u64) -> Option<String> {
    names
        .lines()
        .map(str::trim_end)
        .find(|l| issue_of_head(l) == Some(n) && branch_shaped(l))
        .map(str::to_string)
}

/// Everything checked before the branch is checked out: rules 2 to 5. `limit` is
/// left with the room that the branch has.
fn preflight(
    plan: &Plan,
    h: &mut dyn Host,
    ports: &mut Ports,
    workspace: &Path,
    look: &Look,
    branch: &str,
    limit: &mut Limit,
) -> Result<(), Why> {
    let (repo, pushed) = (look.repo, plan.branch());
    let kept = format!("{KEPT_HEADS}{branch}");
    let onto = format!("refs/remotes/origin/{}", plan.default);
    // The remote's default branch is the measure of what the workspace may hold,
    // so it is fetched before a tree of the workspace is read into an index. The
    // rebase decides against it as well: against what the remote holds now.
    let remote = remote_of(plan, ports)?;
    write(h, repo, limit, &["remote", "add", "origin", &remote])?
        .let_say("the remote could not be named")?;
    // The project's own, and as large as it is.
    limit.grant(Room {
        entries: MOST_ENTRIES,
        bytes: look.free() / 2,
    });
    let fetched = write(
        h,
        repo,
        limit,
        &["fetch", "--quiet", "origin", &plan.default],
    )?;
    if !fetched.ok() {
        return Err(
            Why::new(format!("origin/{} could not be fetched", plan.default)).said(&fetched),
        );
    }
    read(h, repo, Read::Commit, &[&onto]).let_say(&format!(
        "origin/{} is not a branch of the remote",
        plan.default
    ))?;
    let room = look.room(&onto)?;
    limit.grant(room);
    look.fits("the workspace's commit", KEPT_HEAD, room)?;
    committed(h, workspace, look, limit)?;
    let ahead = read(
        h,
        repo,
        Read::Commits,
        &["--count", &format!("{onto}..{kept}")],
    )
    .let_say("its commits over the default branch could not be counted")?;
    if !has_commits(ahead.trim()) {
        return Err(Why::only(format!(
            "{} holds no commit over origin/{}",
            tehas_core::text::masked(branch),
            plan.default
        )));
    }
    // The remote's own answer, because pushing over a name that stands there is
    // the one thing this run must never do, and gh's list is no authority on what
    // refs exist.
    let there = there(h, repo, &pushed);
    if there.ok() {
        return Err(Why::only(format!(
            "{pushed} is already a branch of the remote"
        )));
    }
    if there.status != Some(2) {
        return Err(Why::new(format!("{pushed} could not be asked of the remote")).said(&there));
    }
    if let Some(url) = open_pull(plan, ports, &pushed)? {
        return Err(Why::only(format!(
            "the issue already has an open pull request, {url}"
        )));
    }
    look.each_fits(&onto, &kept, room)?;
    lfs::none_new(look, &onto, &kept)
}

/// Rule 3's first half: the workspace's files are those of the commit it stood
/// at.
fn committed(
    h: &mut dyn Host,
    workspace: &Path,
    look: &Look,
    limit: &mut Limit,
) -> Result<(), Why> {
    let repo = look.repo;
    // Nobody has looked at work that was never committed, so it is not finished
    // work and this command does not deliver it. The workspace's files are read
    // against the commit its `HEAD` named, through the run's own repository:
    // its head and index are that commit and the workspace is its work tree.
    // Submodules are left alone, because a status of one would be a git of a
    // repository the container wrote.
    write(h, repo, limit, &["reset", "--quiet", KEPT_HEAD])?
        .let_say("its working tree could not be read")?;
    look.leave_submodules(limit)?;
    look.lfs_config_alone(workspace, KEPT_HEAD)?;
    limit.add(look.copies_fit(workspace)?);
    let tree = format!("--work-tree={}", workspace.display());
    let dirty = write(
        h,
        repo,
        limit,
        &[
            &tree,
            "status",
            "--porcelain",
            "--untracked-files=all",
            "--ignore-submodules=all",
        ],
    )?
    .let_say("its working tree could not be read")?;
    if !dirty.trim().is_empty() {
        return Err(Why::only(
            "its working tree holds work that was never committed",
        ));
    }
    Ok(())
}

/// Who commits what the rebase lays anew: the name that git's settings of the
/// account hold, as a cycle takes it, and the factory's bot where they hold none or
/// half of one. The author of a commit stays. As two settings, which win over all
/// others.
fn committer(plan: &Plan, h: &mut dyn Host, repo: &Path, bot_id: Option<u64>) -> [String; 2] {
    let mut held = |key: &str| {
        let said = read(h, repo, Read::Account, &[key]);
        let value = said.out.trim().to_string();
        (said.ok() && !value.is_empty()).then_some(value)
    };
    let (name, email) = match (held("user.name"), held("user.email")) {
        (Some(name), Some(email)) => (name, email),
        _ => {
            let id = bot_id.unwrap_or_default().to_string();
            (plan.bot.clone(), noreply(&id, &plan.bot))
        }
    };
    [
        format!("committer.name={name}"),
        format!("committer.email={email}"),
    ]
}

/// Whether a `rev-list --count` answer names at least one commit. A count that
/// is no count is no commit: a run does not push on an answer it cannot read.
pub fn has_commits(count: &str) -> bool {
    !count.is_empty() && count != "0" && count.bytes().all(|c| c.is_ascii_digit())
}

/// Whether the issue, or the name the work would be pushed to, already has an
/// open pull request. A list that could not be read is a refusal and not an
/// absence: nothing is pushed on a guess about what GitHub holds open.
///
/// One list of the repository's open pull requests is read and asked twice.
/// `--head` would be the narrower ask for the branch, but a pull request whose
/// head is named otherwise names the issue just the same, so the heads have to
/// be read either way.
///
/// Only the factory's own count, by the poll's rule: a branch of the repository
/// that the bot or an allowed account opened. GraphQL is asked because that
/// rule reads the author's user id, which `gh pr list` does not give.
///
/// The list is read to its last page. A page that says more follow but names
/// no cursor, or a list too long to be read whole, refuses the run: a
/// pull request beyond the first page names the issue just the same.
fn open_pull(plan: &Plan, ports: &mut Ports, pushed: &str) -> Result<Option<String>, Why> {
    let filter = ChangeFilter {
        states: ChangeStates::Open,
        ..Default::default()
    };
    let bound = Bound::new(100 * OPEN_PULLS_PAGES_MAX).expect("a bound");
    let allowed = |l: &str| plan.allowed.iter().any(|a| folded(a) == folded(l));
    let own = match in_parts(
        &filter,
        bound,
        |c| ports.accounts.own_change(c, allowed),
        |filter, bound| ports.code_host.changes(filter, bound),
    ) {
        Ok(own) => own,
        Err(Failed {
            why: Outcome::Unread(Unread::Cut),
            no: None,
        }) => return Err(Why::only(format!("{UNREAD} whole"))),
        Err(e) => {
            return Err(Why {
                why: UNREAD.to_string(),
                said: e.line(),
            })
        }
    };
    let named = own.iter().find(|c| c.head.as_str() == pushed);
    let of_issue = || {
        own.iter()
            .find(|c| names_change(c.head.as_str(), c.body.as_deref(), plan.issue))
    };
    Ok(named.or_else(of_issue).map(|c| c.link.as_str().to_string()))
}

/// The why of a remote the code host refused: the refusal itself is the
/// adapter's to decide, and this word only carries it to the verb, which
/// makes its configuration error of it.
pub const REFUSED_REMOTE: &str = "the remote was refused";

/// Where the work is pushed: the plan's own remote, or the code host's for a
/// push. A remote the code host cannot give stops the run before anything is
/// pushed: no URL is made up in its place. A remote it refused is named for
/// what it is, so the verb ends on the configuration error; every other
/// failure keeps the words it has always had.
fn remote_of(plan: &Plan, ports: &mut Ports) -> Result<String, Why> {
    if let Some(r) = &plan.remote {
        return Ok(r.clone());
    }
    match ports.code_host.remote(Access::Push) {
        // A credential the code host gives is not used: git authenticates the
        // push on the host as before. Wiring one in is a change of what the
        // push is given, a stop-and-ask (Decided 80).
        Ok(r) => Ok(r.url.as_str().to_string()),
        Err(e @ Outcome::Refused(_)) => Err(Why {
            why: REFUSED_REMOTE.to_string(),
            said: e.line().to_string(),
        }),
        Err(e) => Err(Why {
            why: "the remote could not be named".to_string(),
            said: e.line().to_string(),
        }),
    }
}

const UNREAD: &str = "the open pull requests could not be read";

/// Rule 6's first half: each merge of `kept` over `on` holds what git's own merge of
/// its parents gives. Each is made again in the run's tree, since a git before 2.38
/// has no merge that does without one. `who` are the words that name who commits,
/// which git asks for before any merge.
fn merges_hold_no_more(
    h: &mut dyn Host,
    look: &Look,
    on: &str,
    kept: &str,
    who: &[&str],
    limit: &Limit,
) -> Result<(), Why> {
    let repo = look.repo;
    let unlisted = || Why::new("the merges of the branch could not be listed");
    let words = ["--merges", "--parents", kept, "--not", on];
    let listed = look.says(Read::Commits, &words, None)?;
    let listed = String::from_utf8(listed.ok_or_else(unlisted)?).map_err(|_| unlisted())?;
    for line in listed.lines() {
        let ids: Vec<&str> = line.split(' ').collect();
        let [merge, first, others @ ..] = &ids[..] else {
            return Err(unlisted());
        };
        let not_made = format!("the merge {merge} of the branch could not be made again");
        let words = ["checkout", "--quiet", "--force", "--detach", first];
        write(h, repo, limit, &words)?.let_say(&not_made)?;
        let how = [
            "merge",
            "--quiet",
            "--no-commit",
            "--no-ff",
            "--no-verify-signatures",
        ];
        let made = write(h, repo, limit, &[who, &how[..], others].concat())?;
        let more = if made.ok() {
            let again = write(h, repo, limit, &["write-tree"])?.let_say(&not_made)?;
            let held = read(h, repo, Read::Commit, &[&format!("{merge}^{{tree}}")]);
            again != held.let_say(&not_made)?
        } else if conflicts(h, repo, &made) {
            true
        } else {
            return Err(Why::by_hand(&not_made).said(&made));
        };
        if more {
            return Err(Why::by_hand(format!(
                "the merge {merge} of the branch holds more than git's own merge of its \
                 parents, and the rebase of a finish leaves merges out"
            )));
        }
    }
    Ok(())
}

/// Whether a merge or a rebase ended because files have more than one side. One that
/// ended in any other way has judged nothing.
fn conflicts(h: &mut dyn Host, repo: &Path, done: &Done) -> bool {
    let sides = read(h, repo, Read::Files, &["--unmerged"]);
    done.status == Some(1) && sides.ok() && !sides.out.is_empty()
}

/// Rules 6 and 7: the merges, the rebase, the count of what it left, the push, the
/// draft.
fn rebase_push_open(
    plan: &Plan,
    h: &mut dyn Host,
    ports: &mut Ports,
    look: &Look,
    branch: &str,
    pushed: &str,
    limit: &Limit,
) -> Result<String, Why> {
    let repo = look.repo;
    let kept = format!("{KEPT_HEADS}{branch}");
    let on = format!("refs/remotes/origin/{}", plan.default);
    let [name, email] = &committer(plan, h, repo, ports.bot_id);
    let who = ["-c", name, "-c", email];
    merges_hold_no_more(h, look, &on, &kept, &who, limit)?;
    // `--force`: the index the status made is the workspace's, not this tree's.
    write(
        h,
        repo,
        limit,
        &["checkout", "--quiet", "--force", "--detach", &kept],
    )?
    .let_say("the branch could not be checked out")?;
    // `<upstream>` and `<branch>` are named in full because git takes them from
    // the current branch otherwise, and the tree is on none. `--onto` is the
    // remote's default branch, so the commits of the cycle stand on what a
    // reviewer merges against.
    // Its progress is a line for each commit, before the one that says why it ended.
    // The account's settings may ask for signed commits, and nobody is here to
    // unlock a key: what the cycle committed has no signature either.
    let words = ["rebase", "--quiet", "--onto", &on, &on, "HEAD"];
    let unsigned = ["-c", "commit.gpgsign=false"];
    let rebased = write(h, repo, limit, &[&who[..], &unsigned, &words].concat())?;
    if !rebased.ok() {
        // git left the tree mid rebase. It is the run's own and goes with it.
        let how = match conflicts(h, repo, &rebased) {
            true => "conflicts",
            false => "failed",
        };
        return Err(
            Why::new(format!("the rebase onto origin/{} {how}", plan.default)).said(&rebased),
        );
    }
    let mut count = |of: &str| {
        read(h, repo, Read::Commits, &["--count", &format!("{on}..{of}")])
            .let_say("the rebased commits could not be counted")
    };
    let (had, left) = (count(&kept)?, count("HEAD")?);
    if !has_commits(left.trim()) {
        return Err(Why::only("the rebase left no commit to push"));
    }
    let whole = had == left;
    // The push of a new name with no force, of HEAD. The remote refusing it is
    // the same refusal as the name found there before the push, and it is not
    // tried again.
    let push = write(
        h,
        repo,
        limit,
        &[
            "push",
            "--porcelain",
            "origin",
            &format!("HEAD:refs/heads/{pushed}"),
        ],
    )
    .map_err(|w| w.may_stand(pushed))?;
    if !push.ok() {
        return Err(not_pushed(h, repo, pushed, &push));
    }
    draft(plan, ports, pushed, whole).map_err(|w| w.stands(pushed))
}

/// The refusal of a push that did not end well. The remote can have taken the
/// branch all the same: git says so once it knows, and else the remote is asked,
/// which a stopped run cannot do any more.
fn not_pushed(h: &mut dyn Host, repo: &Path, pushed: &str, push: &Done) -> Why {
    let name = format!("refs/heads/{pushed}");
    let why = Why::new(format!("{pushed} could not be pushed")).said(push);
    let taken = |line: &str| line.starts_with("*\t") && line.contains(&format!(":{name}\t"));
    if push.out.lines().any(taken) {
        return Why {
            why: "no pull request was opened".to_string(),
            ..why
        }
        .stands(pushed);
    }
    // The remote's own refusal. git ends with the same number where the answer to
    // a push that was taken did not come through.
    let rejected = |line: &str| line.starts_with("!\t") && line.contains(&format!(":{name}\t"));
    let said = |line: &str| rejected(line) && line.contains("rejected]");
    if push.out.lines().any(said) {
        return why;
    }
    let unread = Why::new(format!("the push of {pushed} did not end well")).said(push);
    match there(h, repo, pushed).status {
        Some(0) => unread.stands(pushed),
        Some(2) => why,
        _ => unread.may_stand(pushed),
    }
}

/// Whether the remote has the branch `pushed`, in its own answer. git answers 2 for
/// a name the remote does not have.
fn there(h: &mut dyn Host, repo: &Path, pushed: &str) -> Done {
    let name = format!("refs/heads/{pushed}");
    let words = ["--exit-code", "--heads", "origin", &name];
    read(h, repo, Read::RemoteRefs, &words)
}

/// The draft change, and where a person opens it. `whole` says that the rebase left
/// none of the branch's commits out.
fn draft(plan: &Plan, ports: &mut Ports, pushed: &str, whole: bool) -> Result<String, Why> {
    let not_opened = |said: &str| Why {
        why: "the pull request could not be opened".to_string(),
        said: said.to_string(),
    };
    let (Ok(head), Ok(base)) = (Branch::new(pushed), Branch::new(plan.default.as_str())) else {
        return Err(not_opened("its branches are no branch names"));
    };
    let new = NewChange {
        head,
        base,
        title: title(plan.issue),
        body: Body::Text(body(plan.issue, &plan.reason, &plan.default, whole)),
        draft: true,
        closes: BlueprintNo::new(plan.issue).into_iter().collect(),
    };
    match ports.writes.open_change(&new) {
        Ok(p) => Ok(p.link.as_str().to_string()),
        Err(e) if may_have_landed(&e) => match opened_from(plan, ports, &new.head) {
            Some(link) => Ok(link),
            None => Err(Why {
                why: "the pull request may have been opened".to_string(),
                said: e.line().to_string(),
            }),
        },
        Err(e) => Err(not_opened(e.line())),
    }
}

/// An answer that leaves open whether the change was opened.
fn may_have_landed(e: &Outcome) -> bool {
    matches!(
        e,
        Outcome::Unread(_)
            | Outcome::Unavailable {
                sent: Sent::Maybe,
                ..
            }
    )
}

/// The link of the factory's own open change from `head`, asked once after an
/// open whose answer was lost. A list that cannot be read finds none.
fn opened_from(plan: &Plan, ports: &mut Ports, head: &Branch) -> Option<String> {
    let filter = ChangeFilter {
        states: ChangeStates::Open,
        head: Some(head.clone()),
        ..Default::default()
    };
    let all = ports
        .code_host
        .changes(&filter, Bound::new(100).expect("a bound"))
        .ok()?;
    let allowed = |l: &str| plan.allowed.iter().any(|a| folded(a) == folded(l));
    all.items()
        .iter()
        .find(|c| c.head == *head && ports.accounts.own_change(c, allowed))
        .map(|c| c.link.as_str().to_string())
}
