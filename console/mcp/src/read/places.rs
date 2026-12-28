//! Who has a place at the server ("Limits of the server" in the
//! specification). A plain structure without a clock or a socket: the caller
//! closes the connection that has to go.
//!
//! Every connection starts as one that has shown no good key. Such ones have
//! two pools: 32 places for anyone, and 16 more for the networks that a good
//! key came from before, so a flood from many addresses does not push out a
//! reader that is known. A good key takes a connection out of them, to one of
//! the 32 places of the readers.

use super::refusal::Refusal;
use std::collections::VecDeque;
use std::net::IpAddr;

/// Connections of anyone that have shown no good key.
const STRANGERS: usize = 32;
/// The same, from a network that a good key came from.
const KEPT: usize = 16;
/// Connections with a good key.
const READERS: usize = 32;
/// Of these for one key.
const OF_ONE_KEY: usize = 8;
/// The networks that are remembered.
const NETWORKS: usize = 64;

const _: () = assert!(STRANGERS + KEPT + READERS == tehas_core::read_front::SERVER_PLACES);

#[derive(Debug, PartialEq, Eq)]
enum Pool {
    Strangers,
    Kept,
    /// By the id of the key.
    Readers(String),
}

struct Place {
    ticket: u64,
    network: IpAddr,
    pool: Pool,
}

#[derive(Default)]
pub(super) struct Places {
    last: u64,
    /// The oldest first.
    taken: Vec<Place>,
    /// The networks of good keys, the latest last.
    known: VecDeque<IpAddr>,
}

impl Places {
    /// A place for a connection from `network`, and the ticket of the one
    /// that has to go for it: the oldest of the network with the most places
    /// in that pool, the new one counted.
    pub(super) fn enter(&mut self, network: IpAddr) -> (u64, Option<u64>) {
        let (pool, most) = if self.known.contains(&network) {
            (Pool::Kept, KEPT)
        } else {
            (Pool::Strangers, STRANGERS)
        };
        let here = |p: &&Place| p.pool == pool;
        let out = (self.taken.iter().filter(here).count() >= most).then(|| {
            let of = |one: IpAddr| {
                let old = self.taken.iter().filter(here);
                old.filter(|p| p.network == one).count() + usize::from(one == network)
            };
            let most = self.taken.iter().filter(here).map(|p| of(p.network)).max();
            let mut old = self.taken.iter().filter(here);
            old.find(|p| Some(of(p.network)) == most).map(|p| p.ticket)
        });
        let out = out.flatten();
        if let Some(out) = out {
            self.leave(out);
        }
        self.last += 1;
        self.taken.push(Place {
            ticket: self.last,
            network,
            pool,
        });
        (self.last, out)
    }

    /// The connection has shown the good key `id`: it takes a reader's place,
    /// and its network is remembered. Refused, it stays where it is.
    pub(super) fn admit(&mut self, ticket: u64, id: &str) -> Result<(), Refusal> {
        let readers = || {
            self.taken.iter().filter_map(|p| match &p.pool {
                Pool::Readers(id) => Some(id),
                _ => None,
            })
        };
        let full = if readers().filter(|one| *one == id).count() >= OF_ONE_KEY {
            Some(Refusal::TooMany)
        } else if readers().count() >= READERS {
            Some(Refusal::Busy)
        } else {
            None
        };
        // One that had to go has no place any more, and its answer no reader.
        let place = self.taken.iter_mut().find(|p| p.ticket == ticket);
        let place = place.ok_or(Refusal::Busy)?;
        self.known.retain(|one| *one != place.network);
        self.known.push_back(place.network);
        if self.known.len() > NETWORKS {
            self.known.pop_front();
        }
        match full {
            Some(why) => Err(why),
            None => {
                place.pool = Pool::Readers(id.to_string());
                Ok(())
            }
        }
    }

