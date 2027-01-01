// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The little HTTP/1.1 that IPP needs: one `POST` per connection to the local CUPS, over its
//! domain socket or the loopback address, and its answer.
//!
//! Each request has its own connection with `Connection: close`, so nothing is kept open between
//! the page's reads. Answers are read up to [`MAX_RESPONSE`] bytes, with a `Content-Length` or
//! chunked; anything else is an error.

use std::io;
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr, TcpStream};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::Duration;

use async_io::{Async, Timer};
use futures_lite::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, future};

/// The most a body may be. The answers of a CUPS with 20 printers and their supplies are about
/// 20 KiB (a printer's attributes as the snapshot asks for them are under 1 KiB, a job's under
/// 300 bytes), so this holds thousands of printers or jobs.
const MAX_RESPONSE: usize = 4 * 1024 * 1024;
/// How many interim answers (`100 Continue`) may come before the real one.
const MAX_INTERIM: usize = 8;
/// The size from which a request waits for CUPS's go-ahead before its body is sent. CUPS refuses a
/// user it doesn't let change printers by the header alone and closes the connection: a body that
/// doesn't fit in the buffers would then break in the middle, and the refusal could be lost.
const WAITS_FROM: usize = 16 * 1024;

/// CUPS's default domain socket, and where older systems have it.
const SOCKETS: [&str; 2] = ["/run/cups/cups.sock", "/var/run/cups/cups.sock"];
/// The port CUPS listens on.
pub(super) const IPP_PORT: u16 = 631;

/// Where CUPS listens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Endpoint {
    /// Its domain socket.
    Socket(PathBuf),
    /// A port on the loopback address (`localhost:631`): never another host.
    Loopback(Loopback, u16),
    /// This computer's CUPS where it is at the time of each request: its default domain socket if
    /// that exists, else `localhost:631`, as libcups looks for it on each connection. systemd's
    /// `cups.socket` only makes the socket, and removes it when stopped: a CUPS started after
    /// the page is found there, and the socket is what lets `PeerCred` work.
    Default,
}

/// Which loopback address CUPS listens on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Loopback {
    /// `localhost`: IPv4 first, then IPv6.
    Localhost,
    /// `127.0.0.1`.
    V4,
    /// `::1`.
    V6,
}

impl Endpoint {
    /// The address of CUPS's web interface on this endpoint: CUPS serves it on its port; over
    /// the socket alone, at its default port.
    pub fn web_interface(&self) -> String {
        match self {
            Self::Socket(_) | Self::Default => format!("http://localhost:{IPP_PORT}/"),
            Self::Loopback(..) => format!("http://{self}/"),
        }
    }

    /// Where to connect now: [`Default`](Self::Default) becomes the socket or the port, the
    /// others stay.
    #[must_use]
    pub fn resolved(&self) -> Self {
        self.resolved_with(Path::exists)
    }

    /// As [`resolved`](Self::resolved), with `exists` telling whether a socket exists.
    fn resolved_with(&self, exists: impl Fn(&Path) -> bool) -> Self {
        match self {
            Self::Default => SOCKETS
                .iter()
                .map(Path::new)
                .find(|path| exists(path))
                .map_or(Self::Loopback(Loopback::Localhost, IPP_PORT), |path| {
                    Self::Socket(path.to_owned())
                }),
            other => other.clone(),
        }
    }
}

impl std::fmt::Display for Endpoint {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Socket(path) => write!(f, "{}", path.display()),
            Self::Loopback(Loopback::Localhost, port) => write!(f, "localhost:{port}"),
            Self::Loopback(Loopback::V4, port) => write!(f, "127.0.0.1:{port}"),
            Self::Loopback(Loopback::V6, port) => write!(f, "[::1]:{port}"),
            Self::Default => write!(f, "{} or localhost:{IPP_PORT}", SOCKETS[0]),
        }
    }
}

/// An HTTP answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Response {
    /// The status code (200, 401, …).
    pub status: u16,
    /// The header fields, names in lowercase.
    pub headers: Vec<(String, String)>,
    /// The body, without the chunk framing.
    pub body: Vec<u8>,
}

