//! The two address readers: a git remote to its `RepoName`, and an issue
//! or pull request page to its `RepoName` and `Item`. Neither knows a
//! host: each reads against the host its caller names and refuses every
//! other. Each is strict: what it does not take is None, never a guess.

use std::num::NonZeroU64;

use crate::{ChangeNo, Item, RepoName, TicketKey};

/// The repository a git remote on `host` names, or None.
///
/// Whitespace around the remote is trimmed. It takes `https://<host>/`,
/// `git@<host>:` and `ssh://git@<host>/`, and, when `ssh_host` names a
/// second host for ssh, `ssh://git@<ssh_host>/` and
/// `ssh://git@<ssh_host>:443/`, each followed by `owner/name`, then one
/// trailing `/` and one `.git` taken off. It refuses any other scheme,
/// host or port, a user or password in an `https` remote, the host in
/// another case, a path of more than owner and name, and an owner or name
/// outside `RepoName`'s rule. The case of owner and name is kept. A
/// `host` or `ssh_host` that is not a lower case host name (dot separated
/// labels, each 1 to 63 of ASCII lower case letters, digits and inner `-`)
/// reads nothing.
pub fn remote_repo(remote: &str, host: &str, ssh_host: Option<&str>) -> Option<RepoName> {
    if !host_ok(host) || !ssh_host.is_none_or(host_ok) {
        return None;
    }
    let remote = remote.trim();
    let rest = remote
        .strip_prefix("https://")
        .or_else(|| remote.strip_prefix("ssh://git@"))
        .and_then(|r| r.strip_prefix(host)?.strip_prefix('/'))
        .or_else(|| {
            remote
                .strip_prefix("git@")?
                .strip_prefix(host)?
                .strip_prefix(':')
        })
        .or_else(|| {
            let r = remote.strip_prefix("ssh://git@")?.strip_prefix(ssh_host?)?;
            r.strip_prefix(":443/").or_else(|| r.strip_prefix('/'))
        })?;
    let rest = rest.strip_suffix('/').unwrap_or(rest);
    let rest = rest.strip_suffix(".git").unwrap_or(rest);
    RepoName::new(rest).ok()
}

/// The repository and item an issue or pull request page on `host` names,
/// or None.
///
/// It takes `https://<host>/owner/name/issues/N`, an issue as
/// `Item::Ticket` of `TicketKey::Number`, and
/// `https://<host>/owner/name/pull/N`, a pull request as `Item::Change`.
/// An anchor (`#...`) after the number is set aside when it is not empty
/// and holds only ASCII letters, digits, `_` and `-`. N is digits with no
/// leading zero, from 1 to `u64::MAX`. It refuses anything around the
/// address, a trailing `/`, a query, any other anchor, more path after the
/// number, another kind of page, scheme, host or port, and an owner or
/// name outside `RepoName`'s rule. A caller that wants a pull request
/// alone matches the kind itself. A `host` that is not a lower case host name reads nothing.
pub fn item_link(url: &str, host: &str) -> Option<(RepoName, Item)> {
    if !host_ok(host) {
        return None;
    }
    let rest = url
        .strip_prefix("https://")?
        .strip_prefix(host)?
        .strip_prefix('/')?;
    let path = match rest.split_once('#') {
        Some((path, anchor)) if anchor_ok(anchor) => path,
        Some(_) => return None,
        None => rest,
    };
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

/// A host name as a caller names it: dot separated labels, each 1 to 63
/// lower case ASCII letters, digits and `-`, a `-` neither first nor last.
fn host_ok(host: &str) -> bool {
    host.split('.').all(|label| {
        (1..=63).contains(&label.len())
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    })
}

/// An anchor a page may carry: not empty, ASCII letters, digits, `_` and
/// `-`.
fn anchor_ok(anchor: &str) -> bool {
    !anchor.is_empty()
        && anchor
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
}

/// An item's number as a page writes it: ASCII digits, no leading zero,
/// not zero, at most `u64::MAX`.
fn item_number(s: &str) -> Option<NonZeroU64> {
    if s.starts_with('0') || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse::<NonZeroU64>().ok()
}
