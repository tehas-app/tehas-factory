//! The one audited peer check of a served caller socket (plugin spec
//! 10.5, tehas-factory #3339 and #4346; the part #4446 left to the host).
//! On each connection the host asks the kernel, with `SO_PEERCRED`, that
//! the peer is the instance's login user and holds the instance's group,
//! and closes a connection that is not before it reads a frame of its.
//!
//! The kernel answers the peer's real uid and gid, its pid, and nothing
//! of its supplementary groups. The group is held to in two ways: the
//! peer's gid is the instance's, or `/etc/group` says the login user holds
//! that group, which is what the instance's bootstrap does for it. The
//! socket file itself is 0660 with the instance's group, so `connect`
//! already refused an account outside it; this check says so in code and
//! catches the peer that reached the file another way.
//!
//! Root is admitted as a peer beside the login user, without the group
//! rule: the host's own setup commands reach the sockets as root, and
//! root can already become the caller's user, so nothing new is
//! reachable. The admissible uids are those two and no others.

use std::io;
use std::os::unix::net::UnixStream;

/// The uid of root, admitted as a peer (module doc).
const ROOT: u32 = 0;

/// What the kernel reports of the peer of a connection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cred {
    /// The peer's real uid.
    pub uid: u32,
    /// The peer's gid.
    pub gid: u32,
}

/// The credentials a served connection must show.
#[derive(Clone, Debug)]
pub struct Peer {
    /// The instance's login user, by uid.
    pub login_uid: u32,
    /// That user's name, as `/etc/passwd` gives it.
    pub login_name: String,
    /// The instance's group, by the name the bootstrap gives it.
    pub group: String,
    /// That group's id, as the socket directory's group.
    pub group_gid: u32,
}

/// The peer credentials of `stream`, from the kernel.
pub fn cred_of(stream: &UnixStream) -> io::Result<Cred> {
    let cred = rustix::net::sockopt::socket_peercred(stream)?;
    Ok(Cred {
        uid: cred.uid.as_raw(),
        gid: cred.gid.as_raw(),
    })
}

/// Whether `/etc/group` text `group_text` gives the user `user` the group
/// `group` of id `gid`: the one row of that name, its id as given, and
/// the user among its members. A row that is missing, doubled, malformed
/// or of another id holds nobody: read fails closed.
pub fn holds(group_text: &str, group: &str, gid: u32, user: &str) -> bool {
    let rows: Vec<&str> = group_text
        .lines()
        .filter(|line| line.split(':').next() == Some(group))
        .collect();
    let [row] = rows.as_slice() else {
        return false;
    };
    let cells: Vec<&str> = row.split(':').collect();
    let Some(want) = cells.get(2).and_then(|g| g.parse::<u32>().ok()) else {
        return false;
    };
    want == gid && cells.len() >= 4 && cells[3..].join(":").split(',').any(|member| member == user)
}

/// Whether `cred` is the peer `want` names: root, or the login user with
/// the instance's group as its gid or as one the login user holds in
/// `group_text`. No other uid is a peer at all. The words are for the
/// host's log, never an answer.
pub fn accepts(cred: &Cred, want: &Peer, group_text: &str) -> Result<(), String> {
    // Root needs no group: it can already become the login user, so
    // admitting it reaches nothing the check could not reach before.
    if cred.uid == ROOT {
        return Ok(());
    }
    if cred.uid != want.login_uid {
        return Err(format!(
            "the peer is uid {}, not the instance's login user {}",
            cred.uid, want.login_uid
        ));
    }
    if cred.gid == want.group_gid
        || holds(group_text, &want.group, want.group_gid, &want.login_name)
    {
        return Ok(());
    }
    Err(format!(
        "the peer holds neither the instance's group {} nor its id {}",
        want.group, want.group_gid
    ))
}

/// The check of one accepted connection, before any frame of its is read.
/// Unreadable credentials refuse the connection, as nothing about a peer
/// one cannot read is ever read as allow.
pub fn check(stream: &UnixStream, want: &Peer, group_text: &str) -> Result<(), String> {
    let cred =
        cred_of(stream).map_err(|why| format!("the peer's credentials do not read: {why}"))?;
    accepts(&cred, want, group_text)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn peer() -> Peer {
        Peer {
            login_uid: 2002,
            login_name: "tehas-i".to_string(),
            group: "tehas-ad-i".to_string(),
            group_gid: 2102,
        }
    }

    /// The group text of the bootstrap's own rendering: the login user
    /// holds the instance's group.
    const GROUPS: &str = "tehas-ad-i:x:2102:tehas-i";

    /// Root is admitted as a peer, the login user with the group is, and
    /// no other uid is: not one holding the group's id, not one holding
    /// it by the group file.
    #[test]
    fn root_is_admitted_and_no_other_uid() {
        let want = peer();
        assert_eq!(accepts(&Cred { uid: 0, gid: 0 }, &want, GROUPS), Ok(()));
        assert_eq!(accepts(&Cred { uid: 0, gid: 999 }, &want, ""), Ok(()));
        assert_eq!(
            accepts(
                &Cred {
                    uid: 2002,
                    gid: 2102
                },
                &want,
                ""
            ),
            Ok(()),
            "the login user with the group's id"
        );
        assert_eq!(
            accepts(
                &Cred {
                    uid: 2002,
                    gid: 2002
                },
                &want,
                GROUPS
            ),
            Ok(()),
            "the login user holding the group by the group file"
        );
        for other in [1u32, 999, 2001, 2003, 65534] {
            assert!(
                accepts(
                    &Cred {
                        uid: other,
                        gid: 2102
                    },
                    &want,
                    GROUPS
                )
                .is_err(),
                "uid {other} is no peer, its group notwithstanding"
            );
            assert!(
                accepts(
                    &Cred {
                        uid: other,
                        gid: other
                    },
                    &want,
                    GROUPS
                )
                .is_err(),
                "uid {other} is no peer at all"
            );
        }
        assert!(
            accepts(
                &Cred {
                    uid: 2002,
                    gid: 2002
                },
                &want,
                ""
            )
            .is_err(),
            "the login user without the group is refused, as before"
        );
    }
}
