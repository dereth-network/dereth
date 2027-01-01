//! A server running: its console is its standard input, and what it says is its output.

use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use crate::tidy::CHANNEL;

/// The account a world being made is played with, which is its password too.
pub const ACCOUNT: &str = "builder";

/// How long a server is waited for to say a thing before it is given up on (a hang guard: the
/// waits end on the server's own words).
pub const PATIENCE: Duration = Duration::from_secs(120);

/// How long a server has to save its world, and to end once it was told to, before it is ended
/// for it.
const LEAVE: Duration = Duration::from_secs(30);

/// What it says once all that a clean end would keep is on the disk.
const SAVED: &str = "Saved.";

/// A server that was started here. It ends with this.
#[derive(Debug)]
pub struct Console {
    child: Child,
    stdin: ChildStdin,
    said: Arc<Mutex<Vec<String>>>,
    /// Where it says how it is talked with while it runs.
    channel: PathBuf,
}

impl Console {
    /// Starts the program `server` on the configuration `config`, in the folder `dir`, where what
    /// it says is kept too (`server.log`). No window is opened for it. It ends by itself when this
    /// program is gone, however that came about.
    ///
    /// # Errors
    /// A program that doesn't start.
    pub fn start(server: &Path, config: &Path, dir: &Path) -> Result<Self, String> {
        let mut child = hidden(server)
            .arg("--config")
            .arg(config)
            .arg("--until-input-ends")
            .current_dir(dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("{}: {e}", server.display()))?;
        let stdin = child
            .stdin
            .take()
            .ok_or("couldn't reach the server's console")?;
        let said = Arc::new(Mutex::new(Vec::new()));
        let file = std::fs::File::create(dir.join("server.log")).ok();
        let file = Arc::new(Mutex::new(file));
        let out = child.stdout.take().map(|o| Box::new(o) as Said);
        let err = child.stderr.take().map(|o| Box::new(o) as Said);
        for from in [out, err].into_iter().flatten() {
            let (said, file) = (Arc::clone(&said), Arc::clone(&file));
            std::thread::spawn(move || {
                for line in std::io::BufReader::new(from).lines().map_while(Result::ok) {
                    if let Some(f) = &mut *file.lock().unwrap_or_else(PoisonError::into_inner) {
                        let _ = writeln!(f, "{line}");
                    }
                    let mut said = said.lock().unwrap_or_else(PoisonError::into_inner);
                    said.push(line);
                }
            });
        }
        let channel = dir.join(CHANNEL);
        Ok(Self {
            child,
            stdin,
            said,
            channel,
        })
    }

    /// How many lines the server has said.
    #[must_use]
    pub fn len(&self) -> usize {
        self.said
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .len()
    }

    /// Whether the server hasn't said a thing.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The server's lines from line `from` on.
    #[must_use]
    pub fn from(&self, from: usize) -> Vec<String> {
        let said = self.said.lock().unwrap_or_else(PoisonError::into_inner);
        said.get(from..).map(<[String]>::to_vec).unwrap_or_default()
    }

