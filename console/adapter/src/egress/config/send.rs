//! One request out through the upstream, and its answer back (plugin
//! spec 5.2, 10.4): its own connection to an address core resolved for
//! the upstream's name, a handshake the pinned verifier takes, one
//! HTTP/1.1 exchange, and the connection dropped. Each send runs on a
//! runtime of its own, which drops with it: no task, socket or timer
//! outlives the call, and nothing is shared between passes.
//!
//! Every check of the request comes before a socket opens, so a refusal
//! is `Sent::No`. After the first byte of the request reached the
//! connection every fault is `Sent::Maybe`. The wire reads no status for
//! meaning and follows nothing: the gate folds the upstream's error
//! header and decides redirects.
//!
//! Headers keep their order by name, as the header map holds them: each
//! name where it first came, and the values of a name that came more than
//! once together, in the order they came. An answer's headers come back
//! so, and a request's go out so: a name the adapter repeats around
//! another goes out grouped.

use std::error::Error as StdError;
use std::io::{self, Read as _};
use std::net::{IpAddr, SocketAddr};
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use flate2::read::MultiGzDecoder;
use http_body_util::{BodyExt, Full};
use hyper::body::Bytes;
use hyper::header::{HeaderName, HeaderValue};
use hyper::{HeaderMap, Method, Request, Uri, Version};
use hyper_util::rt::TokioIo;
use rustls::pki_types::ServerName;
use rustls::{AlertDescription, ClientConfig};
use tehas_adapter_api::caller::SINK_QUIET;
use tehas_adapter_api::http::grant::Credential;
use tehas_adapter_api::http::wire::{dns_name, unservable, Cause, Fault, Incoming, Outgoing, Wire};
use tehas_ports::{json::write, Sent};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::net::TcpStream;
use tokio_rustls::TlsConnector;

use super::app::App;
use super::mint::{Mint, Word};
use super::signin::SignIn;
use super::{Inner, Upstream, ALPN, CONNECT_MAX, HEADERS_MAX, HEAD_MAX, REQUEST_MAX};

/// The `User-Agent` of a request whose adapter named none: the upstream
/// forwards the one it is given and adds none, and a supplier may refuse
/// a request without one.
const AGENT: &str = "tehas-adapter";

/// The longest port method the upstream is told of.
const CALL_MAX: usize = 128;

/// The whole bounds this client's fixed table names, each with the one
/// scope word its request carries. A bound is taken pair for pair, in
/// order: a list that only covers one of these, or whose nearest this
/// one is, is not it. The writer's bound, the agent's, the session's, the
/// supervisor's lend, a cycle's issue writes, the adapter's reads and the
/// files reads are the only bounds the road knows; the table stands here
/// whole so the refusals can read it too. The gateway spells the same words
/// in a test of its own, and the same lists but for the agent's, for which it
/// lends Pull requests read.
pub(super) const SCOPES: &[(&str, &[(&str, &str)])] = &[
    (
        "full",
        &[
            ("contents", "write"),
            ("issues", "write"),
            ("pull_requests", "write"),
            ("metadata", "read"),
            ("actions", "read"),
            ("checks", "read"),
            ("statuses", "read"),
        ],
    ),
    (
        "agent",
        &[
            ("contents", "read"),
            ("issues", "write"),
            ("pull_requests", "write"),
            ("metadata", "read"),
            ("actions", "read"),
            ("checks", "read"),
            ("statuses", "read"),
        ],
    ),
    (
        "session",
        &[
            ("contents", "write"),
            ("pull_requests", "write"),
            ("issues", "read"),
        ],
    ),
    (
        "cycle-lend",
        &[
            ("contents", "write"),
            ("pull_requests", "write"),
            ("issues", "read"),
            ("actions", "read"),
            ("checks", "read"),
            ("statuses", "read"),
        ],
    ),
    ("cycle-issues", &[("issues", "write"), ("metadata", "read")]),
    (
        "read",
        &[
            ("contents", "read"),
            ("pull_requests", "read"),
            ("issues", "read"),
        ],
    ),
    (
        "read",
        &[
            ("contents", "read"),
            ("issues", "read"),
            ("pull_requests", "read"),
        ],
    ),
    (FILES, &[("contents", "read")]),
];

/// The word of the files reads: a mint's alone, on no port call.
const FILES: &str = "files";

/// The adapter header names the wire never sends: the request's framing,
/// its upgrade, the upstream's own words, a credential and what names a
/// hop. The prefixes below are refused too.
const REFUSED: &[&str] = &[
    "host",
    "connection",
    "keep-alive",
    "te",
    "trailer",
    "transfer-encoding",
    "upgrade",
    "http2-settings",
    "expect",
    "content-length",
    "accept-encoding",
    "authorization",
    "cookie",
    "idempotency-key",
    "forwarded",
];

/// The adapter header name prefixes the wire never sends.
const REFUSED_PREFIXES: &[&str] = &["proxy-", "tehas-", "x-forwarded-"];

/// One destination of a request, whichever way out it goes: the name
/// the handshake shows, the port to dial, and the client config that
/// holds. Both wires build one, so the connection, the handshake, the
/// one exchange and the answer read are this client's one code.
pub(crate) struct Dial {
    pub(crate) name: ServerName<'static>,
    pub(crate) port: u16,
    pub(crate) tls: Arc<ClientConfig>,
}

impl From<&Inner> for Dial {
    fn from(inner: &Inner) -> Dial {
        Dial {
            name: inner.name.clone(),
            port: inner.port,
            tls: inner.tls.clone(),
        }
    }
}

