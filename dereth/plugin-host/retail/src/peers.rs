//! The plugins' messages between the player's clients on this machine (`peers.local`): the
//! loopback bus the desktop's clients use ([`LoopbackPeers`]), its folder the one the starter
//! names (`--peers`) or the settings folder's own, so the player's retail clients find each other.
//! With a test's depth probe the host's log says what each message was and whom it came from.

use std::sync::{Arc, Mutex};

use dereth_client_sdk::plugins::{PeerMessage, PluginPeers};
use dereth_plugin_net::peers::LoopbackPeers;

/// The folder in the settings folder where the player's clients list themselves, as the
/// desktop's.
pub const PEERS_DIR_NAME: &str = "plugin-peers";

/// The lines a [`Told`] bus has for the host's log.
pub type Telling = Arc<Mutex<Vec<String>>>;

/// A bus that, when telling, says in the host's log each message it sent and heard.
#[derive(Debug)]
pub struct Told<P> {
    inner: P,
    telling: Option<Telling>,
}

impl<P> Told<P> {
    /// `inner`, saying its messages into `telling` where one is given.
    pub fn new(inner: P, telling: Option<Telling>) -> Self {
        Self { inner, telling }
    }

    fn tell(&self, line: String) {
        if let Some(t) = &self.telling {
            t.lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .push(line);
        }
    }
}

impl<P: PluginPeers> PluginPeers for Told<P> {
    fn send(&mut self, m: &PeerMessage) {
        self.inner.send(m);
        self.tell(format!(
            "peers: sent {} from {} (plugin {}), {} bytes",
            m.channel,
            if m.from.is_empty() {
                "no character"
            } else {
                &m.from
            },
            m.plugin,
            m.data.len()
        ));
    }

    fn receive(&mut self) -> Vec<PeerMessage> {
        let heard = self.inner.receive();
        for m in &heard {
            self.tell(format!(
                "peers: heard {} from {} (plugin {}): {}",
                m.channel,
                if m.from.is_empty() {
                    "no character"
                } else {
                    &m.from
                },
                m.plugin,
                m.data
            ));
        }
        heard
    }
}

/// The bus in `dir`, and where it hears; or why there is none.
///
/// # Errors
/// The socket or the listing could not be made.
pub fn open(dir: &std::path::Path) -> std::io::Result<(LoopbackPeers, u16)> {
    let p = LoopbackPeers::open(dir)?;
    let port = p.address()?.port();
    Ok((p, port))
}
