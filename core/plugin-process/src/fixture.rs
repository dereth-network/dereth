//! The fixture mode over a connection ([`dereth_plugin_remote::fixture`]): the conformance
//! runner's side, which attaches to a host started for conformance as a plugin that connects of
//! its own accord does ([`Runner`]), and the host's, which answers each of its requests
//! ([`serve`]).

use std::path::Path;
use std::time::Duration;

use dereth_plugin_api::Value;
use dereth_plugin_remote::fixture;
/// The runner's request and a host's answer, as the fixture's frames carry them.
pub use dereth_plugin_remote::fixture::{Answer, Ask};
use dereth_plugin_remote::{Frame, Hello, Mode, Pace, PROTOCOL};

use super::transport::{Connection, RecvError};

/// How long a host's welcome is waited for: a guard against a host that never says it, far past
/// what a loaded machine takes.
pub const WELCOME_WAIT: Duration = Duration::from_secs(120);

/// The conformance runner's connection to a host's fixture.
#[derive(Debug)]
pub struct Runner {
    link: Connection,
    /// How long an answer is waited for: a guard against a host that hangs, never what decides a
    /// case. Forever with `None`.
    hang: Option<Duration>,
}

impl Runner {
    /// Attach to the host whose endpoint file is `endpoint_file`, as a plugin that connects of its
    /// own accord does, saying `hello` with the mode `fixture`.
    ///
    /// # Errors
    /// The file does not read, names no loopback endpoint or token, nothing answers there, or the
    /// host refuses the runner (one not started for conformance).
    pub fn attach(endpoint_file: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(endpoint_file)
            .map_err(|e| format!("{}: {e}", endpoint_file.display()))?;
        let file =
            Value::from_json(&text).map_err(|e| format!("{}: {e:?}", endpoint_file.display()))?;
        let endpoint = file
            .get("endpoint")
            .as_str()
            .ok_or("the endpoint file names no endpoint")?;
        let token = file
            .get("token")
            .as_str()
            .ok_or("the endpoint file holds no token")?;
        Self::connect(endpoint, token)
    }

    /// Connect to `endpoint`, proving `token`, as the runner.
    ///
    /// # Errors
    /// As [`Self::attach`].
    pub fn connect(endpoint: &str, token: &str) -> Result<Self, String> {
        let mut link = Connection::connect(endpoint).map_err(|e| format!("{endpoint}: {e}"))?;
        link.send(&Frame::Hello(Hello {
            protocol: vec![PROTOCOL],
            token: Some(token.to_owned()),
            mode: Mode::Fixture,
            plugin: None,
            feeds: Vec::new(),
            pace: Pace::Free,
            sdk: Some(
                Value::map()
                    .with("name", "plugin-conformance")
                    .with("version", "1"),
            ),
        }))
        .map_err(|e| e.to_string())?;
        let answer = link
            .recv_raw(Some(WELCOME_WAIT))
            .map_err(|e| format!("the host's welcome: {e}"))?;
        if fixture::is_welcome(&answer) {
            return Ok(Self { link, hang: None });
        }
        match answer.json.get("t").as_str() {
            Some("refused") => Err(format!(
                "the host refused the runner: {}",
                answer.json.get("reason").as_str().unwrap_or_default()
            )),
            other => Err(format!("the host answered the hello with {other:?}")),
        }
    }

    /// Wait at most `hang` for each answer (forever with `None`).
    pub fn set_hang_limit(&mut self, hang: Option<Duration>) {
        self.hang = hang;
    }

    /// Ask the host's fixture, and read its answer.
    ///
    /// # Errors
    /// The connection failed, the host hung past the hang limit, or its answer is no answer.
    pub fn ask(&mut self, ask: &Ask) -> Result<Answer, String> {
        self.link
            .send_raw(&ask.to_raw())
            .map_err(|e| format!("the connection: {e}"))?;
        let raw = self.link.recv_raw(self.hang).map_err(|e| match e {
            RecvError::Timeout => format!("no answer to {} in time", ask.op),
            e => format!("the connection: {e}"),
        })?;
        Answer::from_raw(&raw).map_err(|e| e.0)
    }

    /// Say goodbye: the host serves no more, and the connection closes.
    pub fn bye(&mut self) {
        let _ = self.link.send_raw(&fixture::bye());
        self.link.close();
    }
}

/// Serve a runner on `link`, answering each request with `each` until the runner says goodbye or
/// the connection closes. A request `each` panics on is answered `failed`, with the panic's text.
///
/// # Errors
/// The connection broke, or a frame is no request.
pub fn serve(link: &mut Connection, mut each: impl FnMut(Ask) -> Answer) -> Result<(), String> {
    loop {
        let raw = match link.recv_raw(None) {
            Ok(r) => r,
            Err(RecvError::Closed) => return Ok(()),
            Err(e) => return Err(e.to_string()),
        };
        let ask = Ask::from_raw(&raw).map_err(|e| e.0)?;
        if ask.is_bye() {
            link.close();
            return Ok(());
        }
        let answer = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| each(ask)))
            .unwrap_or_else(|panic| {
                Answer::Failed(
                    panic
                        .downcast_ref::<String>()
                        .cloned()
                        .or_else(|| panic.downcast_ref::<&str>().map(|s| (*s).to_owned()))
                        .unwrap_or_else(|| "the fixture panicked".to_owned()),
                )
            });
        link.send_raw(&answer.to_raw())
            .map_err(|e| format!("the connection: {e}"))?;
    }
}