/// What the answer said before its body was read: its status and
/// headers, whether it is gzip, and the address it came from.
struct Answered {
    status: u16,
    headers: Vec<(String, String)>,
    gzip: bool,
    body: Vec<u8>,
    peer: IpAddr,
}

/// The caller's writer a sink's 200 body streams into, with the port's
/// own bound on the bytes. What is written stays written: a read cut
/// short by the bound, by a silence or by a fault of the writer leaves
/// its bytes behind, and the answer the gate is given says so.
pub(crate) struct Sink<'a> {
    pub(crate) into: &'a mut dyn std::io::Write,
    pub(crate) limit: u64,
    /// The bytes passed on so far.
    pub(crate) written: u64,
}

impl Sink<'_> {
    /// Takes `data` if the bound allows it: false where the body has
    /// passed its bound, and a refusal of the writer both come back as
    /// a fault of the stream.
    fn give(&mut self, data: &[u8]) -> Result<(), Fault> {
        if self.written.saturating_add(data.len() as u64) > self.limit {
            return Err(Fault::TooLarge);
        }
        self.into
            .write_all(data)
            .map_err(|_| Fault::Unavailable(Sent::Maybe))?;
        self.written += data.len() as u64;
        Ok(())
    }
}

impl Wire for Upstream {
    fn send(&mut self, out: &Outgoing<'_>) -> Result<Incoming, Fault> {
        let inner = &*self.0;
        if !inner.in_dates() {
            return Err(Fault::Upstream(Sent::No, Cause::CertificateExpired));
        }
        inner.narrow.sent(out, |out| {
            let request = head(inner, out, (inner.clock)(), false)?;
            let addresses = resolved_addresses(inner, out.resolved)?;
            answered(
                &Dial::from(inner),
                request,
                out.deadline,
                out.answer,
                addresses,
            )
        })
    }

    /// A sink's request: as `send`, save that the body of a 200 answer
    /// goes into the caller's writer as its frames come, each frame
    /// given no more time to arrive than [`SINK_QUIET`], and the whole
    /// of it held to the port's `limit` rather than to the answer cap
    /// the gate names. A head that is not a 200 is read whole, as any
    /// other answer, and comes back whole for the gate to fold or
    /// follow. A gzipped 200 is the one answer that cannot stream:
    /// gzip must be taken apart whole before its first byte is of any
    /// use, so it is read whole, inflated under the gate's answer cap
    /// (never the caller's `limit`, which must not steer host
    /// allocation), and written under that same `limit` as any other
    /// sink byte.
    fn send_into(
        &mut self,
        out: &Outgoing<'_>,
        limit: u64,
        into: &mut dyn std::io::Write,
    ) -> Result<Incoming, Fault> {
        let inner = &*self.0;
        if !inner.in_dates() {
            return Err(Fault::Upstream(Sent::No, Cause::CertificateExpired));
        }
        inner.narrow.sent(out, |out| {
            let request = head(inner, out, (inner.clock)(), true)?;
            let addresses = resolved_addresses(inner, out.resolved)?;
            streamed_to(
                &Dial::from(inner),
                request,
                out.deadline,
                out.answer,
                limit,
                addresses,
                &mut *into,
            )
        })
    }

    fn upstream(&self) -> bool {
        true
    }
}

/// One formed request's connection, handshake, one exchange and answer
/// read to `cap`, on a runtime of its own that drops with it: the gate's
/// calls go through here, and so does the cycle mint's request of the
/// upstream (#4421 G2a). Both wires come through here, each with the
/// destination it dials.
pub(crate) fn answered(
    dial: &Dial,
    request: Request<Full<Bytes>>,
    deadline: Instant,
    cap: u32,
    addresses: Vec<IpAddr>,
) -> Result<Incoming, Fault> {
    let answered = answered_to(dial, request, deadline, cap, addresses, None)?;
    let cap = cap as usize;
    let mut headers = answered.headers;
    // An answer with no body, a HEAD, a 204, a 304 or an empty 200,
    // has nothing to inflate: it returns as it came.
    let body = if answered.gzip && !answered.body.is_empty() {
        let mut inflated = Vec::new();
        MultiGzDecoder::new(answered.body.as_slice())
            .take(cap as u64 + 1)
            .read_to_end(&mut inflated)
            .map_err(|_| unreadable(&headers))?;
        if inflated.len() > cap {
            return Err(Fault::TooLarge);
        }
        // The framing named the bytes that came, not the ones the
        // gate is given.
        headers.retain(|(k, _)| k != "content-encoding" && k != "content-length");
        inflated
    } else {
        answered.body
    };
    Ok(Incoming {
        status: answered.status,
        headers,
        body,
        peer: Some(answered.peer),
    })
}

/// `answered` with the 200 body's destination open: where a `sink` is
/// given, the frames of a 200 answer that is not gzipped go into it as
/// they come, each frame waited for at most [`SINK_QUIET`], and the body
/// that reaches the caller is the one that came, held to the sink's own
/// bound. Where none is given, the read is the whole-answer one.
fn answered_to(
    dial: &Dial,
    request: Request<Full<Bytes>>,
    deadline: Instant,
    cap: u32,
    addresses: Vec<IpAddr>,
    sink: Option<&mut Sink<'_>>,
) -> Result<Answered, Fault> {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_io()
        .enable_time()
        .build()
        .map_err(|_| Fault::Upstream(Sent::No, Cause::Down))?;
    let wrote = Arc::new(AtomicBool::new(false));
    let until = tokio::time::Instant::from_std(deadline);
    // The timer is the runtime's: it is made inside it.
    let got = rt.block_on(async {
        tokio::time::timeout_at(
            until,
            exchange(dial, &addresses, request, cap, wrote.clone(), sink),
        )
        .await
    });
    drop(rt);
    match got {
        Ok(answered) => answered,
        Err(_) => Err(Fault::Timeout(sent(&wrote))),
    }
}