    pub(super) fn leave(&mut self, ticket: u64) {
        self.taken.retain(|p| p.ticket != ticket);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::Ipv4Addr;

    fn net(n: u32) -> IpAddr {
        IpAddr::V4(Ipv4Addr::from_bits(n))
    }

    /// What a reader meets at a flood, in time that is counted and not waited
    /// for. The reader asks once a second. Its key comes one round trip after
    /// its place, and it is in when the place is still its own.
    struct Flood {
        a_second: u64,
        round_trip: u64,
        network: fn(u32) -> IpAddr,
        /// The server has seen the reader before each of its tries.
        is_known: bool,
    }

    impl Flood {
        /// How many of the reader's 20 tries are in.
        fn lets_in(&self) -> usize {
            let me = net(1);
            let mut places = Places::default();
            let (mut mine, mut strangers, mut reads) = (None, 0, 0);
            for ms in 0..20_000 {
                let by_now = (ms + 1) * self.a_second / 1000;
                while u64::from(strangers) < by_now {
                    strangers += 1;
                    let (_, out) = places.enter((self.network)(strangers));
                    mine = mine.filter(|_| out != mine);
                }
                if ms % 1000 == 500 {
                    places.known = VecDeque::from_iter(self.is_known.then_some(me));
                    mine = Some(places.enter(me).0);
                }
                if ms % 1000 == 500 + self.round_trip {
                    if let Some(ticket) = mine.take() {
                        places.admit(ticket, "a").unwrap();
                        places.leave(ticket);
                        reads += 1;
                    }
                }
            }
            reads
        }
    }

    // The three floods of the specification, without the network. Harm:
    // anyone who reaches the port hides the factory from its owner.
    #[test]
    fn a_reader_gets_in_at_the_first_try_through_each_flood() {
        let of_many = |n| net(1000 + n);
        let many = Flood {
            a_second: 100,
            round_trip: 200,
            network: of_many,
            is_known: false,
        };
        assert_eq!(many.lets_in(), 20);
        let one = Flood {
            a_second: 1000,
            round_trip: 80,
            network: |_| net(2),
            is_known: false,
        };
        assert_eq!(one.lets_in(), 20);
        let more = |is_known| Flood {
            a_second: 1000,
            round_trip: 80,
            network: of_many,
            is_known,
        };
        assert_eq!(more(true).lets_in(), 20);
        // The bound is real: one not seen before does not get in at all.
        assert_eq!(more(false).lets_in(), 0);
    }

    #[test]
    fn room_is_made_by_the_oldest_of_the_network_with_the_most() {
        let mut places = Places::default();
        let first: Vec<u64> = (0..STRANGERS as u32 - 2)
            .map(|n| places.enter(net(n)).0)
            .collect();
        let two = [places.enter(net(500)).0, places.enter(net(500)).0];
        assert_eq!(places.enter(net(900)).1, Some(two[0]));
        // Each has one now but the new one, which has two.
        assert_eq!(places.enter(net(900)).1.map(|t| t > two[1]), Some(true));
        // Each has one: the oldest of all goes.
        assert_eq!(places.enter(net(901)).1, Some(first[0]));
        places.leave(first[5]);
        assert_eq!(places.enter(net(902)).1, None);
        assert_eq!(places.taken.len(), STRANGERS);
    }

    #[test]
    fn a_key_has_eight_places_and_all_keys_have_32() {
        let mut places = Places::default();
        let reads = |places: &mut Places, id: &str| {
            let ticket = places.enter(net(1)).0;
            (ticket, places.admit(ticket, id))
        };
        let mut tickets = Vec::new();
        for key in ["a", "b", "c"] {
            for _ in 0..OF_ONE_KEY {
                let (ticket, said) = reads(&mut places, key);
                assert_eq!(said, Ok(()));
                tickets.push(ticket);
            }
            let (ticket, said) = reads(&mut places, key);
            assert_eq!(said, Err(Refusal::TooMany));
            places.leave(ticket);
        }
        for key in ["d", "e", "f", "g", "h", "i", "j", "k"] {
            assert_eq!(reads(&mut places, key).1, Ok(()));
        }
        let (ticket, said) = reads(&mut places, "l");
        assert_eq!(said, Err(Refusal::Busy));
        assert_eq!(reads(&mut places, "a").1, Err(Refusal::TooMany));
        places.leave(tickets[0]);
        assert_eq!(places.admit(ticket, "l"), Ok(()));
        // The one that got the last place is out of the strangers' pool.
        assert!(!places
            .taken
            .iter()
            .any(|p| p.ticket == ticket && p.pool == Pool::Kept));
    }

    #[test]
    fn a_connection_that_had_to_go_gets_no_place() {
        let mut places = Places::default();
        let first = places.enter(net(1)).0;
        for _ in 0..STRANGERS {
            places.enter(net(1));
        }
        assert_eq!(places.admit(first, "a"), Err(Refusal::Busy));
        assert!(places.known.is_empty());
    }

    #[test]
    fn the_last_64_networks_of_good_keys_are_known() {
        let mut places = Places::default();
        let mut reads = |n: u32| {
            let ticket = places.enter(net(n)).0;
            places.admit(ticket, "a").unwrap();
            places.leave(ticket);
        };
        (0..NETWORKS as u32).for_each(&mut reads);
        // Seen again, 0 is the latest, and 1 goes for the next.
        reads(0);
        reads(1000);
        assert_eq!(places.known.len(), NETWORKS);
        assert!(places.known.contains(&net(0)) && !places.known.contains(&net(1)));
    }
}