impl Response {
    /// The value of the header field `name` (lowercase), if there is one.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
    }
}

/// Sends `body` as an IPP request to `path` (`/`, `/admin/`, `/printers/…`) at `endpoint`, with
/// the `Authorization` header `authorization` if given, and reads the answer; gives up after
/// `timeout`.
pub async fn post(
    endpoint: &Endpoint,
    path: &str,
    body: &[u8],
    authorization: Option<&str>,
    timeout: Duration,
) -> io::Result<Response> {
    future::or(exchange(endpoint, path, body, authorization), async {
        Timer::after(timeout).await;
        Err(io::Error::new(
            io::ErrorKind::TimedOut,
            "CUPS didn't answer in time",
        ))
    })
    .await
}

async fn exchange(
    endpoint: &Endpoint,
    path: &str,
    body: &[u8],
    authorization: Option<&str>,
) -> io::Result<Response> {
    let head = head(path, body.len(), authorization);
    match endpoint.resolved() {
        Endpoint::Socket(socket) => {
            let stream = Async::<UnixStream>::connect(socket).await?;
            send(stream, &head, body).await
        }
        Endpoint::Loopback(host, port) => {
            // Only ever the loopback address: CUPS on this machine.
            let v4 = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
            let v6 = SocketAddr::from((Ipv6Addr::LOCALHOST, port));
            let stream = match host {
                Loopback::V4 => Async::<TcpStream>::connect(v4).await?,
                Loopback::V6 => Async::<TcpStream>::connect(v6).await?,
                Loopback::Localhost => match Async::<TcpStream>::connect(v4).await {
                    Ok(stream) => stream,
                    Err(_) => Async::<TcpStream>::connect(v6).await?,
                },
            };
            send(stream, &head, body).await
        }
        // `resolved` never gives it.
        Endpoint::Default => Err(io::Error::from(io::ErrorKind::NotFound)),
    }
}

/// Whether a request with a body of `length` bytes waits for the go-ahead.
fn waits(length: usize) -> bool {
    length >= WAITS_FROM
}

/// The header of a request with a body of `length` bytes.
fn head(path: &str, length: usize, authorization: Option<&str>) -> Vec<u8> {
    let mut head = format!(
        "POST {path} HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/ipp\r\n\
         Content-Length: {length}\r\nConnection: close\r\nUser-Agent: Sway-Things\r\n"
    );
    if waits(length) {
        head.push_str("Expect: 100-continue\r\n");
    }
    if let Some(authorization) = authorization {
        head.push_str("Authorization: ");
        head.push_str(authorization);
        head.push_str("\r\n");
    }
    head.push_str("\r\n");
    head.into_bytes()
}

/// Writes a request of `head` and `body` to `stream` and reads the answer.
///
/// CUPS may answer after the header and close the connection (a `401`). What is still written then
/// fails, but the answer is there, and it counts.
async fn send<S: AsyncRead + AsyncWrite + Unpin>(
    mut stream: S,
    head: &[u8],
    body: &[u8],
) -> io::Result<Response> {
    let mut reader = Reader::default();
    let unsent = match write(&mut stream, &mut reader, head, body).await {
        Ok(Some(response)) => return Ok(response),
        Ok(None) => None,
        Err(error) if is_closed(&error) => Some(error),
        Err(error) => return Err(error),
    };
    loop {
        match receive(&mut stream, &mut reader).await {
            Ok(Some(response)) => return Ok(response),
            Ok(None) => {}
            // Without an answer, that the request couldn't be sent says more.
            Err(error) => return Err(unsent.unwrap_or(error)),
        }
    }
}

/// Whether `error` says that the other side closed the connection.
fn is_closed(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::BrokenPipe | io::ErrorKind::ConnectionReset
    )
}