/// One request's sink answer, the one streamed read both wires'
/// `send_into` run: the body of a 200 goes into `into` as its frames
/// come, each frame given no more time to arrive than [`SINK_QUIET`],
/// the whole of it held to `limit` rather than to the answer cap the
/// gate names; the call's own deadline bounds the whole. A head that is
/// not a 200 is read whole, as any other answer, and comes back whole
/// for the gate to fold or follow. A gzipped 200 is the one answer that
/// cannot stream: it is read whole and inflated under the gate's answer
/// cap (never `limit`, which must not steer host allocation), then
/// written under `limit` as any other sink byte. What reached `into`
/// stays written when the read is cut by the bound, the silence or a
/// fault of the writer: the answer never said it was whole, and the
/// caller throws those bytes away with the failed call.
pub(crate) fn streamed_to(
    dial: &Dial,
    request: Request<Full<Bytes>>,
    deadline: Instant,
    cap: u32,
    limit: u64,
    addresses: Vec<IpAddr>,
    into: &mut dyn std::io::Write,
) -> Result<Incoming, Fault> {
    let mut sink = Sink {
        into,
        limit,
        written: 0,
    };
    let answered = answered_to(dial, request, deadline, cap, addresses, Some(&mut sink))?;
    let mut headers = answered.headers;
    let body = if answered.status == 200 {
        if answered.gzip {
            // The whole file is inflated before a byte of it can be
            // used; the gate's own answer cap bounds the inflate, so
            // a caller's limit never makes the host hold what a
            // supplier chose to inflate, and the answer cap refusal
            // stands here as it stands for every other whole read.
            // The caller's bound cuts the bytes written, and the
            // bytes written stay written.
            let mut inflated = Vec::new();
            MultiGzDecoder::new(answered.body.as_slice())
                .take(cap as u64 + 1)
                .read_to_end(&mut inflated)
                .map_err(|_| unreadable(&headers))?;
            let over = inflated.len() as u64 > cap as u64;
            sink.give(&inflated)?;
            if over {
                return Err(Fault::TooLarge);
            }
            // The framing named the bytes that came, not the ones
            // the gate is given.
            headers.retain(|(k, _)| k != "content-encoding" && k != "content-length");
        }
        Vec::new()
    } else {
        answered.body
    };
    Ok(Incoming {
        status: answered.status,
        headers,
        body,
        peer: Some(answered.peer),
    })
}

/// Whether the request's first byte reached the connection.
fn sent(wrote: &AtomicBool) -> Sent {
    if wrote.load(Ordering::SeqCst) {
        Sent::Maybe
    } else {
        Sent::No
    }
}

/// The dial list for one call's resolved addresses, in core's order,
/// each in its canonical form and none that names no one host: the
/// gate's calls and the mint both dial only what core resolved, and the
/// URL's host is never looked up and never dialled (#4421 G2a).
fn resolved_addresses(
    inner: &Inner,
    resolved: &[(String, Vec<IpAddr>)],
) -> Result<Vec<IpAddr>, Fault> {
    let list = dialed(resolved, &inner.host);
    if list.is_empty() {
        return Err(Fault::Upstream(Sent::No, Cause::NoAddress));
    }
    Ok(list)
}

