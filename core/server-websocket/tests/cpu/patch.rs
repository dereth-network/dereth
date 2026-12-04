//! The patch stream: a connection that asks for the patch path is served by the server's route,
//! as fast as the client grants and no faster, and one that has not yet sent its hello holds
//! little for long.

use std::io::{self, Write as _};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use dereth_server_websocket::endpoint::{
    Endpoint, EndpointConfig, PatchHandler, PatchRoute, PatchSocket, PATCH_MOST_CREDIT,
    PATCH_WAITING_PER_IP, PATCH_WINDOW,
};
use tungstenite::client::IntoClientRequest;
use tungstenite::http::StatusCode;
use tungstenite::protocol::frame::coding::CloseCode;
use tungstenite::{Message, WebSocket};

use super::HANG;

const MIB: usize = 1 << 20;

/// A route whose stream is `bytes` of a pattern, for the hello `b"hello"` alone; it keeps every
/// hello it is given and the address it came from.
struct Pattern {
    bytes: usize,
    stall: Duration,
    seen: Mutex<Vec<(Vec<u8>, IpAddr)>>,
}

fn byte(i: usize) -> u8 {
    u8::try_from(i % 251).expect("under 251")
}

impl PatchRoute for Pattern {
    fn serve(&self, hello: &[u8], ip: IpAddr, out: &mut PatchSocket<'_>) -> io::Result<()> {
        self.seen.lock().expect("seen").push((hello.to_vec(), ip));
        if hello != b"hello" {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "no such ticket",
            ));
        }
        out.set_stall(self.stall);
        let block: Vec<u8> = (0..MIB).map(byte).collect();
        let mut left = self.bytes;
        while left > 0 {
            let n = left.min(MIB);
            out.write_all(&block[..n])?;
            left -= n;
        }
        Ok(())
    }
}

fn pattern(bytes: usize, stall: Duration) -> Arc<Pattern> {
    Arc::new(Pattern {
        bytes,
        stall,
        seen: Mutex::new(Vec::new()),
    })
}

/// An endpoint on loopback that admits `origins`, serving patch streams with `route`.
fn endpoint(route: Option<Arc<Pattern>>, origins: &[&str], hello: Duration) -> Endpoint {
    let mut cfg = EndpointConfig::plain(SocketAddr::from((Ipv4Addr::LOCALHOST, 0)), origins);
    cfg.patch = route.map(|r| PatchHandler(r as Arc<dyn PatchRoute>));
    cfg.patch_hello = hello;
    Endpoint::bind(cfg, 2).expect("binds")
}

/// A client of `e` at `path`, from a page at `origin`.
fn open(
    e: &Endpoint,
    path: &str,
    origin: Option<&str>,
) -> Result<WebSocket<TcpStream>, tungstenite::Error> {
    let stream = TcpStream::connect(e.local_addr()).expect("connects");
    let mut request = format!("ws://{}{path}", e.local_addr()).into_client_request()?;
    if let Some(origin) = origin {
        request
            .headers_mut()
            .insert("Origin", origin.parse().expect("an origin"));
    }
    match tungstenite::client(request, stream) {
        Ok((ws, _)) => Ok(ws),
        Err(tungstenite::HandshakeError::Failure(e)) => Err(e),
        Err(tungstenite::HandshakeError::Interrupted(_)) => panic!("the stream blocks"),
    }
}

fn refused_status(got: Result<WebSocket<TcpStream>, tungstenite::Error>) -> StatusCode {
    match got {
        Err(tungstenite::Error::Http(answer)) => answer.status(),
        Err(e) => panic!("another failure: {e}"),
        Ok(_) => panic!("it was let in"),
    }
}

fn grant(ws: &mut WebSocket<TcpStream>, n: u32) {
    ws.send(Message::Binary(n.to_le_bytes().to_vec().into()))
        .expect("granted");
}

/// What the client reads until the connection closes: the stream's bytes, and the close's code.
/// With `granting`, each message's bytes are granted back as they come; with `stop_at`, the client
/// closes once it has that many.
fn read_to_close(
    ws: &mut WebSocket<TcpStream>,
    granting: bool,
    stop_at: Option<usize>,
) -> (Vec<u8>, Option<CloseCode>) {
    ws.get_mut()
        .set_read_timeout(Some(HANG))
        .expect("a guard against a hang");
    let (mut got, mut code) = (Vec::new(), None);
    loop {
        match ws.read() {
            Ok(Message::Binary(m)) => {
                got.extend_from_slice(&m);
                if granting {
                    let _ = ws.send(Message::Binary(
                        u32::try_from(m.len())
                            .expect("a message")
                            .to_le_bytes()
                            .to_vec()
                            .into(),
                    ));
                }
                if stop_at.is_some_and(|n| got.len() >= n) && code.is_none() {
                    let _ = ws.close(None);
                    code = Some(CloseCode::Normal);
                }
            }
            Ok(Message::Close(frame)) => {
                if code.is_none() {
                    code = frame.map(|f| f.code);
                }
            }
            Ok(_) => {}
            Err(tungstenite::Error::Io(e)) if e.kind() == io::ErrorKind::WouldBlock => {
                panic!("nothing came within the guard")
            }
            Err(_) => return (got, code),
        }
    }
}