/// Writes a request of `head` and `body` to `stream`: a small one at once, a large body only when
/// CUPS asks for it. The answer, if CUPS gives it instead of asking.
async fn write<S: AsyncRead + AsyncWrite + Unpin>(
    stream: &mut S,
    reader: &mut Reader,
    head: &[u8],
    body: &[u8],
) -> io::Result<Option<Response>> {
    if waits(body.len()) {
        stream.write_all(head).await?;
        stream.flush().await?;
        while reader.interim == 0 {
            if let Some(response) = receive(stream, reader).await? {
                return Ok(Some(response));
            }
        }
        stream.write_all(body).await?;
    } else {
        stream.write_all(&[head, body].concat()).await?;
    }
    stream.flush().await?;
    Ok(None)
}

/// Gives `reader` what comes next from `stream`; the answer once it is complete.
async fn receive<S: AsyncRead + Unpin>(
    stream: &mut S,
    reader: &mut Reader,
) -> io::Result<Option<Response>> {
    let mut chunk = vec![0u8; 16384];
    let n = stream.read(&mut chunk).await?;
    if n == 0 {
        return reader.finish()?.map(Some).ok_or_else(|| {
            io::Error::new(io::ErrorKind::UnexpectedEof, "CUPS closed the connection")
        });
    }
    reader.feed(chunk.get(..n).unwrap_or_default())
}

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.to_owned())
}

/// The status, header fields and framing of an answer.
type Head = (u16, Vec<(String, String)>, Framing);

/// How the body of an answer ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Framing {
    /// After this many bytes.
    Length(usize),
    /// After the last chunk.
    Chunked,
    /// With the stream.
    Eof,
}

/// Where a chunked body is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Chunk {
    /// At a size line.
    Size,
    /// In the data of a chunk, with this many bytes to come.
    Data(usize),
    /// At the line break after a chunk's data.
    End,
}

/// Reads an answer as its bytes come: the header once, then the body as it arrives, so no byte
/// is looked at twice.
#[derive(Debug, Default)]
pub struct Reader {
    /// What came that isn't taken apart yet.
    pending: Vec<u8>,
    /// How far `pending` was searched for the end of the header.
    searched: usize,
    /// How many interim answers (`100 Continue`) came.
    interim: usize,
    /// The status, header fields and framing, once the header is read.
    head: Option<Head>,
    /// The body so far, without the chunk framing.
    body: Vec<u8>,
    chunk: Option<Chunk>,
}

impl Reader {
    /// Takes `bytes`; the answer once it is complete.
    ///
    /// # Errors
    ///
    /// If the answer is malformed or too large.
    pub fn feed(&mut self, bytes: &[u8]) -> io::Result<Option<Response>> {
        if self.pending.len() + self.body.len() + bytes.len() > MAX_RESPONSE + 64 * 1024 {
            return Err(invalid("CUPS's answer is too large"));
        }
        self.pending.extend_from_slice(bytes);
        while self.head.is_none() {
            // The end of the header may begin up to three bytes before what was searched.
            let from = self.searched.saturating_sub(3);
            let Some(at) = find(self.pending.get(from..).unwrap_or_default(), b"\r\n\r\n") else {
                self.searched = self.pending.len();
                if self.pending.len() > 64 * 1024 {
                    return Err(invalid("CUPS's answer has an oversized header"));
                }
                return Ok(None);
            };
            let end = from + at;
            let head = parse_head(self.pending.get(..end).unwrap_or_default())?;
            self.pending.drain(..end + 4);
            self.searched = 0;
            if (100..200).contains(&head.0) {
                // Interim answers come before the real one; a few at most.
                self.interim += 1;
                if self.interim > MAX_INTERIM {
                    return Err(invalid("CUPS sent too many interim answers"));
                }
                continue;
            }
            if head.2 == Framing::Chunked {
                self.chunk = Some(Chunk::Size);
            }
            self.head = Some(head);
        }
        self.body_step()
    }

    /// The answer at the end of the stream: a body without a length ends there.
    ///
    /// # Errors
    ///
    /// If the answer is cut off or malformed.
    pub fn finish(&mut self) -> io::Result<Option<Response>> {
        if let Some(response) = self.feed(&[])? {
            return Ok(Some(response));
        }
        match &self.head {
            None => Err(invalid("CUPS's answer has no complete header")),
            Some((status, headers, Framing::Eof)) => {
                let mut body = std::mem::take(&mut self.body);
                body.append(&mut self.pending);
                Ok(Some(Response {
                    status: *status,
                    headers: headers.clone(),
                    body,
                }))
            }
            Some(_) => Err(invalid("CUPS's answer is cut off")),
        }
    }

