//! A program that connects to a client as a plugin, in mirror mode, through the client's
//! endpoint file: it counts the messages the client receives and sends and the chat lines, keeps
//! the frame's facts, and once the character is in the world prints a line in the chat and
//! selects the character. It learns the character from the message that brings it into the world
//! or, joining later, by asking the host (`player.get`). What it saw goes to a file, a line each,
//! written as it goes.
//!
//! ```text
//! remote-hello --endpoint-file <file> [--out <file>] [--seconds <n>]
//! ```

#[cfg(target_arch = "wasm32")]
fn main() {}

#[cfg(not(target_arch = "wasm32"))]
fn main() {
    if let Err(why) = run() {
        eprintln!("remote-hello: {why}");
        std::process::exit(1);
    }
}

/// The message the client receives once the character is in the world: its id follows the type.
#[cfg(not(target_arch = "wasm32"))]
const CREATE_PLAYER: u32 = 0xF746;

#[cfg(not(target_arch = "wasm32"))]
fn run() -> Result<(), String> {
    use std::io::Write as _;
    use std::time::{Duration, Instant};

    use dereth_plugin_api::Value;
    use dereth_plugin_process::Connection;
    use dereth_plugin_remote::{Dir, Frame, Hello, Mode, Pace, PROTOCOL};

    let args: Vec<String> = std::env::args().skip(1).collect();
    let opt = |name: &str| {
        args.iter()
            .position(|a| a == name)
            .and_then(|i| args.get(i + 1).cloned())
    };
    let file = opt("--endpoint-file")
        .ok_or("usage: remote-hello --endpoint-file <file> [--out <file>] [--seconds <n>]")?;
    let seconds: f64 = opt("--seconds")
        .and_then(|s| s.parse().ok())
        .unwrap_or(60.0);
    let mut out: Box<dyn std::io::Write> = match opt("--out") {
        Some(p) => Box::new(std::fs::File::create(&p).map_err(|e| format!("{p}: {e}"))?),
        None => Box::new(std::io::stdout()),
    };
    let mut say = |line: String| {
        let _ = writeln!(out, "{line}");
        let _ = out.flush();
    };

    let text = std::fs::read_to_string(&file).map_err(|e| format!("{file}: {e}"))?;
    let ep = Value::from_json(&text).map_err(|e| format!("{file}: {e}"))?;
    let endpoint = ep
        .get("endpoint")
        .as_str()
        .ok_or("no endpoint in the file")?;
    let token = ep.get("token").as_str().ok_or("no token in the file")?;
    let mut link = Connection::connect(endpoint).map_err(|e| e.to_string())?;
    link.send(&Frame::Hello(Hello {
        protocol: vec![PROTOCOL],
        token: Some(token.to_owned()),
        mode: Mode::Mirror,
        plugin: Some(
            Value::map()
                .with("id", "example.remote-hello")
                .with("name", "Remote hello")
                .with("version", "0.1.0")
                .with("api", "0.8")
                .with(
                    "contexts",
                    Value::List(vec!["pregame".into(), "world".into()]),
                ),
        ),
        feeds: vec![
            "messages.raw".into(),
            "frame.facts".into(),
            "chat.lines".into(),
        ],
        pace: Pace::Free,
        sdk: None,
    }))
    .map_err(|e| e.to_string())?;
    match link.recv(Some(Duration::from_secs(600))) {
        Ok(Frame::Welcome(w)) => say(format!(
            "welcome: host {} {}, facts {:?}",
            w.host_name, w.host_version, w.facts
        )),
        Ok(Frame::Refused { reason }) => return Err(format!("refused: {reason}")),
        other => return Err(format!("no welcome: {other:?}")),
    }

    let (mut received, mut sent, mut lines, mut frames) = (0_u64, 0_u64, 0_u64, 0_u64);
    let mut player: Option<u32> = None;
    let mut next_call = 0_u64;
    let mut asked_select = None;
    let mut told_selected = false;
    // The character's id, asked of the host where the program joined after the login it comes in:
    // the call's number while the answer is awaited, and the frame it was last asked at.
    let mut asking_id: Option<u64> = None;
    let mut asked_id_at = 0_u64;
    let until = Instant::now() + Duration::from_secs_f64(seconds);
    while Instant::now() < until {
        let frame = match link.recv(Some(Duration::from_secs(5))) {
            Ok(f) => f,
            Err(e) => {
                say(format!("ended: {e}"));
                break;
            }
        };
        match frame {
            Frame::Frame(f) => {
                frames += 1;
                for m in &f.messages {
                    match m.dir {
                        Dir::Received => received += 1,
                        Dir::Sent => sent += 1,
                    }
                    let word = |at: usize| {
                        m.bytes
                            .get(at..at + 4)
                            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
                    };
                    if m.dir == Dir::Received && word(0) == Some(CREATE_PLAYER) {
                        player = word(4);
                    }
                }
                lines += f.events.iter().filter(|(e, _)| e == "chat.line").count() as u64;
                if player.is_none()
                    && asking_id.is_none()
                    && (asked_id_at == 0 || frames > asked_id_at + 30)
                {
                    next_call += 1;
                    link.send(&Frame::Call {
                        id: next_call,
                        entry: None,
                        op: "player.get".to_owned(),
                        args: Value::map().with("field", "id"),
                    })
                    .map_err(|e| e.to_string())?;
                    asking_id = Some(next_call);
                    asked_id_at = frames;
                }
                if let (Some(id), None) = (player, asked_select) {
                    let place = f.facts.get("player_place");
                    let selected_before = f.facts.get("selection");
                    say(format!(
                        "in the world: character 0x{id:08X}, place {}, selection before {}",
                        place.to_json(),
                        selected_before.to_json()
                    ));
                    for (op, args) in [
                        (
                            "chat.print",
                            Value::map().with(
                                "text",
                                format!(
                                    "RemoteHello: in the world at {}, {received} messages so far",
                                    place
                                        .get("cell")
                                        .as_i64()
                                        .map_or("?".into(), |c| format!("{c:08X}"))
                                ),
                            ),
                        ),
                        (
                            "act.request",
                            Value::map()
                                .with("action", "act.select")
                                .with("args", Value::map().with("id", i64::from(id))),
                        ),
                    ] {
                        next_call += 1;
                        link.send(&Frame::Call {
                            id: next_call,
                            entry: None,
                            op: op.to_owned(),
                            args,
                        })
                        .map_err(|e| e.to_string())?;
                    }
                    asked_select = Some(next_call);
                }
                if let (Some(id), Some(_), false) = (player, asked_select, told_selected) {
                    if f.facts.get("selection").as_i64() == Some(i64::from(id)) {
                        say(format!(
                            "selected: the character, after {frames} frames; facts {}",
                            f.facts.to_json()
                        ));
                        told_selected = true;
                    }
                }
            }
            Frame::Result { id, answer } if Some(id) == asking_id => {
                asking_id = None;
                match answer.as_ref().ok().and_then(Value::as_i64) {
                    Some(n) if player.is_none() => {
                        player = u32::try_from(n).ok();
                        say(format!("the host says the character is 0x{n:08X}"));
                    }
                    _ => {}
                }
            }
            Frame::Result { id, answer } => say(format!("call {id}: {answer:?}")),
            Frame::Bye { reason } => {
                say(format!("the host said goodbye: {reason:?}"));
                break;
            }
            _ => {}
        }
    }
    say(format!(
        "counts: {frames} frames, {received} messages received, {sent} sent, {lines} chat lines"
    ));
    Ok(())
}