/// A connection to the patch path is served by the server's route with its hello and its client's
/// address, as fast as the client grants; it is no game connection, and it closes normally once its
/// stream is sent.
/// Behaviour: none (the browser's patch stream; Empyrean's tests hold it to the bulk stream's bytes)
#[test]
fn a_patch_connection_is_served_by_the_route_and_is_no_game_connection() {
    let route = pattern(10 * MIB + 5, HANG);
    let e = endpoint(Some(Arc::clone(&route)), &[], HANG);
    let mut ws = open(&e, "/patch", None).expect("let in");
    ws.send(Message::Binary(b"hello".to_vec().into()))
        .expect("the hello");
    let (got, code) = read_to_close(&mut ws, true, None);
    assert_eq!(e.connections(), 0, "no game connection");
    assert_eq!(code, Some(CloseCode::Normal));
    assert_eq!(got.len(), 10 * MIB + 5);
    assert!(
        got.iter().enumerate().all(|(i, &b)| b == byte(i % MIB)),
        "every byte as the route wrote it"
    );
    let seen = route.seen.lock().expect("seen").clone();
    assert_eq!(
        seen,
        vec![(b"hello".to_vec(), IpAddr::from(Ipv4Addr::LOCALHOST))]
    );
}

/// A server with no patch route refuses the patch path (`404`), and still takes game connections.
/// Behaviour: none (the browser's patch stream, on a server that serves none)
#[test]
fn without_a_route_the_patch_path_is_refused() {
    let e = endpoint(None, &[], HANG);
    assert_eq!(
        refused_status(open(&e, "/patch", None)),
        StatusCode::NOT_FOUND
    );
    assert!(open(&e, "/", None).is_ok(), "a game connection");
}

/// A page from an origin the settings don't list is refused on the patch path as on any other.
/// Behaviour: none (the browser's patch stream keeps the endpoint's origins)
#[test]
fn a_page_from_an_origin_not_listed_is_refused_on_the_patch_path_too() {
    let e = endpoint(Some(pattern(MIB, HANG)), &["https://play.example"], HANG);
    assert_eq!(
        refused_status(open(&e, "/patch", Some("https://elsewhere.example"))),
        StatusCode::FORBIDDEN
    );
    assert!(open(&e, "/patch", Some("https://play.example")).is_ok());
}

/// A stream sends its window and then only what the client grants: granted 1 MiB, it has sent the
/// window and that 1 MiB when the client closes, and nothing more.
/// Behaviour: none (the browser's patch stream is paced by its client)
#[test]
fn a_patch_stream_sends_its_window_and_then_only_what_the_client_grants() {
    let e = endpoint(Some(pattern(32 * MIB, HANG)), &[], HANG);
    let mut ws = open(&e, "/patch", None).expect("let in");
    ws.send(Message::Binary(b"hello".to_vec().into()))
        .expect("the hello");
    grant(&mut ws, 1 << 20);
    let window = usize::try_from(PATCH_WINDOW).expect("small");
    let (got, _) = read_to_close(&mut ws, false, Some(window + MIB));
    assert_eq!(got.len(), window + MIB);
}

/// However much the client grants, the stream holds at most its most of it unsent: granted 4 GiB
/// at once, it sends what it had left of its window and that most, and then waits.
/// Behaviour: none (the browser's patch stream, against a client that grants without limit)
#[test]
fn a_patch_stream_holds_no_more_of_a_grant_than_its_most() {
    let e = endpoint(
        Some(pattern(64 * MIB, Duration::from_millis(500))),
        &[],
        HANG,
    );
    let mut ws = open(&e, "/patch", None).expect("let in");
    ws.send(Message::Binary(b"hello".to_vec().into()))
        .expect("the hello");
    grant(&mut ws, u32::MAX);
    let (got, code) = read_to_close(&mut ws, false, None);
    let (window, most) = (
        usize::try_from(PATCH_WINDOW).expect("small"),
        usize::try_from(PATCH_MOST_CREDIT).expect("small"),
    );
    assert!(
        (most..=window + most).contains(&got.len()),
        "{} bytes sent",
        got.len()
    );
    assert_eq!(code, Some(CloseCode::Policy), "ended for want of a grant");
}

/// A patch connection that sends no hello is closed at its deadline, and gives its place back.
/// Behaviour: none (an idle connection to the patch path holds nothing for long)
#[test]
fn a_patch_connection_that_sends_no_hello_is_closed_at_its_deadline() {
    let e = endpoint(Some(pattern(MIB, HANG)), &[], Duration::from_millis(100));
    for _ in 0..=PATCH_WAITING_PER_IP {
        let mut ws = open(&e, "/patch", None).expect("let in");
        let (got, _) = read_to_close(&mut ws, false, None);
        assert!(got.is_empty());
    }
}

/// An address may have only so many patch connections waiting for their hello: the next is closed
/// at once. One that sends a hello the route refuses is closed, and gives its place back.
/// Behaviour: none (connections to the patch path can't pile up from one address)
#[test]
fn an_address_has_only_so_many_patch_connections_waiting_for_their_hello() {
    let route = pattern(MIB, HANG);
    let e = endpoint(Some(Arc::clone(&route)), &[], HANG);
    let mut waiting: Vec<WebSocket<TcpStream>> = (0..PATCH_WAITING_PER_IP)
        .map(|_| open(&e, "/patch", None).expect("let in"))
        .collect();
    let mut past = open(&e, "/patch", None).expect("the handshake");
    assert_eq!(
        read_to_close(&mut past, false, None),
        (Vec::new(), Some(CloseCode::Policy))
    );
    let mut junk = waiting.pop().expect("one");
    junk.send(Message::Binary(b"junk".to_vec().into()))
        .expect("sent");
    assert_eq!(
        read_to_close(&mut junk, false, None),
        (Vec::new(), Some(CloseCode::Policy))
    );
    let mut next = open(&e, "/patch", None).expect("let in");
    next.send(Message::Binary(b"hello".to_vec().into()))
        .expect("the hello");
    let (got, code) = read_to_close(&mut next, true, None);
    assert_eq!((got.len(), code), (MIB, Some(CloseCode::Normal)));
    drop(waiting);
}