    /// Moves what came into the body; the answer once the body is complete.
    fn body_step(&mut self) -> io::Result<Option<Response>> {
        let Some(framing) = self.head.as_ref().map(|(_, _, framing)| *framing) else {
            return Ok(None);
        };
        let done = match framing {
            Framing::Length(length) => {
                let wanted = length.saturating_sub(self.body.len());
                let take = wanted.min(self.pending.len());
                self.body.extend(self.pending.drain(..take));
                self.body.len() == length
            }
            Framing::Eof => {
                self.body.append(&mut self.pending);
                if self.body.len() > MAX_RESPONSE {
                    return Err(invalid("CUPS's answer is too large"));
                }
                false
            }
            Framing::Chunked => self.dechunk()?,
        };
        if !done {
            return Ok(None);
        }
        Ok(self.head.as_ref().map(|(status, headers, _)| Response {
            status: *status,
            headers: headers.clone(),
            body: std::mem::take(&mut self.body),
        }))
    }

    /// Takes the chunks that came apart; true after the last one.
    fn dechunk(&mut self) -> io::Result<bool> {
        loop {
            match self.chunk {
                Some(Chunk::Size) => {
                    let Some(line_end) = find(&self.pending, b"\r\n") else {
                        if self.pending.len() > 1024 {
                            return Err(invalid("bad chunk size"));
                        }
                        return Ok(false);
                    };
                    let line =
                        String::from_utf8_lossy(self.pending.get(..line_end).unwrap_or_default())
                            .into_owned();
                    self.pending.drain(..line_end + 2);
                    let size = line.split(';').next().unwrap_or_default().trim();
                    let size =
                        usize::from_str_radix(size, 16).map_err(|_| invalid("bad chunk size"))?;
                    if size > MAX_RESPONSE || self.body.len() + size > MAX_RESPONSE {
                        return Err(invalid("CUPS's answer is too large"));
                    }
                    if size == 0 {
                        // The trailer isn't needed: the connection closes after the answer.
                        return Ok(true);
                    }
                    self.chunk = Some(Chunk::Data(size));
                }
                Some(Chunk::Data(left)) => {
                    let take = left.min(self.pending.len());
                    self.body.extend(self.pending.drain(..take));
                    if take < left {
                        self.chunk = Some(Chunk::Data(left - take));
                        return Ok(false);
                    }
                    self.chunk = Some(Chunk::End);
                }
                Some(Chunk::End) => {
                    if self.pending.len() < 2 {
                        return Ok(false);
                    }
                    if self.pending.get(..2) != Some(b"\r\n") {
                        return Err(invalid("bad chunk end"));
                    }
                    self.pending.drain(..2);
                    self.chunk = Some(Chunk::Size);
                }
                None => return Ok(false),
            }
        }
    }
}

/// The status, header fields and framing of a header (without its blank line).
fn parse_head(head: &[u8]) -> io::Result<Head> {
    let head = String::from_utf8_lossy(head);
    let mut lines = head.split("\r\n");
    let status_line = lines.next().unwrap_or_default();
    let mut parts = status_line.splitn(3, ' ');
    let version = parts.next().unwrap_or_default();
    if !version.starts_with("HTTP/1.") {
        return Err(invalid("CUPS's answer isn't HTTP/1"));
    }
    let status: u16 = parts
        .next()
        .and_then(|code| code.parse().ok())
        .ok_or_else(|| invalid("CUPS's answer has no status"))?;
    let headers: Vec<(String, String)> = lines
        .filter_map(|line| line.split_once(':'))
        .map(|(name, value)| (name.trim().to_ascii_lowercase(), value.trim().to_owned()))
        .collect();
    let chunked = headers.iter().any(|(name, value)| {
        name == "transfer-encoding" && value.to_ascii_lowercase().contains("chunked")
    });
    let mut length: Option<usize> = None;
    for (_, value) in headers.iter().filter(|(name, _)| name == "content-length") {
        let value: usize = value
            .parse()
            .map_err(|_| invalid("CUPS's answer has a bad length"))?;
        if length.is_some_and(|length| length != value) {
            return Err(invalid("CUPS's answer has two different lengths"));
        }
        length = Some(value);
    }
    let framing = if chunked {
        Framing::Chunked
    } else if let Some(length) = length {
        if length > MAX_RESPONSE {
            return Err(invalid("CUPS's answer is too large"));
        }
        Framing::Length(length)
    } else if (200..300).contains(&status) {
        Framing::Eof
    } else {
        // An error without a body length has no body worth waiting for.
        Framing::Length(0)
    };
    Ok((status, headers, framing))
}

