//! The bus between a player's clients on this machine (`peers.local`), over loopback datagrams.
//!
//! Each client binds a datagram socket on the loopback address and lists its port as a file,
//! `<port>.peer`, in a folder the clients share; a message goes to every other port listed there.
//! A listing nobody has refreshed for a minute is a client that has gone, and is removed. Nothing
//! leaves the machine: the socket is bound to the loopback address, a message goes only to a
//! loopback port, a listing that is not a plain port number is ignored, and a datagram from
//! anywhere but this machine is dropped. What a plugin may send (its size, how often, to how many
//! clients) is the plugin host's to check before a message gets here.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use dereth_plugin_host::{PeerMessage, PluginPeers};

/// How long a client's listing lives without being refreshed, in seconds.
pub const PEER_STALE_SECS: u64 = 60;

/// How often a client refreshes its listing, in seconds.
const REFRESH_SECS: u64 = 10;

/// One client's end of the bus: its loopback socket and its listing in the shared folder.
#[derive(Debug)]
pub struct LoopbackPeers {
    socket: std::net::UdpSocket,
    dir: PathBuf,
    port: u16,
    refreshed: std::time::Instant,
}

impl LoopbackPeers {
    /// Bind and list this client in `dir`.
    ///
    /// # Errors
    /// The socket or the listing could not be made.
    pub fn open(dir: &Path) -> std::io::Result<Self> {
        let socket = std::net::UdpSocket::bind((std::net::Ipv4Addr::LOCALHOST, 0))?;
        socket.set_nonblocking(true)?;
        let port = socket.local_addr()?.port();
        let peers = Self {
            socket,
            dir: dir.to_owned(),
            port,
            refreshed: std::time::Instant::now(),
        };
        peers.list()?;
        Ok(peers)
    }

    /// The address this client hears on.
    ///
    /// # Errors
    /// The socket's address could not be read.
    pub fn address(&self) -> std::io::Result<std::net::SocketAddr> {
        self.socket.local_addr()
    }

    /// The folder the clients list themselves in.
    #[must_use]
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Write this client's listing, making it again if another client removed it. The listing
    /// holds the time it was written and its modified time is set to now: rewriting a file with
    /// the bytes it already holds leaves its modified time where it was on some file systems, and
    /// a listing whose time stops moving looks like a client that has gone.
    fn list(&self) -> std::io::Result<()> {
        use std::io::Write as _;
        let now = SystemTime::now();
        let stamp = now
            .duration_since(SystemTime::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        std::fs::create_dir_all(&self.dir)?;
        let mut f = std::fs::File::create(self.listing())?;
        f.write_all(stamp.to_string().as_bytes())?;
        f.set_modified(now)
    }

    /// This client's listing.
    fn listing(&self) -> PathBuf {
        self.dir.join(format!("{}.peer", self.port))
    }

    /// The other clients' ports, dropping listings nobody has refreshed for a minute. A listing
    /// whose name is not a plain port number (an address, a name, port 0) is no client's.
    #[must_use]
    pub fn others(&self) -> Vec<u16> {
        let Ok(entries) = std::fs::read_dir(&self.dir) else {
            return Vec::new();
        };
        let now = SystemTime::now();
        let mut out = Vec::new();
        for e in entries.filter_map(Result::ok) {
            let name = e.file_name().to_string_lossy().into_owned();
            let Some(port) = name.strip_suffix(".peer").and_then(port_of) else {
                continue;
            };
            if port == self.port {
                continue;
            }
            let fresh = e
                .metadata()
                .and_then(|m| m.modified())
                .is_ok_and(|t| listed_recently(t, now));
            if fresh {
                out.push(port);
            } else {
                let _ = std::fs::remove_file(e.path());
            }
        }
        out.sort_unstable();
        out
    }
}

/// A listing's port: its name is the port's digits alone, and the port is not 0.
fn port_of(name: &str) -> Option<u16> {
    if name.is_empty() || !name.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    name.parse::<u16>().ok().filter(|&p| p != 0)
}

/// Whether a listing last written at `modified` is still a live client's at `now`. A time ahead
/// of now, as after the clock was set back, counts as fresh.
fn listed_recently(modified: SystemTime, now: SystemTime) -> bool {
    now.duration_since(modified)
        .map_or(true, |age| age.as_secs() <= PEER_STALE_SECS)
}

impl Drop for LoopbackPeers {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(self.listing());
    }
}

impl PluginPeers for LoopbackPeers {
    fn send(&mut self, m: &PeerMessage) {
        let text = dereth_plugin_api::Value::map()
            .with("from", m.from.as_str())
            .with("plugin", m.plugin.as_str())
            .with("channel", m.channel.as_str())
            .with("data", m.data.as_str())
            .to_json();
        for port in self.others() {
            let _ = self
                .socket
                .send_to(text.as_bytes(), (std::net::Ipv4Addr::LOCALHOST, port));
        }
    }