/// The dial list of one answer: the addresses kept under `host`, each
/// judged and kept in its canonical form, so a `::ffff:` address of four
/// written in six is dialled as four, and none unspecified, multicast
/// or broadcast is dialled in either form.
pub(crate) fn dialed(resolved: &[(String, Vec<IpAddr>)], host: &str) -> Vec<IpAddr> {
    resolved
        .iter()
        .find(|(name, _)| name == host)
        .map(|(_, list)| {
            list.iter()
                .copied()
                .map(|a| a.to_canonical())
                .filter(|a| !unservable(*a))
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use std::future::poll_fn;
    use std::io::{self, IoSlice};
    use std::net::SocketAddr;
    use std::pin::Pin;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::Arc;
    use std::task::{Context, Poll};

    use tehas_ports::Sent;
    use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
    use tokio::net::TcpStream;
    use tokio_rustls::TlsConnector;

    use super::super::tests::{fake, today, upstream_on, Act, A, HERE};
    use super::{dialed, sent, Counted, Framing};

    /// The socket under the TLS stream: whole until `cut`, and from then
    /// on it takes `PART` bytes and is reset at the next write.
    struct Cut {
        io: TcpStream,
        cut: Arc<AtomicBool>,
        out: Arc<AtomicUsize>,
    }

    const PART: usize = 64;

    impl AsyncRead for Cut {
        fn poll_read(
            mut self: Pin<&mut Self>,
            cx: &mut Context<'_>,
            buf: &mut ReadBuf<'_>,
        ) -> Poll<io::Result<()>> {
            Pin::new(&mut self.io).poll_read(cx, buf)
        }
    }

    impl AsyncWrite for Cut {
        fn poll_write(
            mut self: Pin<&mut Self>,
            cx: &mut Context<'_>,
            buf: &[u8],
        ) -> Poll<io::Result<usize>> {
            if !self.cut.load(Ordering::SeqCst) {
                return Pin::new(&mut self.io).poll_write(cx, buf);
            }
            if self.out.load(Ordering::SeqCst) > 0 {
                return Poll::Ready(Err(io::ErrorKind::ConnectionReset.into()));
            }
            let part = &buf[..buf.len().min(PART)];
            let polled = Pin::new(&mut self.io).poll_write(cx, part);
            if let Poll::Ready(Ok(n)) = polled {
                self.out.fetch_add(n, Ordering::SeqCst);
            }
            polled
        }

        fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
            Pin::new(&mut self.io).poll_flush(cx)
        }

        fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
            Pin::new(&mut self.io).poll_shutdown(cx)
        }
    }

    /// A connection that breaks inside the request's first write, after a
    /// part of it left, is sent maybe: the TLS stream answers that write
    /// with the error alone and says nothing of the part.
    #[test]
    fn a_first_write_that_breaks_after_a_part_left_is_maybe() {
        for vectored in [false, true] {
            let f = fake(A, vec![Act::Reset]);
            let up = upstream_on(f.port, &["upstream-a"], "client-long", today);
            let cut = Arc::new(AtomicBool::new(false));
            let out = Arc::new(AtomicUsize::new(0));
            let wrote = Arc::new(AtomicBool::new(false));
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_io()
                .build()
                .expect("a runtime");
            let got = rt.block_on(async {
                let io = TcpStream::connect(SocketAddr::from((HERE, f.port)))
                    .await
                    .expect("connected");
                let tcp = Cut {
                    io,
                    cut: cut.clone(),
                    out: out.clone(),
                };
                let tls = TlsConnector::from(up.0.tls.clone())
                    .connect(up.0.name.clone(), tcp)
                    .await
                    .expect("shaken");
                let mut io = Counted {
                    io: tls,
                    wrote: wrote.clone(),
                    framing: Framing::default(),
                    both: Arc::new(AtomicBool::new(false)),
                };
                assert_eq!(sent(&wrote), Sent::No, "no handshake byte counts");
                cut.store(true, Ordering::SeqCst);
                let request = [b'x'; 1000];
                poll_fn(|cx| {
                    let io = Pin::new(&mut io);
                    if vectored {
                        io.poll_write_vectored(cx, &[IoSlice::new(&request)])
                    } else {
                        io.poll_write(cx, &request)
                    }
                })
                .await
            });
            assert_eq!(
                got.map_err(|e| e.kind()),
                Err(io::ErrorKind::ConnectionReset)
            );
            assert_eq!(out.load(Ordering::SeqCst), PART, "a part left");
            assert_eq!(sent(&wrote), Sent::Maybe, "vectored: {vectored}");
        }
    }

    fn at(text: &str) -> std::net::IpAddr {
        text.parse().expect("an address")
    }

    /// The dial list is in canonical form: a `::ffff:` address of four
    /// written in six is dialled as four, the unspecified, multicast
    /// and broadcast ones are refused in either form, and the order of
    /// the rest is core's own.
    #[test]
    fn the_dial_list_is_canonical_and_unservable_free() {
        let resolved = vec![("up.example".to_string(), Vec::new())];
        assert!(
            dialed(&resolved, "other.example").is_empty(),
            "no name, no list"
        );
        let resolved = vec![(
            "up.example".to_string(),
            vec![
                at("::ffff:192.0.2.7"),
                at("192.0.2.8"),
                at("::ffff:0.0.0.0"),
                at("224.0.0.1"),
                at("::ffff:255.255.255.255"),
            ],
        )];
        assert_eq!(
            dialed(&resolved, "up.example"),
            vec![at("192.0.2.7"), at("192.0.2.8")],
            "the mapped address is dialled in its v4 form"
        );
    }
}