#[cfg(test)]
/// The answer in `buffer`, fed at once; `None` while more is to come. At the end of the stream
/// (`eof`), a body without a length ends there.
///
/// # Errors
///
/// If the answer is malformed or too large.
fn parse(buffer: &[u8], eof: bool) -> io::Result<Option<Response>> {
    let mut reader = Reader::default();
    match reader.feed(buffer)? {
        Some(response) => Ok(Some(response)),
        None if eof => reader.finish(),
        None => Ok(None),
    }
}

/// Where `needle` first is in `haystack`.
fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

#[cfg(test)]
mod tests {
    use std::pin::Pin;
    use std::task::{Context, Poll};

    use super::*;

    #[test]
    fn the_web_interface_is_at_the_port_in_use() {
        assert_eq!(
            Endpoint::Socket("/run/cups/cups.sock".into()).web_interface(),
            "http://localhost:631/"
        );
        assert_eq!(
            Endpoint::Loopback(Loopback::V6, 8631).web_interface(),
            "http://[::1]:8631/"
        );
        assert_eq!(
            Endpoint::Loopback(Loopback::Localhost, 632).web_interface(),
            "http://localhost:632/"
        );
        assert_eq!(Endpoint::Default.web_interface(), "http://localhost:631/");
    }

    #[test]
    fn the_default_is_the_socket_while_it_exists() {
        let socket = |p: &Path| p == Path::new("/var/run/cups/cups.sock");
        assert_eq!(
            Endpoint::Default.resolved_with(socket),
            Endpoint::Socket("/var/run/cups/cups.sock".into())
        );
        assert_eq!(
            Endpoint::Default.resolved_with(|_| false),
            Endpoint::Loopback(Loopback::Localhost, 631)
        );
        let fixed = Endpoint::Loopback(Loopback::V4, 8631);
        assert_eq!(fixed.resolved_with(socket), fixed);
    }

    #[test]
    fn a_request_has_the_ipp_headers() {
        let bytes = head("/admin/", 3, Some("PeerCred alice"));
        let text = String::from_utf8(bytes).unwrap();
        assert!(text.starts_with("POST /admin/ HTTP/1.1\r\nHost: localhost\r\n"));
        assert!(text.contains("Content-Type: application/ipp\r\nContent-Length: 3\r\n"));
        assert!(text.contains("Authorization: PeerCred alice\r\n"));
        assert!(!text.contains("Expect"));
        assert!(text.ends_with("\r\n\r\n"));
    }

    /// Serves one connection on a socket of its own with `serve`, and posts `body` to it.
    fn posted(
        body: &[u8],
        serve: impl FnOnce(UnixStream) + Send + 'static,
    ) -> io::Result<Response> {
        let dir = tempfile::tempdir().unwrap();
        let socket = dir.path().join("cups.sock");
        let listener = std::os::unix::net::UnixListener::bind(&socket).unwrap();
        let server = std::thread::spawn(move || serve(listener.accept().unwrap().0));
        let answer = async_io::block_on(post(
            &Endpoint::Socket(socket),
            "/admin/",
            body,
            None,
            Duration::from_secs(10),
        ));
        server.join().unwrap();
        answer
    }

    /// Reads the header of a request from `stream`.
    fn read_head(stream: &mut UnixStream) -> String {
        use std::io::Read;
        let mut head = Vec::new();
        while !head.ends_with(b"\r\n\r\n") {
            let mut byte = [0];
            stream.read_exact(&mut byte).unwrap();
            head.extend(byte);
        }
        String::from_utf8(head).unwrap()
    }

