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

use std::error::Error as StdError;
use std::io;
use std::net::{IpAddr, SocketAddr};
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::SystemTime;

use http_body_util::{BodyExt, Full};
use hyper::body::Bytes;
use hyper::header::HeaderValue;
use hyper::{Method, Request, Uri, Version};
use hyper_util::rt::TokioIo;
use rustls::AlertDescription;
use tehas_adapter_api::http::grant::Credential;
use tehas_adapter_api::http::wire::{Cause, Fault, Incoming, Outgoing, Wire};
use tehas_ports::Sent;
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::net::TcpStream;
use tokio_rustls::TlsConnector;

use super::{Inner, Upstream, ALPN, CONNECT_MAX, HEADERS_MAX, HEAD_MAX};

/// What came back: its status, headers and body, and the address it
/// came from.
struct Answered {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
    peer: IpAddr,
}

impl Wire for Upstream {
    fn send(&mut self, out: &Outgoing<'_>) -> Result<Incoming, Fault> {
        let inner = &*self.0;
        if !inner.in_dates() {
            return Err(Fault::Upstream(Sent::No, Cause::CertificateExpired));
        }
        let request = head(inner, out, (inner.clock)())?;
        let addresses = addresses(inner, out)?;
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_io()
            .enable_time()
            .build()
            .map_err(|_| Fault::Upstream(Sent::No, Cause::Down))?;
        let wrote = Arc::new(AtomicBool::new(false));
        let until = tokio::time::Instant::from_std(out.deadline);
        // The timer is the runtime's: it is made inside it.
        let got = rt.block_on(async {
            tokio::time::timeout_at(
                until,
                exchange(inner, &addresses, request, out.answer, wrote.clone()),
            )
            .await
        });
        drop(rt);
        let answered = match got {
            Ok(answered) => answered?,
            Err(_) => return Err(Fault::Timeout(sent(&wrote))),
        };
        let headers = answered.headers;
        let body = answered.body;
        Ok(Incoming {
            status: answered.status,
            headers,
            body,
            peer: Some(answered.peer),
        })
    }

    fn upstream(&self) -> bool {
        true
    }
}

/// Whether the request's first byte reached the connection.
fn sent(wrote: &AtomicBool) -> Sent {
    if wrote.load(Ordering::SeqCst) {
        Sent::Maybe
    } else {
        Sent::No
    }
}

/// The addresses core resolved for the upstream's own name, in core's
/// order, each in its canonical form and none that names no one host.
/// The URL's host is never looked up and never dialled.
fn addresses(inner: &Inner, out: &Outgoing<'_>) -> Result<Vec<IpAddr>, Fault> {
    let list: Vec<IpAddr> = out
        .resolved
        .iter()
        .find(|(name, _)| name == &inner.host)
        .map(|(_, list)| {
            list.iter()
                .map(IpAddr::to_canonical)
                .filter(|a| !a.is_unspecified() && !a.is_multicast())
                .filter(|a| !matches!(a, IpAddr::V4(v4) if v4.is_broadcast()))
                .collect()
        })
        .unwrap_or_default();
    if list.is_empty() {
        return Err(Fault::Upstream(Sent::No, Cause::NoAddress));
    }
    Ok(list)
}

/// The request's connection, its handshake and its one exchange, read to
/// the answer's cap.
async fn exchange(
    inner: &Inner,
    addresses: &[IpAddr],
    request: Request<Full<Bytes>>,
    _cap: u32,
    wrote: Arc<AtomicBool>,
) -> Result<Answered, Fault> {
    let (tcp, peer) = dial(inner.port, addresses).await?;
    let tls = TlsConnector::from(inner.tls.clone())
        .connect(inner.name.clone(), tcp)
        .await
        .map_err(|e| shaken(&e))?;
    // rustls takes a server that picks no protocol: the upstream must.
    if tls.get_ref().1.alpn_protocol() != Some(ALPN) {
        return Err(Fault::Upstream(Sent::No, Cause::Down));
    }
    let io = TokioIo::new(Counted {
        io: tls,
        wrote: wrote.clone(),
    });
    let (mut sender, conn) = hyper::client::conn::http1::Builder::new()
        .max_buf_size(HEAD_MAX)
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
        .collect();
    let mut got: Vec<u8> = Vec::new();
    while let Some(frame) = body.frame().await {
        let frame = frame.map_err(|e| broke(&wrote, &e))?;
        if let Ok(data) = frame.into_data() {
            got.extend_from_slice(&data);
        }
    }
    Ok(Answered {
        status: parts.status.as_u16(),
        headers,
        body: got,
        peer,
    })
}

/// A connection to the first of `addresses` to take one on `port`, each
/// given at most `CONNECT_MAX`; the call's deadline bounds them all.
async fn dial(port: u16, addresses: &[IpAddr]) -> Result<(TcpStream, IpAddr), Fault> {
    for &ip in addresses {
        let tried = tokio::time::timeout(CONNECT_MAX, TcpStream::connect(SocketAddr::new(ip, port)));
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

/// The request as the upstream takes it: the upstream's path of the
/// class and the supplier's URL, and the upstream's name as its host.
fn head(inner: &Inner, out: &Outgoing<'_>, _now: SystemTime) -> Result<Request<Full<Bytes>>, Fault> {
    let unformed = || Fault::Upstream(Sent::No, Cause::Unformed);
    let class = match out.class {
        Credential::Factory => "adapter",
        Credential::Person => "person",
        Credential::None => "none",
    };
    let host = out.url.host_str().ok_or_else(unformed)?;
    let mut target = format!("/v1/{class}/{host}{}", out.url.path());
    if let Some(query) = out.url.query() {
        target.push('?');
        target.push_str(query);
    }
    let uri: Uri = target.parse().map_err(|_| unformed())?;
    let method = Method::from_bytes(out.method.as_bytes()).map_err(|_| unformed())?;
    let body = out.body.unwrap_or_default();
    let mut request = Request::builder()
        .method(method)
        .uri(uri)
        .version(Version::HTTP_11)
        .body(Full::new(Bytes::copy_from_slice(body)))
        .map_err(|_| unformed())?;
    let headers = request.headers_mut();
    let host = HeaderValue::from_str(&inner.authority).map_err(|_| unformed())?;
    headers.append(hyper::header::HOST, host);
    headers.append(hyper::header::CONNECTION, HeaderValue::from_static("close"));
    if let Some(body) = out.body {
        headers.append(hyper::header::CONTENT_LENGTH, HeaderValue::from(body.len()));
    }
    Ok(request)
}

/// The TLS stream of a request, marking the first byte of the request
/// that reached it. The handshake came before it, so no handshake byte
/// counts. rustls may hold a byte it took, so the mark errs toward
/// `Sent::Maybe`, never toward `Sent::No`.
struct Counted<S> {
    io: S,
    wrote: Arc<AtomicBool>,
}

impl<S> Counted<S> {
    fn mark(&self, polled: &Poll<io::Result<usize>>) {
        if matches!(polled, Poll::Ready(Ok(n)) if *n > 0) {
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
        Pin::new(&mut self.io).poll_read(cx, buf)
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