/// The request's connection, its handshake and its one exchange, read to
/// the answer's cap.
async fn exchange(
    dial: &Dial,
    addresses: &[IpAddr],
    request: Request<Full<Bytes>>,
    cap: u32,
    wrote: Arc<AtomicBool>,
    mut sink: Option<&mut Sink<'_>>,
) -> Result<Answered, Fault> {
    let (tcp, peer) = dial_at(dial.port, addresses).await?;
    let tls = TlsConnector::from(dial.tls.clone())
        .connect(dial.name.clone(), tcp)
        .await
        .map_err(|e| shaken(&e))?;
    // rustls takes a server that picks no protocol: the upstream must.
    if tls.get_ref().1.alpn_protocol() != Some(ALPN) {
        return Err(Fault::Upstream(Sent::No, Cause::Down));
    }
    let both = Arc::new(AtomicBool::new(false));
    let io = TokioIo::new(Counted {
        io: tls,
        wrote: wrote.clone(),
        framing: Framing::default(),
        both: both.clone(),
    });
    let (mut sender, conn) = hyper::client::conn::http1::Builder::new()
        .max_buf_size(HEAD_MAX)
        .max_header_size(HEAD_MAX)
        .max_headers(HEADERS_MAX)
        .title_case_headers(false)
        .handshake::<_, Full<Bytes>>(io)
        .await
        .map_err(|e| broke(&wrote, &e))?;
    // The connection's errors come back through the answer's.
    tokio::spawn(conn);
    let answer = sender
        .send_request(request)
        .await
        .map_err(|e| broke(&wrote, &e))?;
    let (parts, mut body) = answer.into_parts();
    // The head came: the request's first byte reached the connection.
    // The headers are kept before anything is made of the answer, so
    // the error header can name its cause even where the answer fails
    // to read.
    let headers = parts
        .headers
        .iter()
        .map(|(k, v)| {
            let value = v.to_str().map_or_else(
                |_| String::from_utf8_lossy(v.as_bytes()).into_owned(),
                str::to_string,
            );
            (k.as_str().to_string(), value)
        })
        .collect::<Vec<_>>();
    if parts.status.is_informational()
        || parts.version != Version::HTTP_11
        || parts.headers.contains_key(hyper::header::UPGRADE)
        || both.load(Ordering::SeqCst)
    {
        return Err(unreadable(&headers));
    }
    let coding: Vec<&HeaderValue> = parts
        .headers
        .get_all(hyper::header::TRANSFER_ENCODING)
        .iter()
        .collect();
    // A coding's name is read in any case (RFC 9112 7), as the HTTP
    // library reads it.
    let chunked = |v: &HeaderValue| v.as_bytes().eq_ignore_ascii_case(b"chunked");
    if !(coding.is_empty() || coding.len() == 1 && chunked(coding[0])) {
        return Err(unreadable(&headers));
    }
    let encoding: Vec<&HeaderValue> = parts
        .headers
        .get_all(hyper::header::CONTENT_ENCODING)
        .iter()
        .collect();
    let gzip = match encoding.as_slice() {
        [] => false,
        [one] if one.as_bytes().eq_ignore_ascii_case(b"identity") => false,
        [one] if one.as_bytes().eq_ignore_ascii_case(b"gzip") => true,
        _ => return Err(unreadable(&headers)),
    };
    let cap = cap as usize;
    // The frames of a 200 that came plain go to the caller as they
    // come; every other answer is read whole, as ever.
    let streaming = sink.is_some() && parts.status.as_u16() == 200 && !gzip;
    let mut got: Vec<u8> = Vec::new();
    loop {
        // An answer whose body breaks after its head is an answer the
        // host cannot read, not a connection lost: its error header
        // names the cause, and an answer that named none is the host's
        // own catch-all. A streamed body that sends no frame for
        // `SINK_QUIET` is a dead connection: the read ends then, with
        // what was written left written.
        let next = if streaming {
            match tokio::time::timeout(SINK_QUIET, body.frame()).await {
                Ok(next) => next,
                Err(_) => return Err(Fault::Timeout(sent(&wrote))),
            }
        } else {
            body.frame().await
        };
        let Some(frame) = next else { break };
        let frame = frame.map_err(|_| unreadable(&headers))?;
        if let Ok(data) = frame.into_data() {
            if streaming {
                sink.as_mut()
                    .expect("a streaming read has its sink")
                    .give(&data)?;
            } else if got.len().saturating_add(data.len()) > cap {
                return Err(Fault::TooLarge);
            } else {
                got.extend_from_slice(&data);
            }
        }
    }
    Ok(Answered {
        status: parts.status.as_u16(),
        headers,
        gzip,
        body: got,
        peer,
    })
}

/// A connection to the first of `addresses` to take one on `port`, each
/// given at most `CONNECT_MAX`; the call's deadline bounds them all.
async fn dial_at(port: u16, addresses: &[IpAddr]) -> Result<(TcpStream, IpAddr), Fault> {
    for &ip in addresses {
        let tried =
            tokio::time::timeout(CONNECT_MAX, TcpStream::connect(SocketAddr::new(ip, port)));
        if let Ok(Ok(tcp)) = tried.await {
            let _ = tcp.set_nodelay(true);
            return Ok((tcp, ip));
        }
    }
    Err(Fault::Upstream(Sent::No, Cause::Down))
}

/// The alerts an upstream refuses the client's certificate by.
fn refused_the_client(alert: &AlertDescription) -> bool {
    matches!(
        alert,
        AlertDescription::BadCertificate
            | AlertDescription::CertificateRequired
            | AlertDescription::CertificateUnknown
            | AlertDescription::UnknownCA
            | AlertDescription::CertificateExpired
            | AlertDescription::CertificateRevoked
            | AlertDescription::UnsupportedCertificate
            | AlertDescription::AccessDenied
    )
}

