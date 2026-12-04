//! Divergence: V519
//! The patch stream over the WebSocket endpoint: a connection to `/patch` that sends a ticket's
//! hello reads the same bytes as the TCP stream for that ticket, as fast as its client grants;
//! the ticket opens once, and only from its session's address; a connection whose hello is none
//! is closed and holds none of the world's streams.
//! Fixture: loopback sockets, the stream's listener and records made in the test.

use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream};
use std::sync::Arc;
use std::time::Duration;

use empyrean_dat::{DatDatabaseType, FakeDats};
use empyrean_server::websocket::{patch_route, EndpointConfig, WebSocketEndpoint};
use empyrean_world::managers::bulk_patch::{BulkItem, Limits, Service};
use tungstenite::client::IntoClientRequest;
use tungstenite::protocol::frame::coding::CloseCode;
use tungstenite::{Message, WebSocket};

/// A guard against a hang, not the time a step is expected to take.
const HANG: Duration = Duration::from_secs(120);
const FIRST: u32 = 0x0600_0100;
const RECORDS: u32 = 40;
const SIZE: usize = 300 * 1024;

const LOOPBACK: IpAddr = IpAddr::V4(Ipv4Addr::LOCALHOST);

/// The stream's listener, its tickets opening only from their session's address.
fn service() -> Arc<Service> {
    Service::listen(SocketAddr::new(LOOPBACK, 0), Limits::default()).expect("listens")
}

/// A ticket for [`RECORDS`] records of [`SIZE`], some compressed, opening from `address`.
fn offer(service: &Service, address: IpAddr) -> [u8; 16] {
    let mut fake = FakeDats::new();
    for n in 0..RECORDS {
        let bytes = (0..SIZE)
            .map(|i| u8::try_from((i * 7 + n as usize * 13) % 251).expect("a byte"))
            .collect();
        fake = fake.with_raw(DatDatabaseType::Portal, FIRST + n, bytes);
    }
    let items = (0..RECORDS)
        .map(|n| BulkItem {
            id: FIRST + n,
            db: DatDatabaseType::Portal,
            compress: n % 3 == 0,
        })
        .collect();
    service
        .offer(
            items,
            fake.build().expect("fake dats"),
            Arc::default(),
            "a client",
            address,
        )
        .expect("a ticket")
}

/// The stream's hello for `token`: its magic, its version (1) and the token.
fn hello(token: [u8; 16]) -> Vec<u8> {
    let mut h = b"DBLK".to_vec();
    h.extend_from_slice(&1u32.to_le_bytes());
    h.extend_from_slice(&token);
    h
}

/// The TCP stream `token` opens, whole.
fn over_tcp(service: &Service, token: [u8; 16]) -> Vec<u8> {
    let mut s = TcpStream::connect((LOOPBACK, service.port())).expect("connects");
    s.set_read_timeout(Some(HANG)).expect("set");
    s.write_all(&hello(token)).expect("the hello");
    let mut out = Vec::new();
    s.read_to_end(&mut out).expect("the stream");
    out
}

/// An endpoint on loopback that serves `service`'s streams; a trusted proxy on loopback when
/// `proxied`.
fn endpoint(service: &Arc<Service>, proxied: bool) -> WebSocketEndpoint {
    let mut cfg = EndpointConfig::plain(SocketAddr::new(LOOPBACK, 0), &[]);
    cfg.patch = Some(patch_route(Arc::clone(service)));
    if proxied {
        cfg.trusted_proxies = vec![LOOPBACK];
    }
    WebSocketEndpoint::bind(cfg).expect("binds")
}

/// What the WebSocket stream sends for the hello `hello`, the client granting what it reads,
/// through a proxy that names the client `forwarded`: its bytes, and how it was closed.
fn over_websocket(
    e: &WebSocketEndpoint,
    hello: &[u8],
    forwarded: Option<&str>,
) -> (Vec<u8>, Option<CloseCode>) {
    let stream = TcpStream::connect(e.local_addr()).expect("connects");
    let mut request = format!("ws://{}/patch", e.local_addr())
        .into_client_request()
        .expect("a request");
    if let Some(f) = forwarded {
        request
            .headers_mut()
            .insert("X-Forwarded-For", f.parse().expect("an address"));
    }
    let (mut ws, _): (WebSocket<TcpStream>, _) =
        tungstenite::client(request, stream).expect("let in");
    ws.get_mut().set_read_timeout(Some(HANG)).expect("set");
    ws.send(Message::Binary(hello.to_vec().into()))
        .expect("the hello");
    let (mut got, mut code) = (Vec::new(), None);
    loop {
        match ws.read() {
            Ok(Message::Binary(m)) => {
                got.extend_from_slice(&m);
                let grant = u32::try_from(m.len()).expect("a message").to_le_bytes();
                let _ = ws.send(Message::Binary(grant.to_vec().into()));
            }
            Ok(Message::Close(frame)) => code = frame.map(|f| f.code),
            Ok(_) => {}
            Err(tungstenite::Error::Io(e)) if e.kind() == std::io::ErrorKind::WouldBlock => {
                panic!("nothing came within the guard")
            }
            Err(_) => return (got, code),
        }
    }
}

/// A ticket's hello over the endpoint reads the same bytes the TCP stream sends for a ticket of
/// the same records, and opens its ticket once.
#[test]
fn the_websocket_stream_carries_the_tcp_streams_bytes_and_its_ticket_opens_once() {
    let service = service();
    let e = endpoint(&service, false);
    let expected = over_tcp(&service, offer(&service, LOOPBACK));
    assert!(expected.len() > 4 * SIZE, "a stream past the first window");
    let token = offer(&service, LOOPBACK);
    let (got, code) = over_websocket(&e, &hello(token), None);
    assert_eq!(code, Some(CloseCode::Normal));
    assert_eq!(got, expected);
    let (again, code) = over_websocket(&e, &hello(token), None);
    assert_eq!((again.len(), code), (0, Some(CloseCode::Policy)));
    assert_eq!(service.held(), 0, "every stream given back");
}

/// Through a trusted proxy, a hello opens a ticket only for the client address the proxy names:
/// from another, it opens nothing and leaves the ticket for its own client.
#[test]
fn a_ticket_opens_over_the_websocket_only_from_its_sessions_address() {
    let service = service();
    let e = endpoint(&service, true);
    let token = offer(&service, "198.51.100.4".parse().expect("an address"));
    let (got, code) = over_websocket(&e, &hello(token), Some("203.0.113.9"));
    assert_eq!((got.len(), code), (0, Some(CloseCode::Policy)));
    let (got, code) = over_websocket(&e, &hello(token), Some("198.51.100.4"));
    assert_eq!(code, Some(CloseCode::Normal));
    assert!(!got.is_empty());
}

/// A connection whose hello is none is closed, and holds none of the world's streams.
#[test]
fn a_connection_whose_hello_is_none_is_closed_and_holds_no_stream() {
    let service = service();
    let e = endpoint(&service, false);
    for junk in [&b"junk"[..], &[0u8; 24][..]] {
        let (got, code) = over_websocket(&e, junk, None);
        assert_eq!((got.len(), code), (0, Some(CloseCode::Policy)));
    }
    assert_eq!((service.peak(), service.turned_away()), (0, 0));
}