    fn receive(&mut self) -> Vec<PeerMessage> {
        if self.refreshed.elapsed().as_secs() >= REFRESH_SECS {
            self.refreshed = std::time::Instant::now();
            let _ = self.list();
        }
        let mut out = Vec::new();
        let mut buf = vec![0_u8; 65_536];
        for _ in 0..256 {
            match self.socket.recv_from(&mut buf) {
                Ok((n, from)) if from.ip().is_loopback() => {
                    let Ok(v) = std::str::from_utf8(&buf[..n])
                        .map_err(|_| ())
                        .and_then(|t| dereth_plugin_api::Value::from_json(t).map_err(|_| ()))
                    else {
                        continue;
                    };
                    let s = |k: &str| v.get(k).as_str().unwrap_or_default().to_owned();
                    out.push(PeerMessage {
                        from: s("from"),
                        plugin: s("plugin"),
                        channel: s("channel"),
                        data: s("data"),
                    });
                }
                Ok(_) => {}
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                // A datagram to a client that has gone comes back as a reset on some systems.
                Err(_) => {}
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (the transport between a player's clients on one machine; the bus's
    //! behavior is pinned by the plugin host's `peers` cases).
    use super::LoopbackPeers;
    use dereth_plugin_host::{PeerMessage, PluginPeers};

    /// A folder of its own for one test.
    fn scratch(tag: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!(
            "dereth-plugin-net-peers-{tag}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    fn message() -> PeerMessage {
        PeerMessage {
            from: "Leader".into(),
            plugin: "network.dereth.tank".into(),
            channel: "fellow".into(),
            data: "{\"n\":1}".into(),
        }
    }

    /// Polled until something arrives; the bound only ends a hang.
    fn heard(p: &mut LoopbackPeers) -> Vec<PeerMessage> {
        let give_up = std::time::Instant::now() + std::time::Duration::from_secs(30);
        let mut out = Vec::new();
        while out.is_empty() && std::time::Instant::now() < give_up {
            out.extend(p.receive());
            if out.is_empty() {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
        }
        out
    }

    #[test]
    fn two_clients_naming_one_folder_hear_each_other_and_not_themselves() {
        let dir = scratch("two");
        let mut a = LoopbackPeers::open(&dir).expect("a");
        let mut b = LoopbackPeers::open(&dir).expect("b");
        a.send(&message());
        assert_eq!(heard(&mut b), vec![message()]);
        assert!(a.receive().is_empty(), "the sender does not hear itself");
        drop((a, b));
        let left = std::fs::read_dir(&dir).map(Iterator::count).unwrap_or(0);
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(left, 0, "each client's listing goes with it");
    }

    #[test]
    fn a_client_on_another_folder_hears_nothing() {
        let (one, other) = (scratch("one"), scratch("other"));
        let mut a = LoopbackPeers::open(&one).expect("a");
        let mut b = LoopbackPeers::open(&one).expect("b");
        let mut c = LoopbackPeers::open(&other).expect("c");
        a.send(&message());
        // Once b has heard it, c would have too had it been sent there.
        assert_eq!(heard(&mut b), vec![message()]);
        assert!(c.receive().is_empty());
        drop((a, b, c));
        let _ = std::fs::remove_dir_all(&one);
        let _ = std::fs::remove_dir_all(&other);
    }

    #[test]
    fn the_bus_hears_on_the_loopback_address_and_takes_only_plain_port_listings() {
        let dir = scratch("loopback");
        let a = LoopbackPeers::open(&dir).expect("a");
        let b = LoopbackPeers::open(&dir).expect("b");
        assert!(a.address().expect("bound").ip().is_loopback());
        for name in [
            "10.0.0.7:4000.peer",
            "192.168.1.2_4000.peer",
            "example.com.peer",
            "+4000.peer",
            "0.peer",
            "99999.peer",
            ".peer",
        ] {
            std::fs::write(dir.join(name), b"0").expect("a listing");
        }
        let b_port = b.address().expect("bound").port();
        assert_eq!(a.others(), vec![b_port]);
        drop((a, b));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Set a listing's modified time, as the clock would have left it.
    fn date_listing(path: &std::path::Path, at: std::time::SystemTime) {
        std::fs::File::options()
            .write(true)
            .open(path)
            .and_then(|f| f.set_modified(at))
            .expect("dated");
    }

    /// Let the next poll refresh the listing, as if its interval had passed.
    fn refresh_due(p: &mut LoopbackPeers) {
        p.refreshed = std::time::Instant::now()
            .checked_sub(std::time::Duration::from_secs(super::REFRESH_SECS + 1))
            .expect("the clock has run");
    }

    #[test]
    fn a_refresh_moves_a_listing_back_past_the_stale_limit_and_makes_a_removed_one_again() {
        let dir = scratch("refresh");
        let mut a = LoopbackPeers::open(&dir).expect("a");
        let b = LoopbackPeers::open(&dir).expect("b");
        let limit = std::time::Duration::from_secs(super::PEER_STALE_SECS);
        let long_ago = std::time::SystemTime::now() - 2 * limit;
        date_listing(&a.listing(), long_ago);
        refresh_due(&mut a);
        let _ = a.receive();
        let refreshed = std::fs::metadata(a.listing())
            .and_then(|m| m.modified())
            .expect("listed");
        assert!(refreshed > long_ago + limit);
        assert_eq!(b.others(), vec![a.port], "the other client still finds it");
        std::fs::remove_file(a.listing()).expect("removed");
        refresh_due(&mut a);
        let _ = a.receive();
        assert_eq!(b.others(), vec![a.port], "a removed listing is made again");
        drop((a, b));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_listing_not_refreshed_for_a_minute_is_a_gone_client_and_is_removed() {
        let dir = scratch("stale");
        let a = LoopbackPeers::open(&dir).expect("a");
        let b = LoopbackPeers::open(&dir).expect("b");
        let limit = std::time::Duration::from_secs(super::PEER_STALE_SECS);
        date_listing(&b.listing(), std::time::SystemTime::now() - 2 * limit);
        assert!(a.others().is_empty());
        assert!(!b.listing().exists(), "the gone client's listing removed");
        drop((a, b));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