/// The TLS error found in an error or anything it came of.
fn tls_error<'a>(mut at: Option<&'a (dyn StdError + 'static)>) -> Option<&'a rustls::Error> {
    while let Some(e) = at {
        if let Some(tls) = e.downcast_ref::<rustls::Error>() {
            return Some(tls);
        }
        if let Some(tls) = e
            .downcast_ref::<io::Error>()
            .and_then(io::Error::get_ref)
            .and_then(|inner| inner.downcast_ref::<rustls::Error>())
        {
            return Some(tls);
        }
        at = e.source();
    }
    None
}

/// The fault of a handshake that failed: nothing of the request left.
/// Only the pinned verifier raises a certificate error on this side: the
/// upstream's key, name or dates.
fn shaken(e: &io::Error) -> Fault {
    let cause = match tls_error(Some(e)) {
        Some(rustls::Error::InvalidCertificate(_)) => Cause::KeyMismatch,
        Some(rustls::Error::AlertReceived(alert)) if refused_the_client(alert) => {
            Cause::CertificateRefused
        }
        _ => Cause::Down,
    };
    Fault::Upstream(Sent::No, cause)
}

/// The fault of an answer whose head came and whose rest the host
/// cannot read: the head came, so the request's first byte left and
/// every such fault is `Sent::Maybe`. An error header names the cause
/// on any status (10.4), read from the head that came; an answer the
/// host cannot read that named none leaves the host's own catch-all.
fn unreadable(headers: &[(String, String)]) -> Fault {
    Fault::Upstream(Sent::Maybe, Cause::named(headers).unwrap_or(Cause::Other))
}

/// The fault of an exchange that broke: `Sent::Maybe` once a byte of the
/// request left.
fn broke(wrote: &AtomicBool, e: &hyper::Error) -> Fault {
    let sent = sent(wrote);
    let cause = match tls_error(Some(e)) {
        Some(rustls::Error::AlertReceived(alert)) if refused_the_client(alert) => {
            Cause::CertificateRefused
        }
        // A head past its caps or one that does not read.
        _ if e.is_parse() => Cause::Other,
        _ => Cause::Down,
    };
    Fault::Upstream(sent, cause)
}

/// The request as the upstream takes it, every part checked before a
/// socket opens: a refusal is the request unformed, and a deadline
/// already gone is a timeout, both `Sent::No`. A `sink` asks for the
/// bytes it is given: its `accept-encoding` is identity, so the stream
/// that reaches the caller is the file's own bytes.
fn head(
    inner: &Inner,
    out: &Outgoing<'_>,
    now: SystemTime,
    sink: bool,
) -> Result<Request<Full<Bytes>>, Fault> {
    let unformed = || Fault::Upstream(Sent::No, Cause::Unformed);
    let method = match out.method {
        "GET" => Method::GET,
        "HEAD" => Method::HEAD,
        "POST" => Method::POST,
        "PUT" => Method::PUT,
        "PATCH" => Method::PATCH,
        "DELETE" => Method::DELETE,
        _ => return Err(unformed()),
    };
    let url = out.url;
    if url.scheme() != "https"
        || !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
        || url.port().is_some()
    {
        return Err(unformed());
    }
    let host = url
        .host_str()
        .filter(|h| dns_name(h) && h.split('.').count() >= 2 && h.parse::<IpAddr>().is_err())
        .ok_or_else(unformed)?;
    let path = url.path();
    if !path.starts_with('/') || !path.bytes().all(|b| b.is_ascii_graphic()) {
        return Err(unformed());
    }
    let class = match out.class {
        Credential::Factory => "adapter",
        Credential::Person => "person",
        Credential::None => "none",
        // The credential port's classes are not on the upstream's
        // wire yet: a hop of one is no request this way can form
        // (tehas-app/tehas-factory#5179).
        Credential::App | Credential::Taken => return Err(unformed()),
    };
    let mut target = format!("/v2/{class}/{host}{path}");
    if let Some(query) = url.query() {
        target.push('?');
        target.push_str(query);
    }
    let uri: Uri = target.parse().map_err(|_| unformed())?;
    if out.credential.is_some() != (out.class == Credential::Person) {
        return Err(unformed());
    }
    let id = out.request.ok_or_else(unformed)?;
    let body = out.body.unwrap_or_default();
    if body.len() > REQUEST_MAX {
        return Err(unformed());
    }
    let secs = deadline_secs(out.until, now)?;
    let call = out.call;
    if call.is_empty() || call.len() > CALL_MAX || !call.bytes().all(|b| b.is_ascii_graphic()) {
        return Err(unformed());
    }
    let mut request = Request::builder()
        .method(method.clone())
        .uri(uri)
        .version(Version::HTTP_11)
        .body(Full::new(Bytes::copy_from_slice(body)))
        .map_err(|_| unformed())?;
    let value = |text: &str| HeaderValue::from_str(text).map_err(|_| unformed());
    let mut own = stamped_headers(inner, *id, secs)?;
    own.push(("tehas-port-method", value(call)?));
    // The scope word rides the adapter class alone: a person's call and
    // a call of no credential carry no scope, and a bound the fixed
    // table does not name is refused here, before a socket opens, and so
    // is the files word, which no port call carries.
    if out.class == Credential::Factory {
        let scope = scope_of(out.bound)
            .filter(|word| *word != FILES)
            .ok_or_else(unformed)?;
        own.push(("tehas-scope", value(scope)?));
    }
    if let Some(token) = out.credential {
        let token = token.secret.expose();
        if token.is_empty() || !token.bytes().all(|b| b.is_ascii_graphic()) {
            return Err(unformed());
        }
        let mut bearer = value(&format!("Bearer {token}"))?;
        bearer.set_sensitive(true);
        own.push(("authorization", bearer));
    }
    let headers = request.headers_mut();
    for (name, v) in own {
        headers.append(HeaderName::from_static(name), v);
    }
    let mut agent = false;
    for (name, text) in out.headers {
        let name = adapter_header(name).ok_or_else(unformed)?;
        if text.bytes().any(|b| matches!(b, b'\r' | b'\n' | 0 | 0x7f)) {
            return Err(unformed());
        }
        agent |= name == hyper::header::USER_AGENT;
        let text = HeaderValue::from_str(text).map_err(|_| unformed())?;
        headers.append(name, text);
    }
    let length = match out.body {
        Some(body) => Some(body.len()),
        None if matches!(method, Method::POST | Method::PUT | Method::PATCH) => Some(0),
        None => None,
    };
    client_tail(headers, !agent, length, sink);
    Ok(request)
}

/// The seconds of a request's deadline, read and checked before a
/// socket opens: an unreadable one is the request unformed, one
/// already gone is a timeout with nothing sent. Every request of this
/// client checks its deadline through here.
fn deadline_secs(until: SystemTime, now: SystemTime) -> Result<u64, Fault> {
    let unformed = || Fault::Upstream(Sent::No, Cause::Unformed);
    let secs = until
        .duration_since(UNIX_EPOCH)
        .map_err(|_| unformed())?
        .as_secs();
    if UNIX_EPOCH + std::time::Duration::from_secs(secs) <= now {
        return Err(Fault::Timeout(Sent::No));
    }
    Ok(secs)
}

/// The three headers every request of this client carries first, in the
/// client's order: its host, the request id, and the deadline. A port
/// call and the mint name the same one here, so their heads cannot
/// drift apart.
fn stamped_headers(
    inner: &Inner,
    id: [u8; 16],
    secs: u64,
) -> Result<Vec<(&'static str, HeaderValue)>, Fault> {
    let unformed = || Fault::Upstream(Sent::No, Cause::Unformed);
    let value = |text: &str| HeaderValue::from_str(text).map_err(|_| unformed());
    Ok(vec![
        ("host", value(&inner.authority)?),
        ("tehas-request-id", value(&super::hex(&id))?),
        (
            "tehas-deadline",
            value(&tehas_core::time::iso(secs as i64))?,
        ),
    ])
}

/// The block that closes every request of this client after the
/// caller's own headers: the client's own agent when `carry_agent`
/// asks for it, the encodings it takes, the close word, and the length
/// it sends.
fn client_tail(headers: &mut HeaderMap, carry_agent: bool, length: Option<usize>, sink: bool) {
    if carry_agent {
        headers.append(hyper::header::USER_AGENT, HeaderValue::from_static(AGENT));
    }
    // A sink takes the file's own bytes: identity, so the stream can
    // pass them on as they come. Every other read takes gzip.
    headers.append(
        hyper::header::ACCEPT_ENCODING,
        HeaderValue::from_static(if sink { "identity" } else { "gzip" }),
    );
    headers.append(hyper::header::CONNECTION, HeaderValue::from_static("close"));
    if let Some(n) = length {
        headers.append(hyper::header::CONTENT_LENGTH, HeaderValue::from(n));
    }
}

/// The mint's one request and its answer: the mint's own head, built
/// from the parts every request of this client shares, the addresses
/// core resolved, and one exchange. Kept beside `head` and `answered`
/// so the mint's request cannot drift from a port call's (#4421 G2a).
pub(super) fn mint_answer(inner: &Inner, ask: &Mint<'_>) -> Result<Incoming, Fault> {
    let request = mint_head(inner, ask)?;
    let addresses = resolved_addresses(inner, ask.resolved)?;
    answered(
        &Dial::from(inner),
        request,
        ask.deadline,
        ask.answer,
        addresses,
    )
}

/// The mint's request: the same name, authority, deadline header and
/// header order as any other request of this client, and its own path,
/// which carries the asked scope as its last part. The scope is the
/// fixed table's word for the bound the caller handed: a bound the
/// table does not name is refused before a socket opens, and nothing
/// of the bound leaves as words of its own.
fn mint_head(inner: &Inner, ask: &Mint<'_>) -> Result<Request<Full<Bytes>>, Fault> {
    let scope = scope_of(Some(ask.bound)).ok_or(Fault::Upstream(Sent::No, Cause::Unformed))?;
    let path = format!("/v2/mint/{scope}");
    let stamp = (ask.request, ask.until);
    own_head(inner, Method::POST, &path, stamp, Some(&[]))
}

/// The host's own App question and its answer, kept beside
/// `mint_answer` so its head cannot drift (tehas-app/tehas-industry#3100).
pub(super) fn app_answer(inner: &Inner, ask: &App<'_>) -> Result<Incoming, Fault> {
    let stamp = (ask.request, ask.until);
    let request = own_head(inner, Method::GET, "/v2/app", stamp, None)?;
    let addresses = resolved_addresses(inner, ask.resolved)?;
    answered(
        &Dial::from(inner),
        request,
        ask.deadline,
        ask.answer,
        addresses,
    )
}

/// The sign-in's one exchange and its answer, beside the two above so
/// its head cannot drift. The body is the code and the back and nothing
/// else, written by the strict reader's own writer, so neither can
/// leave its string.
pub(super) fn sign_in_answer(inner: &Inner, ask: &SignIn<'_>) -> Result<Incoming, Fault> {
    let text = |name: &str, value: &str| (name.to_string(), Word::Text(value.to_string()));
    let body = write(&Word::Object(vec![
        text("code", ask.code.expose()),
        text("back", ask.back),
    ]));
    let path = "/v2/signin/exchange";
    let stamp = (ask.request, ask.until);
    let request = own_head(inner, Method::POST, path, stamp, Some(&body))?;
    let addresses = resolved_addresses(inner, ask.resolved)?;
    answered(
        &Dial::from(inner),
        request,
        ask.deadline,
        ask.answer,
        addresses,
    )
}

/// The head of a request the host makes of its own, under the request id
/// and the deadline of `stamp`: the header order of any other request of
/// this client, and `body` as JSON where it holds any. No scope header,
/// no `Tehas-Permissions`, no `Authorization`, no `Idempotency-Key`, no
/// port method: it is no port call, and nothing in it crosses further.
fn own_head(
    inner: &Inner,
    method: Method,
    path: &str,
    stamp: (Option<[u8; 16]>, SystemTime),
    body: Option<&[u8]>,
) -> Result<Request<Full<Bytes>>, Fault> {
    let unformed = || Fault::Upstream(Sent::No, Cause::Unformed);
    let uri: Uri = path.parse().map_err(|_| unformed())?;
    let id = stamp.0.ok_or_else(unformed)?;
    let secs = deadline_secs(stamp.1, (inner.clock)())?;
    let own = stamped_headers(inner, id, secs)?;
    let bytes = body.unwrap_or_default();
    if bytes.len() > REQUEST_MAX {
        return Err(unformed());
    }
    let mut request = Request::builder()
        .method(method)
        .uri(uri)
        .version(Version::HTTP_11)
        .body(Full::new(Bytes::copy_from_slice(bytes)))
        .map_err(|_| unformed())?;
    let headers = request.headers_mut();
    for (name, v) in own {
        headers.append(HeaderName::from_static(name), v);
    }
    if !bytes.is_empty() {
        let json = HeaderValue::from_static("application/json");
        headers.append(hyper::header::CONTENT_TYPE, json);
    }
    client_tail(headers, true, body.map(<[u8]>::len), false);
    Ok(request)
}

/// The scope word the fixed table gives `bound`: the word whose whole
/// list `bound` equals pair for pair, in order. None is a bound the
/// table does not name, which is a refusal, never a guess: the client
/// never sends a scope for a bound that only covers one of the lists,
/// and never the nearest one.
pub(crate) fn scope_of(bound: Option<&[(String, String)]>) -> Option<&'static str> {
    let bound = bound.filter(|b| !b.is_empty())?;
    SCOPES
        .iter()
        .find(|(_, list)| {
            list.len() == bound.len()
                && list
                    .iter()
                    .zip(bound.iter())
                    .all(|((name, level), (asked, got))| name == asked && level == got)
        })
        .map(|(word, _)| *word)
}