    /// Whether the server is still running.
    pub fn running(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

    /// Says `line` at the server's console.
    ///
    /// # Errors
    /// The server's input is closed.
    pub fn command(&mut self, line: &str) -> Result<(), String> {
        writeln!(self.stdin, "{line}")
            .and_then(|()| self.stdin.flush())
            .map_err(|e| format!("couldn't reach the server's console: {e}"))
    }

    /// The first line from line `from` on that holds any of `needles`, waited for; `None` when the
    /// server ends or never says it.
    #[must_use]
    pub fn wait_for_any(&mut self, needles: &[&str], from: usize) -> Option<String> {
        let start = Instant::now();
        loop {
            // Asked first: what it said last is read once it has ended.
            let running = self.running();
            let said = self.from(from);
            let found = said.into_iter().find(|l| any(l, needles));
            if found.is_some() || !running || start.elapsed() > PATIENCE {
                return found;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// Ends the server at once, its characters kept as they are: it is told to save its world, and
    /// ended right after. One that couldn't save is told to [`leave`](Self::leave) after all.
    pub fn stop(&mut self) {
        if self.saves() {
            self.end();
        } else {
            self.leave();
        }
    }

    /// Tells the server to end, waits for it, and ends it when it won't. It tells the games that
    /// are in its world, and waits until each character has made its farewells, which takes it
    /// some seconds.
    pub fn leave(&mut self) {
        let _ = self.command("exit");
        self.until(|c| !c.running());
        self.end();
    }

    fn end(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        // One that was ended couldn't take it away, and nobody answers there any more.
        let _ = std::fs::remove_file(&self.channel);
    }

    /// Has it save its world: whether it did.
    fn saves(&mut self) -> bool {
        let from = self.len();
        let is_saved = |c: &Self| c.from(from).iter().any(|l| l.trim_end().ends_with(SAVED));
        let is_not = |c: &Self| c.from(from).iter().any(|l| l.contains("The save failed"));
        if self.command("save-world").is_err() {
            return false;
        }
        self.until(|c| is_saved(c) || is_not(c) || !c.running());
        is_saved(self)
    }

    /// Waits until `is` so, but no longer than a server is waited for that has to leave.
    fn until(&mut self, mut is: impl FnMut(&mut Self) -> bool) {
        let start = Instant::now();
        while !is(self) && start.elapsed() < LEAVE {
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

impl Drop for Console {
    fn drop(&mut self) {
        if self.running() {
            self.stop();
        }
    }
}

type Said = Box<dyn std::io::Read + Send>;

fn any(line: &str, needles: &[&str]) -> bool {
    needles.iter().any(|n| line.contains(n))
}

/// The program `at`, started without a console window of its own.
#[must_use]
pub fn hidden(at: &Path) -> Command {
    #[cfg_attr(not(windows), allow(unused_mut))]
    let mut program = Command::new(at);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        program.creation_flags(0x0800_0000);
    }
    program
}

/// A path as the server's console takes it: forward slashes, in quotes when it has a space.
#[must_use]
pub fn console_path(p: &Path) -> String {
    let s = p.display().to_string().replace('\\', "/");
    if s.contains(' ') {
        format!("\"{s}\"")
    } else {
        s
    }
}

/// The console lines that give the account an administrator's access level (`admin`) or a player's,
/// made first if it is new. A character takes its account's level each time it logs in: an
/// administrator's body, which monsters leave alone, or a player's.
#[must_use]
pub fn account_commands(admin: bool) -> [String; 2] {
    let level = if admin { "Admin" } else { "Player" };
    [
        format!("accountcreate {ACCOUNT} {ACCOUNT} {level}"),
        format!("set-accountaccess {ACCOUNT} {level}"),
    ]
}

/// What the server answers once the account has the access level it was given.
pub const ACCESS_GIVEN: &str = "updated with access rights";

/// The console line that puts the character `name`, once it is in the world, at `at`, meters
/// within the cell `cell`. With no heading said, it faces what stands there.
#[must_use]
pub fn put(name: &str, cell: u32, at: [f32; 3]) -> String {
    let [x, y, z] = at;
    format!("playtest-character teleloc \"+{name}\" 0x{cell:08X} {x:.3} {y:.3} {z:.3}")
}

/// The line the server says, as it starts, when it serves its world from a folder of its own: the
/// world's own layer (its creation table, the AC1 dungeons its land took off) laid over the overlay
/// it was given.
const SERVED_FROM: &str = "The world's own layer over its data overlay is served from ";

/// The folder the server's log `lines` say it serves its world's data from in place of the overlay
/// it was given: the world's own layer laid over that overlay, at the overlay's next iteration.
/// `None` when it serves the overlay as it is.
#[must_use]
pub fn served_folder(lines: &[String]) -> Option<PathBuf> {
    lines.iter().rev().find_map(|l| {
        let (_, dir) = l.split_once(SERVED_FROM)?;
        let dir = dir.trim();
        (!dir.is_empty()).then(|| PathBuf::from(dir))
    })
}

/// A port on the loopback with the next one free too (the server listens on both), as the
/// system hands one out.
///
/// # Errors
/// None is to be had.
pub fn free_port() -> Result<u16, String> {
    port_pair(
        || {
            Ok(std::net::UdpSocket::bind("127.0.0.1:0")?
                .local_addr()?
                .port())
        },
        |p| std::net::UdpSocket::bind(("127.0.0.1", p)).is_ok(),
    )
}

/// The first port `next` hands out below 65000 whose next one is `free`. A system may hand ports
/// out in turn, so one near the top of the range takes some hundreds more to come round.
fn port_pair(
    mut next: impl FnMut() -> std::io::Result<u16>,
    free: impl Fn(u16) -> bool,
) -> Result<u16, String> {
    for _ in 0..2048 {
        let p = next().map_err(|e| e.to_string())?;
        if p < 65_000 && free(p + 1) {
            return Ok(p);
        }
    }
    Err("no free network port on this computer".into())
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: how a world's server is talked with)
    use super::*;

    #[test]
    fn a_path_with_a_space_reaches_the_servers_console_in_quotes() {
        let said = |p: &str| console_path(Path::new(p));
        assert_eq!(said("C:\\w\\overlay-1"), "C:/w/overlay-1");
        assert_eq!(
            said("C:\\My Worlds\\overlay-1"),
            "\"C:/My Worlds/overlay-1\""
        );
    }

    #[test]
    fn the_account_is_a_players_unless_the_character_is_an_administrator() {
        assert_eq!(
            account_commands(false),
            [
                "accountcreate builder builder Player",
                "set-accountaccess builder Player"
            ]
        );
        assert_eq!(
            account_commands(true),
            [
                "accountcreate builder builder Admin",
                "set-accountaccess builder Admin"
            ]
        );
    }

    #[test]
    fn the_console_puts_a_character_at_a_point_of_a_cell() {
        assert_eq!(
            put("Test Mage", 0xA9B4_0021, [12.5, 3.25, 94.0]),
            "playtest-character teleloc \"+Test Mage\" 0xA9B40021 12.500 3.250 94.000"
        );
    }

    #[test]
    fn a_server_says_which_folder_it_serves_its_land_from() {
        let lines = |said: &str| vec!["INFO ready".to_owned(), said.to_owned(), "INFO on".into()];
        // A folder with a space in its name is said as it is.
        let said = format!("INFO {SERVED_FROM}C:\\My Worlds\\served-overlay ");
        let folder = PathBuf::from("C:\\My Worlds\\served-overlay");
        assert_eq!(served_folder(&lines(&said)), Some(folder));
        assert_eq!(served_folder(&lines("INFO nothing of it")), None);
    }

    #[test]
    fn a_port_is_found_when_the_system_hands_them_out_in_turn_from_near_the_top() {
        let mut at = 65_000_u16;
        let next = || {
            let p = at;
            at = if at == u16::MAX { 49_152 } else { at + 1 };
            Ok(p)
        };
        assert_eq!(port_pair(next, |_| true), Ok(49_152));
        assert_eq!(port_pair(|| Ok(40_000), |p| p != 40_001).ok(), None);
    }
}
