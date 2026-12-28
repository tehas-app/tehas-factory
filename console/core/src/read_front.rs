//! What the two ends of the read interface's inner socket agree on
//! (docs/specs/2026-12-24-read-interface.md, "The part on the host"): where
//! the socket is, how many connections wait on it, and the one line that the
//! part on the host says before the client's first byte. `tehas-read front`
//! has the host's end, `tehas-read serve` the container's.
//!
//! The front binds the socket and listens. The server connects from inside,
//! one connection for each client that it is ready to serve, and says nothing
//! on it. When a client comes, the front writes [`Caller::line`] to a waiting
//! connection. All that follows, both ways, is the client's TLS as bytes.

use std::fmt;
use std::net::{IpAddr, Ipv6Addr};
use std::time::Duration;

/// The port on the host.
pub const PORT: u16 = 8083;
/// The socket's name in its folder, which is
/// [`Socket::ReadFront`](crate::home::Socket::ReadFront) on the host. It holds
/// this socket alone.
pub const SOCKET: &str = "front.sock";
/// The mode of that folder.
pub const FOLDER_MODE: u32 = 0o700;
/// Where the container has that folder, read only.
pub const MOUNT: &str = "/run/tehas/front";

/// The connections that the server keeps waiting, also when its pools are full.
pub const SPARES: usize = 16;
/// The most that the front keeps waiting. It closes each further one at once.
pub const WAITING_MOST: usize = 32;
/// The most connections at the server: 32 strangers, 16 of an address that has
/// shown a good key, 32 readers.
pub const SERVER_PLACES: usize = 80;
/// The most clients at the front, so that the server decides who goes.
pub const FRONT_PLACES: usize = 128;
/// How long the server goes on when it cannot connect to the socket.
pub const GONE_AFTER: Duration = Duration::from_secs(3);
/// How long the front lets a client take what is left, once the server has
/// closed the connection whole or is gone.
pub const CLOSE_WITHIN: Duration = Duration::from_secs(2);

/// The bytes of the line, always as many.
pub const LINE: usize = 64;
const START: &str = "from ";

/// The address of a client. An IPv4 address that a listener for both families
/// gives as `::ffff:a.b.c.d` is the IPv4 one, or all of them would count as one
/// network.
///
/// It goes to no log: its `Debug` does not show it, and it has no `Display`.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Caller(IpAddr);

impl fmt::Debug for Caller {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("Caller(..)")
    }
}

/// The bytes are not the line. It does not say what they are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NotTheLine;

impl Caller {
    pub fn new(address: IpAddr) -> Caller {
        Caller(address.to_canonical())
    }

    pub fn address(self) -> IpAddr {
        self.0
    }

    /// What one machine has for itself, and is counted by: an IPv4 address, a
    /// /64 of IPv6.
    pub fn network(self) -> IpAddr {
        match self.0 {
            IpAddr::V4(address) => IpAddr::V4(address),
            IpAddr::V6(address) => {
                Ipv6Addr::from_bits(address.to_bits() & (u128::MAX << 64)).into()
            }
        }
    }

    /// The line: `from <address>`, spaces, and a line break as its last byte.
    pub fn line(self) -> [u8; LINE] {
        let mut line = [b' '; LINE];
        // The longest address has 45 characters.
        let text = format!("{START}{}", self.0);
        line[..text.len()].copy_from_slice(text.as_bytes());
        line[LINE - 1] = b'\n';
        line
    }

    /// The address in a line, only when [`Caller::line`] would write the same.
    pub fn read(line: &[u8; LINE]) -> Result<Caller, NotTheLine> {
        let text = std::str::from_utf8(line).map_err(|_| NotTheLine)?;
        let address = text.strip_prefix(START).ok_or(NotTheLine)?;
        let address = address.trim_end().parse().map_err(|_| NotTheLine)?;
        let caller = Caller::new(address);
        if caller.line() == *line {
            Ok(caller)
        } else {
            Err(NotTheLine)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn caller(text: &str) -> Caller {
        Caller::new(text.parse().unwrap())
    }

    fn line_of(text: &str) -> [u8; LINE] {
        let mut line = [b' '; LINE];
        line[..text.len()].copy_from_slice(text.as_bytes());
        line[LINE - 1] = b'\n';
        line
    }

    #[test]
    fn a_line_gives_back_the_address_it_was_made_from() {
        for text in [
            "0.0.0.0",
            "127.0.0.1",
            "255.255.255.255",
            "::",
            "::1",
            "2001:db8::7",
            "ffff:ffff:ffff:ffff:ffff:ffff:ffff:ffff",
        ] {
            let line = caller(text).line();
            assert_eq!(line, line_of(&format!("from {text}")));
            let read = Caller::read(&line).unwrap();
            assert_eq!(read.address(), text.parse::<IpAddr>().unwrap());
        }
    }

    #[test]
    fn an_ipv4_address_in_ipv6_form_is_the_ipv4_one() {
        let mapped = caller("::ffff:192.0.2.7");
        assert!(mapped == caller("192.0.2.7"));
        assert_eq!(mapped.line(), line_of("from 192.0.2.7"));
    }

    // Harm: one machine takes as many places as it has addresses.
    #[test]
    fn a_machine_is_counted_by_its_ipv4_address_or_its_64() {
        let network = |text| caller(text).network();
        assert_eq!(network("192.0.2.7"), network("::ffff:192.0.2.7"));
        assert_ne!(network("192.0.2.7"), network("192.0.2.8"));
        let one = network("2001:db8:0:1::7");
        assert_eq!(one, network("2001:db8:0:1:ffff:ffff:ffff:ffff"));
        assert_ne!(one, network("2001:db8:0:2::7"));
    }

    #[test]
    fn a_line_in_any_other_form_is_none() {
        let good = line_of("from 192.0.2.7");
        assert!(Caller::read(&good).is_ok());
        let mut no_break = good;
        no_break[LINE - 1] = b' ';
        let mut early_break = good;
        early_break[20] = b'\n';
        let mut no_text = good;
        no_text[30] = 0xff;
        for line in [
            no_break,
            early_break,
            no_text,
            [0; LINE],
            [b' '; LINE],
            line_of(""),
            line_of("from "),
            line_of("from  192.0.2.7"),
            line_of("From 192.0.2.7"),
            line_of("from 192.0.2.7 x"),
            line_of("from 192.0.2.7:80"),
            line_of("from ::ffff:192.0.2.7"),
            line_of("from 2001:DB8::7"),
            line_of("from 2001:db8:0::7"),
            line_of("from fe80::1%eth0"),
            // A TLS hello in its place.
            line_of("\u{16}\u{3}\u{1}"),
        ] {
            assert_eq!(Caller::read(&line), Err(NotTheLine));
        }
    }

    #[test]
    fn the_address_is_not_in_its_debug() {
        assert_eq!(format!("{:?}", caller("192.0.2.7")), "Caller(..)");
    }

    #[test]
    fn each_side_has_room_for_what_the_other_brings() {
        const {
            assert!(SPARES <= WAITING_MOST);
            assert!(SERVER_PLACES < FRONT_PLACES);
        }
    }
}