    #[test]
    fn a_refusal_of_a_large_request_is_read_before_its_body_is_sent() {
        use std::io::Write;
        let answer = posted(&vec![b'x'; 3 * 1024 * 1024], |mut stream| {
            assert!(read_head(&mut stream).contains("Expect: 100-continue\r\n"));
            stream
                .write_all(b"HTTP/1.1 401 Unauthorized\r\nContent-Length: 0\r\n\r\n")
                .unwrap();
        });
        assert_eq!(answer.unwrap().status, 401);
    }

    /// Answers that the user may not do it.
    fn refuse(stream: &mut UnixStream) {
        use std::io::Write;
        stream
            .write_all(b"HTTP/1.1 401 Unauthorized\r\nContent-Length: 0\r\n\r\n")
            .unwrap();
    }

    #[test]
    fn a_refusal_right_after_the_header_is_read_although_the_connection_closes() {
        use std::io::{Read, Write};
        // Often: whether the connection closes before everything is written is a race. One read
        // takes the header, so the connection closes as soon as it can.
        for _ in 0..2000 {
            let answer = posted(b"a small body", |mut stream| {
                assert_ne!(stream.read(&mut [0; 4096]).unwrap(), 0);
                refuse(&mut stream);
            });
            assert_eq!(answer.unwrap().status, 401);
        }
        for _ in 0..30 {
            let answer = posted(&vec![b'x'; 3 * 1024 * 1024], |mut stream| {
                read_head(&mut stream);
                stream.write_all(b"HTTP/1.1 100 Continue\r\n\r\n").unwrap();
                // Takes the start of the body and then no more.
                stream.read_exact(&mut [0; 1024]).unwrap();
                refuse(&mut stream);
            });
            assert_eq!(answer.unwrap().status, 401);
        }
    }

    /// A connection that takes `takes` bytes and then is closed, with `answer` to read.
    struct Closing {
        takes: usize,
        answer: &'static [u8],
    }

    impl AsyncWrite for Closing {
        fn poll_write(
            mut self: Pin<&mut Self>,
            _: &mut Context<'_>,
            bytes: &[u8],
        ) -> Poll<io::Result<usize>> {
            let taken = bytes.len().min(self.takes);
            self.takes -= taken;
            Poll::Ready(if taken == 0 {
                Err(io::ErrorKind::BrokenPipe.into())
            } else {
                Ok(taken)
            })
        }

        fn poll_flush(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
            Poll::Ready(Ok(()))
        }

        fn poll_close(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
            Poll::Ready(Ok(()))
        }
    }

    impl AsyncRead for Closing {
        fn poll_read(
            mut self: Pin<&mut Self>,
            cx: &mut Context<'_>,
            buffer: &mut [u8],
        ) -> Poll<io::Result<usize>> {
            Pin::new(&mut self.answer).poll_read(cx, buffer)
        }
    }

    #[test]
    fn what_a_closed_connection_answered_counts() {
        let head = head("/admin/", 4, None);
        let refusal = b"HTTP/1.1 401 Unauthorized\r\nContent-Length: 0\r\n\r\n";
        for takes in [1, head.len(), head.len() + 2] {
            let sent = |answer| async_io::block_on(send(Closing { takes, answer }, &head, b"body"));
            assert_eq!(sent(refusal).unwrap().status, 401);
            // Without a whole answer, the error is that of writing.
            for answer in [&b""[..], &refusal[..20]] {
                let error = sent(answer).unwrap_err();
                assert_eq!(error.kind(), io::ErrorKind::BrokenPipe);
            }
        }
    }

    #[test]
    fn a_body_that_cannot_be_sent_is_the_error_without_an_answer() {
        use std::io::Write;
        let answer = posted(&vec![b'x'; 3 * 1024 * 1024], |mut stream| {
            read_head(&mut stream);
            stream.write_all(b"HTTP/1.1 100 Continue\r\n\r\n").unwrap();
        });
        assert!(is_closed(&answer.unwrap_err()));
    }

