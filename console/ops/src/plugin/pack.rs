//! The first reading of a git pack a stranger could have made, for
//! `tehas plugin take`: its bytes go to a file while its objects are counted
//! and unpacked to nowhere, and the first limit passed ends it. So git is
//! given only a pack whose sizes are known. What the objects are, and that
//! they are whole, is git's to say after.

use std::io::{self, BufRead, ErrorKind, Read, Write};
use zlib_rs::{Inflate, InflateFlush, Status};

/// The limits of host/docs/contract.md, "Amended for 2.3": a later 2.x may
/// raise one and lowers none.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// The bytes of the pack.
    pub pack: u64,
    /// The bytes of one object unpacked.
    pub object: u64,
    /// The bytes of all of them unpacked.
    pub unpacked: u64,
    pub objects: u32,
}

pub const LIMITS: Limits = Limits {
    pack: 64 << 20,
    object: 32 << 20,
    unpacked: 256 << 20,
    objects: 100_000,
};

/// Why a pack was not taken.
#[derive(Debug, PartialEq, Eq)]
pub enum Stop {
    /// The pack's own fault: the same one is refused again.
    Refused(String),
    /// The host's: the pack was not judged.
    Host(String),
    /// The time was over: the pack was not judged.
    Late,
}

fn refused<T>(why: impl Into<String>) -> Result<T, Stop> {
    Err(Stop::Refused(why.into()))
}

const CUT: &str = "the pack ends before its last object";

/// The pack as it comes in: what is used of it is written to `to`.
struct Tee<'a> {
    from: &'a mut dyn Read,
    to: &'a mut dyn Write,
    buf: Vec<u8>,
    at: usize,
    end: usize,
    /// The bytes read so far, and the most of them.
    read: u64,
    max: u64,
    /// Why a read of this side failed: a reader passes on an [`io::Error`]
    /// alone.
    stop: Option<Stop>,
}

impl Tee<'_> {
    fn fail(&mut self, stop: Stop) -> io::Error {
        self.stop = Some(stop);
        io::Error::other("stopped")
    }

    /// Why a read failed: this side's own reason, or the pack's.
    fn why(&mut self) -> Stop {
        let cut = || Stop::Refused(CUT.to_string());
        self.stop.take().unwrap_or_else(cut)
    }

    fn exact<const N: usize>(&mut self) -> Result<[u8; N], Stop> {
        let mut b = [0; N];
        match self.read_exact(&mut b) {
            Ok(()) => Ok(b),
            Err(_) => Err(self.why()),
        }
    }

    /// How many bytes were used so far.
    fn used(&self) -> u64 {
        self.read - (self.end - self.at) as u64
    }

    fn byte(&mut self) -> Result<u8, Stop> {
        self.exact::<1>().map(|[b]| b)
    }
}

impl BufRead for Tee<'_> {
    fn fill_buf(&mut self) -> io::Result<&[u8]> {
        if self.at == self.end {
            let n = loop {
                match self.from.read(&mut self.buf) {
                    Ok(n) => break n,
                    Err(e) if e.kind() == ErrorKind::Interrupted => {}
                    Err(e) if e.kind() == ErrorKind::TimedOut => return Err(self.fail(Stop::Late)),
                    Err(e) => {
                        let why = format!("the pack could not be read: {e}");
                        return Err(self.fail(Stop::Host(why)));
                    }
                }
            };
            self.read += n as u64;
            if self.read > self.max {
                let why = format!("the pack is larger than {} bytes", self.max);
                return Err(self.fail(Stop::Refused(why)));
            }
            (self.at, self.end) = (0, n);
            if let Err(e) = self.to.write_all(&self.buf[..n]) {
                let why = format!("the pack could not be written: {e}");
                return Err(self.fail(Stop::Host(why)));
            }
        }
        Ok(&self.buf[self.at..self.end])
    }

    fn consume(&mut self, n: usize) {
        self.at = (self.at + n).min(self.end);
    }
}

impl Read for Tee<'_> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        let got = self.fill_buf()?;
        let n = got.len().min(out.len());
        out[..n].copy_from_slice(&got[..n]);
        self.consume(n);
        Ok(n)
    }
}

/// An object's kind and the size its data unpacks to: four bits of the size
/// in the first byte, then seven in each.
fn entry(tee: &mut Tee) -> Result<(u8, u64), Stop> {
    let mut b = tee.byte()?;
    let kind = (b >> 4) & 7;
    let mut size = u64::from(b & 15);
    let mut shift = 4;
    while b & 128 != 0 {
        b = tee.byte()?;
        size |= part(b, shift)?;
        shift += 7;
    }
    Ok((kind, size))
}

