//! A plugin in a process of its own, in mirror mode, on a thread of the test: it connects to the
//! headless client's `--plugin-listen` endpoint as a sidecar would, keeps every frame it is sent,
//! and asks for what a test hands it at each frame.
//! Behaviour: none (the test's own stand-in for a sidecar).

use std::path::{Path, PathBuf};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use dereth_client_sdk::plugin_api::Value;
use dereth_client_sdk::plugin_remote::{Frame, Hello, MirrorFrame, Mode, Pace, PROTOCOL};
use dereth_headless::remote::{Connection, RecvError};

/// What a sidecar asks for at one frame: each `(op, args)` sent as a call before its
/// `frame-done`.
pub type Asks = Vec<(String, Value)>;

/// What the sidecar was sent: every frame, and the answer to each call by its number (from 1, in
/// the order asked).
#[derive(Debug, Default)]
pub struct Heard {
    pub frames: Vec<MirrorFrame>,
    pub answers: Vec<(u64, Result<Value, String>)>,
}

/// A scratch folder of its own for a test, and the endpoint file in it.
pub fn endpoint_file(test: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("dereth-headless-{test}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch folder");
    dir.join("endpoint.json")
}

/// Start a sidecar with the manifest `manifest` (JSON) that connects once `file` names the
/// endpoint, in lockstep, hearing the raw messages, the frame facts and the chat lines. `ask` is
/// handed each frame and answers what to ask for in it, or `None` to go at once, the connection
/// closed. It runs until the host says goodbye, or it goes.
pub fn start(
    file: &Path,
    manifest: Value,
    mut ask: impl FnMut(&MirrorFrame) -> Option<Asks> + Send + 'static,
) -> JoinHandle<Result<Heard, String>> {
    let file = file.to_path_buf();
    std::thread::spawn(move || {
        // Only a guard against a host that never listens.
        let until = Instant::now() + Duration::from_secs(60);
        let text = loop {
            if let Ok(t) = std::fs::read_to_string(&file) {
                if Value::from_json(&t).is_ok() {
                    break t;
                }
            }
            if Instant::now() > until {
                return Err("the host never wrote its endpoint file".to_owned());
            }
            std::thread::sleep(Duration::from_millis(5));
        };
        let at = Value::from_json(&text).map_err(|e| e.to_string())?;
        let endpoint = at.get("endpoint").as_str().unwrap_or_default().to_owned();
        let token = at.get("token").as_str().unwrap_or_default().to_owned();
        let mut link = Connection::connect(&endpoint).map_err(|e| e.to_string())?;
        link.send(&Frame::Hello(Hello {
            protocol: vec![PROTOCOL],
            token: Some(token),
            mode: Mode::Mirror,
            plugin: Some(manifest),
            feeds: vec![
                "messages.raw".into(),
                "frame.facts".into(),
                "chat.lines".into(),
            ],
            pace: Pace::Lockstep,
            sdk: None,
        }))
        .map_err(|e| e.to_string())?;
        let mut heard = Heard::default();
        let mut next = 0;
        loop {
            match link.recv(None) {
                Ok(Frame::Welcome(_)) | Ok(Frame::Extension { .. }) => {}
                Ok(Frame::Refused { reason }) => return Err(reason),
                Ok(Frame::Frame(f)) => {
                    let Some(asks) = ask(&f) else {
                        link.close();
                        return Ok(heard);
                    };
                    for (op, args) in asks {
                        next += 1;
                        link.send(&Frame::Call {
                            id: next,
                            entry: None,
                            op,
                            args,
                        })
                        .map_err(|e| e.to_string())?;
                    }
                    let n = f.n;
                    heard.frames.push(f);
                    link.send(&Frame::FrameDone { n })
                        .map_err(|e| e.to_string())?;
                }
                Ok(Frame::Result { id, answer }) => {
                    heard.answers.push((id, answer.map_err(|f| f.text)));
                }
                Ok(Frame::Bye { .. }) | Err(RecvError::Closed) => return Ok(heard),
                Ok(other) => return Err(format!("a `{}` out of turn", other.kind())),
                Err(e) => return Err(e.to_string()),
            }
        }
    })
}

/// A sidecar's manifest: `id`, for the pre-game and the world.
pub fn manifest(id: &str) -> Value {
    Value::map()
        .with("id", id)
        .with("name", "Sidecar")
        .with("version", "1.0.0")
        .with("api", "0.8")
        .with(
            "contexts",
            Value::List(vec![Value::from("pregame"), Value::from("world")]),
        )
}