    #[test]
    fn a_large_body_follows_the_go_ahead() {
        use std::io::{Read, Write};
        let size = 3 * 1024 * 1024;
        let answer = posted(&vec![b'x'; size], move |mut stream| {
            read_head(&mut stream);
            stream.write_all(b"HTTP/1.1 100 Continue\r\n\r\n").unwrap();
            let mut body = vec![0; size];
            stream.read_exact(&mut body).unwrap();
            assert!(body.iter().all(|byte| *byte == b'x'));
            stream
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok")
                .unwrap();
        });
        assert_eq!(answer.unwrap().body, b"ok");
    }

    #[test]
    fn answers_with_a_length_are_read_when_complete() {
        let answer =
            b"HTTP/1.1 200 OK\r\nContent-Type: application/ipp\r\nContent-Length: 4\r\n\r\nab";
        assert_eq!(parse(answer, false).unwrap(), None);
        assert!(parse(answer, true).is_err());
        let full = [answer.as_slice(), b"cd"].concat();
        let response = parse(&full, false).unwrap().unwrap();
        assert_eq!(response.status, 200);
        assert_eq!(response.body, b"abcd");
        assert_eq!(response.header("content-type"), Some("application/ipp"));
    }

    #[test]
    fn only_transfer_encoding_says_an_answer_is_chunked() {
        let answer = b"HTTP/1.1 200 OK\r\nServer: chunked/1.0\r\nContent-Length: 2\r\n\r\nok";
        assert_eq!(parse(answer, false).unwrap().unwrap().body, b"ok");
    }

    #[test]
    fn a_header_of_up_to_64_kib_is_waited_for() {
        let mut reader = Reader::default();
        let mut head = b"HTTP/1.1 200 OK\r\nX-Long: ".to_vec();
        head.extend(vec![b'a'; 60 * 1024]);
        assert_eq!(reader.feed(&head).unwrap(), None);
        assert!(reader.feed(&vec![b'a'; 8 * 1024]).is_err());
    }

    #[test]
    fn chunked_answers_are_joined() {
        let answer =
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nabc\r\n2;x=y\r\nde\r\n";
        assert_eq!(parse(answer, false).unwrap(), None);
        let full = [answer.as_slice(), b"0\r\n\r\n"].concat();
        assert_eq!(parse(&full, false).unwrap().unwrap().body, b"abcde");
    }

    #[test]
    fn interim_answers_are_skipped_and_others_end_with_the_stream() {
        let answer = b"HTTP/1.1 100 Continue\r\n\r\nHTTP/1.1 401 Unauthorized\r\nWWW-Authenticate: Basic realm=\"CUPS\", PeerCred\r\n\r\n";
        // An error without a length has no body to wait for.
        let response = parse(answer, false).unwrap().unwrap();
        assert_eq!(response.status, 401);
        assert_eq!(
            response.header("www-authenticate"),
            Some("Basic realm=\"CUPS\", PeerCred")
        );
    }

    #[test]
    fn an_answer_fed_byte_by_byte_is_read_once_complete() {
        let answer = b"HTTP/1.1 100 Continue\r\n\r\nHTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nabc\r\n2\r\nde\r\n0\r\n\r\n";
        let mut reader = Reader::default();
        let mut response = None;
        for (i, byte) in answer.iter().enumerate() {
            let got = reader.feed(&[*byte]).unwrap();
            if got.is_some() {
                assert!(i >= answer.len() - 5, "complete too early at {i}");
                response = got;
                break;
            }
        }
        assert_eq!(response.unwrap().body, b"abcde");
        let mut reader = Reader::default();
        assert_eq!(
            reader.feed(b"HTTP/1.1 200 OK\r\n\r\nall of it").unwrap(),
            None
        );
        assert_eq!(reader.finish().unwrap().unwrap().body, b"all of it");
    }

