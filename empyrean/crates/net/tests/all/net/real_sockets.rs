//! Vectors: loopback UDP login case in this module
//! A client logs in over loopback UDP without either side falling back on a timer.
//! Fixture: loopback UDP sockets and the shared client transport.

// V268, V282.

use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use empyrean_common::clock::{Clock, VirtualClock};
use empyrean_net::driver::udp::UdpDriver;
use empyrean_net::testing::{ClientStatus, TestAccounts, TestClient};
use empyrean_net::{ClockSnapshot, Event, NetConfig, PortKind, ServerNet};

/// How long a datagram that never comes is waited for: a guard against a hang, not a limit.
const HANG: Duration = Duration::from_secs(60);

/// The least time the server leaves between two bundles to one session.
const BETWEEN_BUNDLES: Duration = Duration::from_millis(5);

/// Both sides' clock moves only when an answer reaches the client, and then by no more than the
/// server leaves between two bundles. So neither side ever sends anything again because time passed:
/// the login completes only if each step is answered on the arrival of the one before it, on `P`
/// and on `P + 1`.
#[test]
fn a_client_logs_in_over_real_sockets_without_waiting() {
    let loopback = IpAddr::V4(Ipv4Addr::LOCALHOST);
    let driver = UdpDriver::bind(loopback, 0).expect("bind P and P + 1");
    let server_addr = driver.local_addr(PortKind::C2S).expect("addr");
    let s2c = driver.local_addr(PortKind::S2C).expect("addr");
    assert_eq!(s2c.port(), server_addr.port() + 1);

    let clock = Arc::new(VirtualClock::default());
    let server_clock = Arc::clone(&clock);
    let now = move || {
        let seconds = server_clock.monotonic().as_secs_f64();
        ClockSnapshot::take(&*server_clock, seconds)
    };
    let stop = Arc::new(AtomicBool::new(false));
    let stop_server = Arc::clone(&stop);
    let server = std::thread::spawn(move || {
        let mut net = ServerNet::new(
            NetConfig {
                port: server_addr.port(),
                ..NetConfig::default()
            },
            crate::common::messages(),
        );
        let mut accounts = TestAccounts::default();
        while !stop_server.load(Ordering::SeqCst) {
            driver.pump(&mut net, Duration::from_millis(1), &now);
            let events: Vec<Event> = net.events().collect();
            for e in events {
                if let Event::LoginRequest {
                    session, request, ..
                } = e
                {
                    accounts.answer(&mut net, session, &request, now());
                }
            }
        }
        driver.shutdown();
    });

    let socket = UdpSocket::bind(SocketAddr::new(loopback, 0)).expect("client socket");
    socket.set_read_timeout(Some(HANG)).expect("timeout");
    let addr = socket.local_addr().expect("addr");
    let mut client = TestClient::new(addr, server_addr, "sockets", "pw");
    let mut buf = [0u8; 2048];
    loop {
        client.tick(clock.monotonic().as_secs_f64());
        for (to, bytes) in client.take_outgoing() {
            socket.send_to(&bytes, to).expect("send");
        }
        if client.status() == ClientStatus::Connected {
            break;
        }
        let (n, from) = socket
            .recv_from(&mut buf)
            .unwrap_or_else(|e| panic!("no answer in {:?}: {e}", client.status()));
        clock.advance(BETWEEN_BUNDLES);
        client.handle_datagram(from, &buf[..n], clock.monotonic().as_secs_f64());
    }
    stop.store(true, Ordering::SeqCst);
    server.join().expect("server thread");

    assert_eq!(
        client.login_requests_sent, 1,
        "the first LoginRequest was answered"
    );
    assert_eq!(
        client.connect_responses_sent, 1,
        "the first ConnectResponse on P + 1 was answered"
    );
}