/// An adapter header's name, as the wire sends it: an RFC 9110 token,
/// and none of the names the wire keeps for itself. The direct wire
/// keeps the gate's headers to the same list (`egress::direct`).
pub(crate) fn adapter_header(name: &str) -> Option<HeaderName> {
    let token = !name.is_empty()
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b));
    if !token {
        return None;
    }
    let lower = name.to_ascii_lowercase();
    if REFUSED.contains(&lower.as_str()) || REFUSED_PREFIXES.iter().any(|p| lower.starts_with(p)) {
        return None;
    }
    HeaderName::from_bytes(lower.as_bytes()).ok()
}

/// The TLS stream of a request, marking the first byte of the request
/// that reached it. The handshake came before it, so no handshake byte
/// counts. rustls may hold a byte it took, and a write that broke may
/// have put a part of the request on the socket first, so the mark errs
/// toward `Sent::Maybe`, never toward `Sent::No`. It reads the answer's
/// heads as they come, and marks a final head that names both framings.
struct Counted<S> {
    io: S,
    wrote: Arc<AtomicBool>,
    framing: Framing,
    both: Arc<AtomicBool>,
}

/// What the heads of an answer say of its framing, read as their bytes
/// come: the HTTP library drops a `Content-Length` that came beside a
/// `Transfer-Encoding` before the wire sees the head, and RFC 9112 6.3
/// makes an answer with both one the host cannot read. An interim head
/// is read and let go; the final head is the answer's. Empty lines before
/// each status line are let go, as the HTTP library lets them go, so the
/// two read the same heads.
#[derive(Default)]
struct Framing {
    /// The line being read, cut at `HEAD_MAX`.
    line: Vec<u8>,
    /// Whether the head being read had its status line.
    status: bool,
    /// Whether the head being read is an interim answer's.
    interim: bool,
    /// Whether the head being read named a length.
    length: bool,
    /// Whether the head being read named a transfer coding.
    coding: bool,
    /// Whether the final head ended: what follows is the body.
    done: bool,
}