    #[test]
    fn interim_answers_and_lengths_are_limited() {
        let interim = b"HTTP/1.1 100 Continue\r\n\r\n".repeat(100_000);
        assert!(parse(&interim, false).is_err());
        let two = b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nContent-Length: 3\r\n\r\nabc";
        assert!(parse(two, false).is_err());
        let same = b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nContent-Length: 2\r\n\r\nab";
        assert_eq!(parse(same, false).unwrap().unwrap().body, b"ab");
        let mut reader = Reader::default();
        assert!(reader.feed(&vec![b'a'; MAX_RESPONSE + 128 * 1024]).is_err());
    }

    /// A header of exactly `size` bytes, with `field` and a padding field.
    fn head_of(field: &str, size: usize) -> Vec<u8> {
        let start = format!("HTTP/1.1 200 OK\r\n{field}\r\nX-Pad: ");
        let pad = size - start.len() - "\r\n\r\n".len();
        format!("{start}{}\r\n\r\n", "a".repeat(pad)).into_bytes()
    }

    #[test]
    fn an_answer_of_exactly_the_limit_is_read_and_one_byte_more_is_not() {
        // The largest header and the largest body, in one read.
        let head = head_of(&format!("Content-Length: {MAX_RESPONSE}"), 64 * 1024);
        let answer = [head, vec![b'b'; MAX_RESPONSE]].concat();
        let response = parse(&answer, false).unwrap().unwrap();
        assert_eq!(response.body.len(), MAX_RESPONSE);
        let more = [answer.as_slice(), b"b"].concat();
        assert!(parse(&more, false).is_err());
    }

    #[test]
    fn a_body_growing_past_the_limit_over_several_reads_is_refused() {
        let mut reader = Reader::default();
        assert_eq!(reader.feed(b"HTTP/1.1 200 OK\r\n\r\n").unwrap(), None);
        let piece = vec![b'b'; MAX_RESPONSE / 4];
        for _ in 0..4 {
            assert_eq!(reader.feed(&piece).unwrap(), None);
        }
        assert!(reader.feed(b"b").is_err());
        // Up to the limit, the stream's end ends the body.
        let mut reader = Reader::default();
        assert_eq!(reader.feed(b"HTTP/1.1 200 OK\r\n\r\n").unwrap(), None);
        for _ in 0..4 {
            assert_eq!(reader.feed(&piece).unwrap(), None);
        }
        assert_eq!(reader.finish().unwrap().unwrap().body.len(), MAX_RESPONSE);
    }

    #[test]
    fn chunks_that_each_fit_are_refused_together_past_the_limit() {
        let chunked = |sizes: &[usize]| {
            let mut answer = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n".to_vec();
            for &size in sizes {
                answer.extend(format!("{size:x}\r\n").bytes());
                answer.extend(vec![b'c'; size]);
                answer.extend(b"\r\n");
            }
            answer.extend(b"0\r\n\r\n");
            parse(&answer, false)
        };
        let half = MAX_RESPONSE / 2;
        assert_eq!(
            chunked(&[half, half]).unwrap().unwrap().body.len(),
            MAX_RESPONSE
        );
        assert_eq!(
            chunked(&[MAX_RESPONSE]).unwrap().unwrap().body.len(),
            MAX_RESPONSE
        );
        assert!(chunked(&[MAX_RESPONSE, 1]).is_err());
        assert!(chunked(&[half, half, 1]).is_err());
    }

    #[test]
    fn garbage_is_an_error() {
        assert!(parse(b"SSH-2.0\r\n\r\n", false).is_err());
        assert!(parse(b"HTTP/1.1 OK\r\n\r\n", false).is_err());
        assert!(
            parse(
                b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\nzz\r\n",
                false
            )
            .is_err()
        );
        assert!(
            parse(
                b"HTTP/1.1 200 OK\r\nContent-Length: 99999999999\r\n\r\n",
                false
            )
            .is_err()
        );
    }

    #[test]
    fn a_header_may_reach_64_kib_but_not_pass_it() {
        let mut reader = Reader::default();
        let mut head = b"HTTP/1.1 200 OK\r\nX-Long: ".to_vec();
        head.resize(64 * 1024, b'a');
        assert_eq!(reader.feed(&head).unwrap(), None);
        assert!(reader.feed(b"a").is_err());
    }
}