/// Seven bits of a size at their place. No size within a limit has a bit
/// past the 56th.
fn part(b: u8, shift: u32) -> Result<u64, Stop> {
    if shift > 49 {
        return refused("an object's size is longer than any limit");
    }
    Ok(u64::from(b & 127) << shift)
}

/// The most bytes the two sizes at the start of a delta take.
const SIZES: usize = 20;

/// The second size at the start of a delta: what it makes. The first is its
/// base's.
fn makes(delta: &[u8]) -> Result<u64, Stop> {
    let mut bytes = delta.iter();
    let mut size = 0;
    for _ in 0..2 {
        size = 0;
        let mut shift = 0;
        loop {
            let Some(b) = bytes.next() else {
                return refused("an object made from another one is cut short");
            };
            size |= part(*b, shift)?;
            shift += 7;
            if b & 128 == 0 {
                break;
            }
        }
    }
    Ok(size)
}

/// Unpack one object of `size` bytes to nowhere. Ok: its first bytes, as many
/// as the sizes of a delta take. zlib-rs and not flate2's own decoder, which
/// builds its tables anew for each block: a pack of empty ones takes it
/// minutes.
fn unpack(tee: &mut Tee, z: &mut Inflate, size: u64, buf: &mut [u8]) -> Result<Vec<u8>, Stop> {
    let mut first = Vec::with_capacity(SIZES);
    z.reset(true);
    loop {
        let packed = match tee.fill_buf() {
            Ok(packed) => packed,
            Err(_) => return Err(tee.why()),
        };
        let (used, made) = (z.total_in(), z.total_out());
        let Ok(done) = z.decompress(packed, buf, InflateFlush::NoFlush) else {
            return refused("an object is damaged");
        };
        let used = (z.total_in() - used) as usize;
        tee.consume(used);
        if z.total_out() > size {
            return refused("an object is longer than the pack says");
        }
        let n = (z.total_out() - made) as usize;
        let more = (SIZES - first.len()).min(n);
        first.extend_from_slice(&buf[..more]);
        if done == Status::StreamEnd {
            break;
        }
        // The end of the pack, or a decoder that would stand still for ever.
        if used == 0 && n == 0 {
            return refused(CUT);
        }
    }
    if z.total_out() < size {
        return refused("an object is shorter than the pack says");
    }
    Ok(first)
}

/// Copy the pack from `from` to `to` and count it. Ok: how many objects it
/// says it holds, each within the limits and none cut short.
pub fn copy(from: &mut dyn Read, to: &mut dyn Write, limits: &Limits) -> Result<u32, Stop> {
    let mut tee = Tee {
        from,
        to,
        buf: vec![0; 64 << 10],
        at: 0,
        end: 0,
        read: 0,
        max: limits.pack,
        stop: None,
    };
    let [p, a, c, k, v0, v1, v2, v3] = tee.exact()?;
    if [p, a, c, k] != *b"PACK" || !matches!([v0, v1, v2, v3], [0, 0, 0, 2 | 3]) {
        return refused("this is no git pack");
    }
    let objects = u32::from_be_bytes(tee.exact()?);
    if objects > limits.objects {
        return refused(format!(
            "the pack holds {objects} objects, over the {} allowed",
            limits.objects
        ));
    }
    let mut unpacked = 0;
    let mut buf = vec![0; 64 << 10];
    // The largest window, as git allows.
    let mut z = Inflate::new(true, 15);
    for _ in 0..objects {
        let (kind, size) = entry(&mut tee)?;
        within(size, limits)?;
        match kind {
            1..=4 => {}
            // A base by how far back it is, or by its name.
            6 => while tee.byte()? & 128 != 0 {},
            7 => {
                tee.exact::<20>()?;
            }
            _ => return refused("an object is of no kind git has"),
        }
        let start = tee.used();
        let first = unpack(&mut tee, &mut z, size, &mut buf)?;
        // Blocks that hold nothing cost git time at every later read, and
        // its clean-up keeps them.
        if tee.used() - start > size + size / 8 + 64 {
            return refused("an object is padded with blocks that hold nothing");
        }
        let made = if kind < 6 { size } else { makes(&first)? };
        within(made, limits)?;
        // A delta can be longer than what it makes.
        unpacked += made.max(size);
        if unpacked > limits.unpacked {
            return refused(format!(
                "the pack unpacks to more than {} bytes",
                limits.unpacked
            ));
        }
    }
    // The pack's own sum, which git checks.
    tee.exact::<20>()?;
    match tee.fill_buf().map(<[u8]>::is_empty) {
        Ok(true) => Ok(objects),
        Ok(false) => refused("there is more after the pack's end"),
        Err(_) => Err(tee.why()),
    }
}