impl Framing {
    /// Reads `bytes`: true where they end a final head that named both a
    /// length and a transfer coding.
    fn read(&mut self, bytes: &[u8]) -> bool {
        for &b in bytes {
            if self.done {
                break;
            }
            if b != b'\n' {
                if self.line.len() < HEAD_MAX {
                    self.line.push(b);
                }
                continue;
            }
            let line = std::mem::take(&mut self.line);
            let line = line.strip_suffix(b"\r").unwrap_or(&line);
            if !self.status {
                // Empty lines before a status line are let go, as the
                // HTTP library lets them go before each head.
                if line.is_empty() {
                    continue;
                }
                // `HTTP/1.1 1xx`: an interim answer, another head after it.
                self.status = true;
                self.interim = line
                    .split(|c| *c == b' ')
                    .nth(1)
                    .is_some_and(|code| code.first() == Some(&b'1'));
            } else if line.is_empty() && self.interim {
                *self = Framing::default();
            } else if line.is_empty() {
                self.done = true;
                return self.length && self.coding;
            } else {
                let name = line.split(|c| *c == b':').next().unwrap_or_default();
                self.length |= name.eq_ignore_ascii_case(b"content-length");
                self.coding |= name.eq_ignore_ascii_case(b"transfer-encoding");
            }
        }
        false
    }
}

impl<S> Counted<S> {
    fn mark(&self, polled: &Poll<io::Result<usize>>) {
        if !matches!(polled, Poll::Pending | Poll::Ready(Ok(0))) {
            self.wrote.store(true, Ordering::SeqCst);
        }
    }
}

impl<S: AsyncRead + Unpin> AsyncRead for Counted<S> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let before = buf.filled().len();
        let polled = Pin::new(&mut self.io).poll_read(cx, buf);
        if matches!(polled, Poll::Ready(Ok(()))) && self.framing.read(&buf.filled()[before..]) {
            self.both.store(true, Ordering::SeqCst);
        }
        polled
    }
}

impl<S: AsyncWrite + Unpin> AsyncWrite for Counted<S> {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        let polled = Pin::new(&mut self.io).poll_write(cx, buf);
        self.mark(&polled);
        polled
    }

    fn poll_write_vectored(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        bufs: &[io::IoSlice<'_>],
    ) -> Poll<io::Result<usize>> {
        let polled = Pin::new(&mut self.io).poll_write_vectored(cx, bufs);
        self.mark(&polled);
        polled
    }

    fn is_write_vectored(&self) -> bool {
        self.io.is_write_vectored()
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.io).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.io).poll_shutdown(cx)
    }
}
