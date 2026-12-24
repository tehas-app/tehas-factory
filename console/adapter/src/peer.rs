//! The one audited peer check of a served caller socket (plugin spec
//! 10.5, tehas-factory #3339 and #4346; the part #4446 left to the host).
//! On each connection the host asks the kernel, with `SO_PEERCRED`, that
//! the peer is the instance's login user and holds the instance's group,
//! and closes a connection that is not before it reads a frame of its.
//!
//! The kernel answers the peer's effective uid and gid, its pid, and nothing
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
//!
//! A child host, `tehas-adapter --child`, serves its own account alone:
//! [`Peer::Own`] wants an equal uid and reads no group file. Root is
//! admitted beside it, as here: a caller that runs as root starts the
//! child as another account and stays a peer of it.
//!
//! The agent's socket admits the uid the unit names, as [`Peer::Own`], or
//! each of the uids it names, as [`Peer::Agents`], and root beside them.

use std::io;
use std::os::unix::net::UnixStream;

/// The uid of root, admitted as a peer (module doc).
const ROOT: u32 = 0;

/// What the kernel reports of the peer of a connection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cred {
    /// The peer's effective uid.
    pub uid: u32,
    /// The peer's gid.
    pub gid: u32,
}

/// The credentials a served connection must show. The service's peer is
/// the instance's login user holding the instance's group; a child's peer
/// is the account that started it, and no other (design DS4 3.2).
#[derive(Clone, Debug)]
pub enum Peer {
    /// The service's: the login user, holding the instance's group.
    Login {
        /// The instance's login user, by uid.
        login_uid: u32,
        /// That user's name, as `/etc/passwd` gives it.
        login_name: String,
        /// The instance's group, by the name the bootstrap gives it.
        group: String,
        /// That group's id, as the socket directory's group.
        group_gid: u32,
    },
    /// A child's: the account that started it, and no other. Root is
    /// admitted beside it, as on the service: a caller that runs as root
    /// starts the child as another account by uid and gid, and stays a
    /// peer of the child it holds (DS2's F-WIRE).
    Own {
        /// The uid of the account that started the child.
        uid: u32,
    },
    /// The agent's socket where the unit names several uids: each of them,
    /// root beside them, and no other. No child has this peer.
    Agents {
        /// The uids the unit names.
        uids: Vec<u32>,
    },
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

/// Whether `cred` is the peer `want` names. The service's peer is root,
/// or the login user with the instance's group as its gid or as one the
/// login user holds in `group_text`. A child's peer is the account that
/// started it, or root beside it, and no group file is read for it. No
/// other uid is a peer at all. The words are for the host's log, never
/// an answer.
pub fn accepts(cred: &Cred, want: &Peer, group_text: &str) -> Result<(), String> {
    match want {
        Peer::Login {
            login_uid,
            login_name,
            group,
            group_gid,
        } => {
            // Root needs no group: it can already become the login user,
            // so admitting it reaches nothing the check could not reach
            // before.
            if cred.uid == ROOT {
                return Ok(());
            }
            if cred.uid != *login_uid {
                return Err(format!(
                    "the peer is uid {}, not the instance's login user {}",
                    cred.uid, login_uid
                ));
            }
            if cred.gid == *group_gid || holds(group_text, group, *group_gid, login_name) {
                return Ok(());
            }
            Err(format!(
                "the peer holds neither the instance's group {} nor its id {}",
                group, group_gid
            ))
        }
        // The child's own account, and root beside it: the caller that
        // started it as another account is still its peer. No group file
        // is read: a child knows no instance group.
        Peer::Own { uid } if cred.uid == *uid || cred.uid == ROOT => Ok(()),
        Peer::Own { uid } => Err(format!(
            "the peer is uid {}, not the account that started the child ({uid}) nor root",
            cred.uid
        )),
        Peer::Agents { uids } if uids.contains(&cred.uid) || cred.uid == ROOT => Ok(()),
        Peer::Agents { uids } => Err(format!(
            "the peer is uid {}, not one the agent's socket admits ({uids:?}) nor root",
            cred.uid
        )),
    }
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
        Peer::Login {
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

    /// The service's rule stands unchanged beside the child's: root, the
    /// login user with the group by gid or by the group file, and no
    /// other uid; the same holds the law above reads.
    #[test]
    fn the_services_peer_rule_is_unchanged() {
        let want = peer();
        assert_eq!(accepts(&Cred { uid: 0, gid: 0 }, &want, GROUPS), Ok(()));
        assert_eq!(
            accepts(
                &Cred {
                    uid: 2002,
                    gid: 2102
                },
                &want,
                ""
            ),
            Ok(())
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
            Ok(())
        );
        assert!(accepts(
            &Cred {
                uid: 2003,
                gid: 2102
            },
            &want,
            GROUPS
        )
        .is_err());
    }

    /// The agent's uid is a peer on the agent's socket alone: the
    /// service's check refuses it as every uid that is neither the login
    /// user nor root, whatever gid it carries and whatever the group
    /// file says, and its own check admits it and root alone. The
    /// socket the unit names the agent's uid on is the one place that
    /// uid opens.
    #[test]
    fn the_agents_uid_opens_no_other_socket() {
        let agent = 4012u32;
        let want = peer();
        for gid in [0u32, 2102, 4012] {
            assert!(
                accepts(
                    &Cred { uid: agent, gid },
                    &want,
                    "tehas-ad-i:x:2102:tehas-i,tehas-agent"
                )
                .is_err(),
                "the agent's uid is no service peer, gid {gid} notwithstanding"
            );
        }
        let own = Peer::Own { uid: agent };
        assert_eq!(
            accepts(
                &Cred {
                    uid: agent,
                    gid: agent
                },
                &own,
                ""
            ),
            Ok(())
        );
        assert_eq!(
            accepts(&Cred { uid: 0, gid: 0 }, &own, ""),
            Ok(()),
            "root is admitted beside the agent, as on every socket"
        );
        for other in [1u32, 999, 2002, 4011, 4013, 65534] {
            assert!(
                accepts(
                    &Cred {
                        uid: other,
                        gid: agent
                    },
                    &own,
                    GROUPS
                )
                .is_err(),
                "uid {other} is no agent's peer, its group notwithstanding"
            );
        }
    }

    /// The unit may name the login user's own uid as the agent's. A
    /// process of that uid without the instance's group then opens the
    /// agent's socket alone: the service's check refuses it by its group.
    #[test]
    fn an_agent_of_the_login_users_uid_opens_its_own_socket_alone() {
        let agent = Cred {
            uid: 2002,
            gid: 2002,
        };
        assert_eq!(accepts(&agent, &Peer::Own { uid: 2002 }, ""), Ok(()));
        for group_text in ["", "tehas-ad-i:x:2102:", "tehas-ad-i:x:2102:other"] {
            assert!(
                accepts(&agent, &peer(), group_text).is_err(),
                "the uid alone opens no service socket: {group_text:?}"
            );
        }
    }

    /// A socket of several uids admits each of them, whatever its group,
    /// and root. A uid beside one of them is refused, and so is one that
    /// only shares a group with them, by gid or by the group file.
    #[test]
    fn several_agents_are_each_admitted_and_no_neighbour() {
        let groups = "agents:x:4012:u4012,u4020,u4011";
        for uids in [vec![4012, 4020], vec![4012, 4020, 4031]] {
            let want = Peer::Agents { uids: uids.clone() };
            for uid in uids.iter().copied().chain([0]) {
                for gid in [uid, 4012, 999] {
                    assert_eq!(accepts(&Cred { uid, gid }, &want, groups), Ok(()), "{uid}");
                }
            }
            for uid in [1, 2002, 4011, 4013, 4019, 4021, 4030, 4032, 65534] {
                for gid in [uid, 0, 4012, 4020] {
                    let why =
                        accepts(&Cred { uid, gid }, &want, groups).expect_err("no uid of the list");
                    assert!(why.contains(&format!("uid {uid},")), "{why}");
                }
            }
        }
        let two = Peer::Agents {
            uids: vec![4012, 4020],
        };
        let third = Cred {
            uid: 4031,
            gid: 4012,
        };
        assert!(accepts(&third, &two, groups).is_err(), "not on this list");
    }

    /// A child serves its own account alone: an equal uid is the peer,
    /// root is admitted beside it as DS2's F-WIRE has it, and no other
    /// uid is a peer whatever its group. The group text of the service
    /// is read for no child: an own peer answers with none at hand.
    #[test]
    fn a_child_serves_its_own_account_alone() {
        let own = Peer::Own { uid: 4001 };
        assert_eq!(
            accepts(
                &Cred {
                    uid: 4001,
                    gid: 4001
                },
                &own,
                ""
            ),
            Ok(())
        );
        assert_eq!(accepts(&Cred { uid: 4001, gid: 0 }, &own, ""), Ok(()));
        assert_eq!(
            accepts(&Cred { uid: 0, gid: 0 }, &own, ""),
            Ok(()),
            "the root caller that started the child stays its peer"
        );
        for other in [1u32, 999, 2002, 4000, 4002, 65534] {
            assert!(
                accepts(
                    &Cred {
                        uid: other,
                        gid: 4001
                    },
                    &own,
                    GROUPS
                )
                .is_err(),
                "uid {other} is no child's peer, its group notwithstanding"
            );
        }
    }
}