fn within(size: u64, limits: &Limits) -> Result<(), Stop> {
    if size > limits.object {
        return refused(format!(
            "an object unpacks to {size} bytes, over the {} allowed",
            limits.object
        ));
    }
    Ok(())
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use flate2::{write::ZlibEncoder, Compression};

    pub const BLOB: u8 = 3;
    const BY_NAME: u8 = 7;

    /// A size as a delta writes it.
    fn varint(mut n: u64) -> Vec<u8> {
        let mut out = Vec::new();
        while n > 127 {
            out.push((n & 127) as u8 | 128);
            n >>= 7;
        }
        out.push(n as u8);
        out
    }

    /// One entry that says `size` and holds `data`.
    fn entry_of(kind: u8, size: u64, base: &[u8], data: &[u8]) -> Vec<u8> {
        let low = (kind << 4) | (size & 15) as u8;
        let mut out = vec![low];
        if size > 15 {
            out[0] |= 128;
            out.extend(varint(size >> 4));
        }
        out.extend(base);
        let mut z = ZlibEncoder::new(Vec::new(), Compression::best());
        z.write_all(data).unwrap();
        out.extend(z.finish().unwrap());
        out
    }

    fn pack_of(says: u32, entries: &[Vec<u8>]) -> Vec<u8> {
        let mut out = b"PACK\0\0\0\x02".to_vec();
        out.extend(says.to_be_bytes());
        out.extend(entries.concat());
        out.extend([0; 20]);
        out
    }

    fn blob(n: usize) -> Vec<u8> {
        entry_of(BLOB, n as u64, &[], &vec![0; n])
    }

    /// A delta by its base's name that says it makes `n` bytes.
    fn delta(n: u64) -> Vec<u8> {
        let data = [varint(1), varint(n), vec![1, 0]].concat();
        entry_of(BY_NAME, data.len() as u64, &[7; 20], &data)
    }

    /// The slowest padding the rule leaves room for, in a pack near its limit: a
    /// decoder that builds its tables for each block takes three minutes here,
    /// and this one seconds.
    #[test]
    fn padding_within_the_rule_costs_no_time() {
        const SIZE: usize = 1 << 20;
        let plain = entry_of(BLOB, SIZE as u64, &[], &vec![0; SIZE]);
        // The size takes four bytes, then the two of zlib's header.
        let (head, data) = plain.split_at(6);
        let mut padded = head.to_vec();
        // Four empty blocks of ten bits each: not the last, the fixed table,
        // and its end.
        let four = [0b0000_0010, 0b0000_1000, 0b0010_0000, 0b1000_0000, 0];
        padded.extend(four.repeat((SIZE + SIZE / 8 - data.len()) / 5));
        padded.extend(data);
        let pack = pack_of(56, &vec![padded; 56]);
        let start = std::time::Instant::now();
        let got = copy(&mut &pack[..], &mut io::sink(), &LIMITS);
        assert_eq!(got, Ok(56));
        assert!(start.elapsed().as_secs() < 60, "{:?}", start.elapsed());
    }

    const SMALL: Limits = Limits {
        pack: 4096,
        object: 1000,
        unpacked: 2500,
        objects: 5,
    };

    fn read(pack: &[u8]) -> (Result<u32, Stop>, Vec<u8>) {
        let mut to = Vec::new();
        let got = copy(&mut &pack[..], &mut to, &SMALL);
        (got, to)
    }

    fn why(pack: &[u8]) -> String {
        match read(pack).0 {
            Err(Stop::Refused(why)) => why,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_pack_at_each_limit_is_copied_byte_for_byte() {
        for entries in [
            vec![],
            vec![blob(1000), blob(1000), blob(500)],
            vec![blob(1), blob(2), blob(3), blob(4), blob(5)],
            vec![blob(1000), delta(1000)],
        ] {
            let pack = pack_of(entries.len() as u32, &entries);
            let (got, to) = read(&pack);
            assert_eq!(got, Ok(entries.len() as u32));
            assert_eq!(to, pack);
        }
    }

    #[test]
    fn each_limit_refuses_one_over_it_by_its_name() {
        for (entries, says) in [
            (
                vec![blob(1001)],
                "an object unpacks to 1001 bytes, over the 1000",
            ),
            (
                vec![blob(1), delta(1001)],
                "an object unpacks to 1001 bytes, over the 1000",
            ),
            (
                vec![blob(1000), blob(1000), blob(501)],
                "the pack unpacks to more than 2500",
            ),
            (
                vec![blob(1000), delta(1000), delta(501)],
                "the pack unpacks to more than 2500",
            ),
            (vec![blob(1); 6], "the pack holds 6 objects, over the 5"),
        ] {
            let got = why(&pack_of(entries.len() as u32, &entries));
            assert!(got.starts_with(says), "{got}");
        }
        let mut n = 1_u32;
        let noise: Vec<u8> = (0..5000)
            .map(|_| {
                n = n.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (n >> 24) as u8
            })
            .collect();
        let five: Vec<_> = noise
            .chunks(1000)
            .map(|c| entry_of(BLOB, 1000, &[], c))
            .collect();
        let tight = Limits {
            unpacked: 9000,
            ..SMALL
        };
        let got = copy(&mut &pack_of(5, &five)[..], &mut Vec::new(), &tight);
        assert_eq!(got, refused("the pack is larger than 4096 bytes"));
    }

    /// The limits stop the reading: what comes after is not asked for.
    #[test]
    fn nothing_is_read_past_the_limit_that_ends_it() {
        struct Endless(u64);
        impl Read for Endless {
            fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
                self.0 += out.len() as u64;
                out.fill(0);
                Ok(out.len())
            }
        }
        let head = pack_of(1, &[entry_of(BLOB, 1000, &[], &vec![0; 1 << 20])]);
        let mut rest = Endless(0);
        let mut to = Vec::new();
        let got = copy(
            &mut (&head[..head.len() - 20]).chain(&mut rest),
            &mut to,
            &SMALL,
        );
        assert_eq!(got, refused("an object is longer than the pack says"));
        assert_eq!(rest.0, 0);
    }

    #[test]
    fn a_pack_that_is_cut_damaged_or_padded_is_refused_for_that() {
        let whole = pack_of(2, &[blob(100), delta(100)]);
        for at in 0..whole.len() {
            assert_eq!(why(&whole[..at]), CUT, "cut at {at}");
        }
        assert_eq!(
            why(&[&whole[..], b"x"].concat()),
            "there is more after the pack's end"
        );
        assert_eq!(why(b"PACK\0\0\0\x04\0\0\0\0"), "this is no git pack");
        assert_eq!(why(b"GIF89a, not a pack"), "this is no git pack");
        let short = pack_of(1, &[entry_of(BLOB, 9, &[], b"four")]);
        assert_eq!(why(&short), "an object is shorter than the pack says");
        let none = pack_of(1, &[entry_of(5, 4, &[], b"four")]);
        assert_eq!(why(&none), "an object is of no kind git has");
        let mut bad = pack_of(1, &[blob(100)]);
        bad[14] ^= 0xff;
        assert_eq!(why(&bad), "an object is damaged");
        let endless = pack_of(1, &[vec![0xff; 40]]);
        assert_eq!(why(&endless), "an object's size is longer than any limit");
        // Twenty empty blocks before the data.
        let mut padded = entry_of(BLOB, 4, &[], &[]);
        padded.truncate(1);
        padded.extend([0x78, 0x01]);
        padded.extend([0, 0, 0, 0xff, 0xff].repeat(20));
        padded.extend([1, 4, 0, 0xfb, 0xff]);
        padded.extend(b"four");
        padded.extend([0x04, 0x45, 0x01, 0xbd]);
        let padded = pack_of(1, &[padded]);
        assert_eq!(
            why(&padded),
            "an object is padded with blocks that hold nothing"
        );
        let bare = pack_of(1, &[entry_of(BY_NAME, 1, &[7; 20], &[1])]);
        assert_eq!(why(&bare), "an object made from another one is cut short");
    }

    #[test]
    fn a_failure_of_the_host_and_the_end_of_the_time_are_not_the_packs() {
        struct Fails(ErrorKind);
        impl Read for Fails {
            fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
                Err(self.0.into())
            }
        }
        impl Write for Fails {
            fn write(&mut self, _: &[u8]) -> io::Result<usize> {
                Err(self.0.into())
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        let pack = pack_of(1, &[blob(100)]);
        // In the head, inside an object and in the sum at the end.
        for at in [3, 20, pack.len() - 5] {
            let mut from = (&pack[..at]).chain(Fails(ErrorKind::TimedOut));
            assert_eq!(copy(&mut from, &mut Vec::new(), &SMALL), Err(Stop::Late));
            let mut from = (&pack[..at]).chain(Fails(ErrorKind::BrokenPipe));
            let got = copy(&mut from, &mut Vec::new(), &SMALL);
            assert!(matches!(got, Err(Stop::Host(_))), "{got:?}");
        }
        let got = copy(&mut &pack[..], &mut Fails(ErrorKind::StorageFull), &SMALL);
        assert!(matches!(got, Err(Stop::Host(_))), "{got:?}");
    }
}
