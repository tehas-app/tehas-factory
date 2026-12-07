//! The two readers of GitHub's addresses, the one place of the crate that
//! names a host: a git remote to its `RepoName`, and an issue or pull
//! request page to its `RepoName` and `Item`. Each is strict: what it does
//! not take is None, never a guess.

use std::num::NonZeroU64;

use crate::{ChangeNo, Item, RepoName, TicketKey};

/// The starts of a git remote on GitHub, each followed by `owner/name`.
const REMOTE_STARTS: [&str; 5] = [
    "https://github.com/",
    "git@github.com:",
    "ssh://git@github.com/",
    "ssh://git@ssh.github.com:443/",
    "ssh://git@ssh.github.com/",
];

/// The start of an issue or pull request page on GitHub.
const PAGE_START: &str = "https://github.com/";

/// The repository a GitHub git remote names, or None.
///
/// Whitespace around the remote is trimmed. It takes `https://github.com/`,
/// `git@github.com:`, `ssh://git@github.com/` and `ssh://git@ssh.github.com/`,
/// that last over port 443 or none, each followed by `owner/name`, then
/// one trailing `/` and one `.git` taken off. It refuses any other scheme,
/// host or port, a user or password in an `https` remote, the host in
/// another case, a path of more than owner and name, and an owner or name
/// outside `RepoName`'s rule. The case of owner and name is kept.
pub fn github_remote_repo(remote: &str) -> Option<RepoName> {
    let remote = remote.trim();
    let rest = REMOTE_STARTS
        .iter()
        .find_map(|start| remote.strip_prefix(start))?;
    let rest = rest.strip_suffix('/').unwrap_or(rest);
    let rest = rest.strip_suffix(".git").unwrap_or(rest);
    RepoName::new(rest).ok()
}

/// The repository and item a GitHub issue or pull request page names, or
/// None.
///
/// It takes `https://github.com/owner/name/issues/N`, an issue as
/// `Item::Ticket` of `TicketKey::Number`, and
/// `https://github.com/owner/name/pull/N`, a pull request as
/// `Item::Change`. An anchor (`#...`) after the number is set aside. N is
/// digits with no leading zero, from 1 to `u64::MAX`. It refuses anything
/// around the address, a trailing `/`, a query, more path after the number,
/// another kind of page, scheme, host or port, and an owner or name outside
/// `RepoName`'s rule. A caller that wants a pull request alone matches the
/// kind itself.
pub fn github_item_link(url: &str) -> Option<(RepoName, Item)> {
    let rest = url.strip_prefix(PAGE_START)?;
    let path = rest.split_once('#').map_or(rest, |(path, _)| path);
    let mut parts = path.split('/');
    let (Some(owner), Some(name), Some(kind), Some(number), None) = (
        parts.next(),
        parts.next(),
        parts.next(),
        parts.next(),
        parts.next(),
    ) else {
        return None;
    };
    let repo = RepoName::new(format!("{owner}/{name}")).ok()?;
    let number = item_number(number)?;
    let item = match kind {
        "issues" => Item::Ticket(TicketKey::Number(number)),
        "pull" => Item::Change(ChangeNo::from(number)),
        _ => return None,
    };
    Some((repo, item))
}

/// An item's number as a page writes it: ASCII digits, no leading zero,
/// not zero, at most `u64::MAX`.
fn item_number(s: &str) -> Option<NonZeroU64> {
    if s.starts_with('0') || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse::<NonZeroU64>().ok()
}
