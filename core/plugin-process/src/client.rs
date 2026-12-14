//! A plugin's side of the socket binding, for a plugin written in Rust: connect, say hello, and
//! answer each entry with a handler that may call the host; or, in mirror mode, read each frame
//! the host sends.

use dereth_plugin_api::Value;
use dereth_plugin_remote::{Failure, Frame, Hello, MirrorFrame, Mode, Pace, Welcome, PROTOCOL};

use super::transport::{Connection, RecvError};

/// The host, lent to a handler for one entry.
#[derive(Debug)]
pub struct Host<'a> {
    link: &'a mut Connection,
    entry: u64,
    next: &'a mut u64,
}

impl Host<'_> {
    /// Call a host operation with its arguments by name, and wait for its answer.
    ///
    /// # Errors
    /// The host's failure, or a `failed` one when the connection broke.
    pub fn call(&mut self, op: &str, args: Value) -> Result<Value, Failure> {
        *self.next += 1;
        let id = *self.next;
        let broken = |why: String| Failure {
            kind: dereth_plugin_remote::FailKind::Failed,
            text: why,
        };
        self.link
            .send(&Frame::Call {
                id,
                entry: Some(self.entry),
                op: op.to_owned(),
                args,
            })
            .map_err(|e| broken(e.to_string()))?;
        loop {
            match self.link.recv(None) {
                Ok(Frame::Result { id: got, answer }) if got == id => return answer,
                Ok(Frame::Over { .. }) => return Err(broken("the entry is over".into())),
                Ok(_) => {}
                Err(e) => return Err(broken(e.to_string())),
            }
        }
    }

    /// Print a line in the plugin's console.
    pub fn print(&mut self, line: &str) {
        let _ = self.call("console.print", Value::map().with("text", line));
    }
}

/// What a plugin does with each entry: `None` is `init`, else the event's name and data. It
/// answers the entry's value or its error.
pub trait Handler {
    /// # Errors
    /// The entry failed; the text is the plugin's error.
    fn entry(
        &mut self,
        host: &mut Host<'_>,
        event: Option<(&str, &Value)>,
    ) -> Result<Value, String>;
}

/// Connect to `endpoint` with `token`, in-frame, and serve `handler` until the host says goodbye
/// or the connection ends. Answers the welcome the host gave, once it ends.
///
/// # Errors
/// The connection failed, or the host refused the hello.
pub fn serve(
    endpoint: &str,
    token: &str,
    handler: impl FnMut(&Welcome) -> Box<dyn Handler>,
) -> Result<Welcome, String> {
    serve_as(endpoint, token, None, handler)
}

/// [`serve`], naming the plugin's manifest (as JSON) in the hello, as a plugin that connects of
/// its own accord does.
///
/// # Errors
/// As [`serve`].
pub fn serve_as(
    endpoint: &str,
    token: &str,
    manifest: Option<Value>,
    mut handler: impl FnMut(&Welcome) -> Box<dyn Handler>,
) -> Result<Welcome, String> {
    let mut link = Connection::connect(endpoint).map_err(|e| e.to_string())?;
    link.send(&Frame::Hello(Hello {
        protocol: vec![PROTOCOL],
        token: Some(token.to_owned()),
        mode: Mode::InFrame,
        plugin: manifest,
        feeds: Vec::new(),
        pace: Pace::Free,
        sdk: Some(
            Value::map()
                .with("name", "dereth-headless")
                .with("version", "1"),
        ),
    }))
    .map_err(|e| e.to_string())?;
    let welcome = match link.recv(None) {
        Ok(Frame::Welcome(w)) => *w,
        Ok(Frame::Refused { reason }) => return Err(reason),
        Ok(other) => return Err(format!("a `{}` before the welcome", other.kind())),
        Err(e) => return Err(e.to_string()),
    };
    let mut h = handler(&welcome);
    let mut next = 0;
    loop {
        let (entry, event) = match link.recv(None) {
            Ok(Frame::Init { entry }) => (entry, None),
            Ok(Frame::Deliver { entry, event, data }) => (entry, Some((event, data))),
            Ok(Frame::Bye { .. }) | Err(RecvError::Closed) => return Ok(welcome),
            Ok(_) => continue,
            Err(e) => return Err(e.to_string()),
        };
        let answer = {
            let mut host = Host {
                link: &mut link,
                entry,
                next: &mut next,
            };
            h.entry(&mut host, event.as_ref().map(|(e, d)| (e.as_str(), d)))
        };
        link.send(&Frame::Done { entry, answer })
            .map_err(|e| e.to_string())?;
    }
}

/// Connect to `endpoint` with `token` as the plugin `manifest` names, in mirror mode at its own
/// pace, asking for `feeds`, and hand each host frame to `each` until it answers `false` or the
/// connection ends: a host frame the host sent as several `frame`s (each but the last marked
/// `more`) is handed over as one. Answers the welcome the host gave.
///
/// # Errors
/// No connection, a refusal, or a broken one.
pub fn mirror(
    endpoint: &str,
    token: &str,
    manifest: Value,
    feeds: &[&str],
    mut each: impl FnMut(&MirrorFrame) -> bool,
) -> Result<Welcome, String> {
    let mut link = Connection::connect(endpoint).map_err(|e| e.to_string())?;
    link.send(&Frame::Hello(Hello {
        protocol: vec![PROTOCOL],
        token: Some(token.to_owned()),
        mode: Mode::Mirror,
        plugin: Some(manifest),
        feeds: feeds.iter().map(|f| (*f).to_owned()).collect(),
        pace: Pace::Free,
        sdk: None,
    }))
    .map_err(|e| e.to_string())?;
    let welcome = match link.recv(None) {
        Ok(Frame::Welcome(w)) => *w,
        Ok(Frame::Refused { reason }) => return Err(reason),
        Ok(other) => return Err(format!("a `{}` before the welcome", other.kind())),
        Err(e) => return Err(e.to_string()),
    };
    let mut pieces: Option<MirrorFrame> = None;
    loop {
        match link.recv(None) {
            Ok(Frame::Frame(f)) => {
                let f = match pieces.take() {
                    Some(mut whole) => {
                        whole.messages.extend(f.messages);
                        whole.events.extend(f.events);
                        whole.n = f.n;
                        whole.facts = f.facts;
                        whole.more = f.more;
                        whole
                    }
                    None => f,
                };
                if f.more {
                    pieces = Some(f);
                    continue;
                }
                if !each(&f) {
                    link.close();
                    return Ok(welcome);
                }
            }
            Ok(Frame::Bye { .. }) | Err(RecvError::Closed) => return Ok(welcome),
            Ok(_) => {}
            Err(e) => return Err(e.to_string()),
        }
    }
}
