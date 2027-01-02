//! Dumps of an ACE server's databases, made with the dump program that came with its MySQL or
//! MariaDB. The databases are only read.

use std::cmp::Reverse;
use std::fs::File;
use std::io::{ErrorKind, Read, Write};
use std::net::{IpAddr, Ipv4Addr, TcpStream, ToSocketAddrs, UdpSocket};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use super::config::{Database, Databases};
use crate::steps::Steps;
use crate::world::restores::Scratch;

/// The step that is told of while the databases are dumped.
pub(crate) const DUMPING: &str = "dumping";

/// The options file, in a folder of its own that the dump program is run in.
const OPTIONS: &str = "options.cnf";

/// What every whole dump ends with.
const COMPLETED: &[u8] = b"-- Dump completed";

/// How long a database server is waited for. Only an address nothing answers at takes it.
const PATIENCE: Duration = Duration::from_secs(20);

/// What to do where the databases can't be dumped from here.
const BY_HAND: &str = "You can also dump the three databases where they are, with mysqldump \
                       --single-transaction, and name the files with --auth, --shard and --world.";

/// The three dump files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dumps {
    pub auth: PathBuf,
    pub shard: PathBuf,
    pub world: PathBuf,
}

/// Dumps `databases`, those of the ACE in the folder `ace`, into the empty folder `into`.
///
/// # Errors
/// Why it can't, in words for the operator.
pub(crate) fn dump(
    databases: &Databases,
    ace: &Path,
    into: &Path,
    steps: &Steps,
) -> Result<Dumps, String> {
    steps.begin(DUMPING);
    let mut found = None;
    let mut one = |database: &Database, name: &str| {
        let file = into.join(name);
        let make = greeting(database)?;
        let programs = found.get_or_insert_with(|| programs(&places(ace)));
        dump_one(database, make, programs, &file)?;
        Ok::<_, String>(file)
    };
    Ok(Dumps {
        auth: one(&databases.auth, "auth.sql")?,
        shard: one(&databases.shard, "shard.sql")?,
        world: one(&databases.world, "world.sql")?,
    })
}

/// Whether a server has the address ACE's settings give it, on this machine: ACE itself, most
/// likely, still running. Its players' last minutes are then not in its databases yet.
///
/// It is asked with one byte, which no server answers: where nobody listens, the system itself says
/// so at once. Taking the address to see whether it is free would make Windows ask about its firewall.
#[must_use]
pub(crate) fn is_running(host: &str, port: u16) -> bool {
    let host = (host.trim().parse::<IpAddr>().ok())
        .filter(|ip| !ip.is_unspecified())
        .unwrap_or(IpAddr::V4(Ipv4Addr::LOCALHOST));
    // From the same address: one that isn't this machine's can't be taken, and ACE isn't here.
    let heard = UdpSocket::bind((host, 0)).and_then(|asks| {
        asks.connect((host, port))?;
        asks.set_read_timeout(Some(Duration::from_secs(1)))?;
        asks.send(&[0])?;
        asks.recv(&mut [0; 64])
    });
    heard.map_or_else(
        |e| matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut),
        |_| true,
    )
}

/// Whose a database server or a dump program is. Each one's program reads its own server best.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Make {
    MySql,
    MariaDb,
}

impl Make {
    fn of(version: &str) -> Self {
        if version.contains("MariaDB") {
            Self::MariaDb
        } else {
            Self::MySql
        }
    }
}

/// A dump program on this machine.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Program {
    path: PathBuf,
    make: Make,
    version: Vec<u32>,
}

/// Dumps one database with the first of `programs` that can.
fn dump_one(
    database: &Database,
    make: Make,
    programs: &[Program],
    file: &Path,
) -> Result<(), String> {
    let mut order: Vec<&Program> = programs.iter().collect();
    order.sort_by_key(|p| (p.make != make, Reverse(p.version.clone())));
    let mut first = None;
    for program in order {
        match run(Command::new(&program.path), database, file) {
            Ok(()) => return Ok(()),
            // Another program would hear the same.
            Err(Failed::Told(why)) => return Err(why),
            Err(Failed::Program(why)) => {
                let name = program.path.display();
                first.get_or_insert(format!("{name} couldn't dump {}: {why}", database.name));
            }
        }
    }
    Err(first.map_or_else(
        || {
            format!(
                "No mysqldump or mariadb-dump was found on this machine. One comes with MySQL \
                 and with MariaDB. {BY_HAND}"
            )
        },
        |why| format!("{why}\n{BY_HAND}"),
    ))
}

/// Why a dump program made no dump.
#[derive(Debug, PartialEq, Eq)]
enum Failed {
    /// Something any program would meet, in words for the operator.
    Told(String),
    /// What this one said.
    Program(String),
}

/// Runs the dump `program` on `database`, and keeps what it writes in `file`.
///
/// The password is in an options file that only this user can read, in a folder that is removed
/// however this ends, and never among the arguments, which others on the machine can see.
fn run(mut program: Command, database: &Database, file: &Path) -> Result<(), Failed> {
    let told = |what: &Path, e: std::io::Error| Failed::Told(format!("{}: {e}", what.display()));
    let private = Scratch::fresh();
    private_folder(&private.0).map_err(|e| told(&private.0, e))?;
    let options = private.0.join(OPTIONS);
    private_file(&options)
        .and_then(|mut f| f.write_all(options_text(database).as_bytes()))
        .map_err(|e| told(&options, e))?;

    // The program is run in that folder, so that no path reaches it that it might misread.
    program
        .arg(format!("--defaults-file={OPTIONS}"))
        // One moment of the whole database, and no lock that would hold up a server in use.
        .args(["--single-transaction", "--skip-lock-tables", "--quick"])
        // What an ACE database has none of, or what needs more rights than reading does.
        .args(["--skip-triggers", "--no-tablespaces"])
        // Each of these only some of the programs know.
        .arg("--loose-column-statistics=0")
        .arg("--loose-set-gtid-purged=OFF")
        .args(["--", &database.name])
        .current_dir(&private.0)
        // Places MySQL's program would take another password from.
        .env("MYSQL_TEST_LOGIN_FILE", "none")
        .env_remove("MYSQL_PWD")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    quiet(&mut program);
    let mut child = (program.spawn()).map_err(|e| Failed::Program(e.to_string()))?;
    let mut stderr = child.stderr.take().expect("piped above");
    let said = std::thread::spawn(move || {
        let mut said = Vec::new();
        let _ = stderr.read_to_end(&mut said);
        said
    });
    let mut stdout = child.stdout.take().expect("piped above");
    let kept = keep(&mut stdout, file);
    if kept.is_err() {
        let _ = child.kill();
    }
    drop(stdout);
    let status = child.wait();
    let said = said.join().unwrap_or_default();
    let whole = kept.map_err(|e| {
        let _ = std::fs::remove_file(file);
        told(file, e)
    })?;
    if whole && status.as_ref().is_ok_and(std::process::ExitStatus::success) {
        return Ok(());
    }
    let _ = std::fs::remove_file(file);
    Err(why(&String::from_utf8_lossy(&said), database))
}

/// Copies a dump into `file`, which has everyone's passwords as ACE keeps them; whether it is whole.
fn keep(from: &mut impl Read, file: &Path) -> std::io::Result<bool> {
    let mut to = private_file(file)?;
    let (mut piece, mut end) = (vec![0; 1 << 16], Vec::new());
    loop {
        let n = match from.read(&mut piece) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        };
        to.write_all(&piece[..n])?;
        end.extend_from_slice(&piece[..n]);
        end.drain(..end.len().saturating_sub(200));
    }
    to.flush()?;
    Ok(end.windows(COMPLETED.len()).any(|w| w == COMPLETED))
}

/// What a dump program's words mean to the operator.
fn why(said: &str, database: &Database) -> Failed {
    let Database {
        host,
        port,
        user,
        name,
        ..
    } = database;
    let code = |n: u32| said.contains(&format!("error: {n}:")) || said.contains(&format!("({n})"));
    if code(1045) {
        return Failed::Told(format!(
            "{host}:{port} doesn't let {user} in with the password in Config.js."
        ));
    }
    if code(1049) {
        return Failed::Told(format!("There is no database {name} on {host}:{port}."));
    }
    if code(1044) || code(1142) {
        return Failed::Told(format!(
            "{user} may not read the database {name} on {host}:{port}."
        ));
    }
    let mut lines: Vec<String> = (said.lines().map(str::trim))
        .filter(|l| !l.is_empty() && !l.contains("arning"))
        .map(str::to_owned)
        .collect();
    if !database.password.is_empty() {
        for line in &mut lines {
            *line = line.replace(&database.password, "***");
        }
    }
    Failed::Program(if lines.is_empty() {
        "it stopped before the end, and didn't say why".to_owned()
    } else {
        lines.join(" ")
    })
}

/// The options file: where the database server is, and who asks.
fn options_text(d: &Database) -> String {
    let quoted = |text: &str| {
        let mut out = String::from("\"");
        for c in text.chars() {
            match c {
                '\\' => out.push_str("\\\\"),
                '"' => out.push_str("\\\""),
                '\n' => out.push_str("\\n"),
                '\r' => out.push_str("\\r"),
                '\t' => out.push_str("\\t"),
                c => out.push(c),
            }
        }
        out + "\""
    };
    format!(
        "[client]\n\
         # As ACE connects: over the network even to this machine, with no certificate asked for.\n\
         protocol=tcp\n\
         loose-get-server-public-key\n\
         loose-skip-ssl-verify-server-cert\n\
         host={}\nport={}\nuser={}\npassword={}\n",
        quoted(&d.host),
        d.port,
        quoted(&d.user),
        quoted(&d.password)
    )
}

/// Makes a folder only this user can look into. On Windows the user's temporary folder, which it
/// is in, is already such a one.
fn private_folder(path: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    return std::os::unix::fs::DirBuilderExt::mode(&mut std::fs::DirBuilder::new(), 0o700)
        .create(path);
    #[cfg(not(unix))]
    std::fs::create_dir(path)
}

/// Makes a file only this user can read.
fn private_file(path: &Path) -> std::io::Result<File> {
    let mut file = File::options();
    file.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut file, 0o600);
    file.open(path)
}

/// Opens no window for the program on Windows.
fn quiet(program: &mut Command) {
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        std::os::windows::process::CommandExt::creation_flags(program, CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    let _ = program;
}

/// Whose server answers for `database`. It names itself before it asks who is there.
fn greeting(database: &Database) -> Result<Make, String> {
    let at = format!("{}:{}", database.host, database.port);
    let silent = |why: &dyn std::fmt::Display| {
        format!("No MySQL or MariaDB answers at {at}, where Config.js says ACE's is: {why}")
    };
    let addresses = (database.host.as_str(), database.port)
        .to_socket_addrs()
        .map_err(|e| silent(&e))?;
    let mut last = "the name has no address".to_owned();
    for address in addresses {
        let heard = TcpStream::connect_timeout(&address, PATIENCE).and_then(|mut server| {
            server.set_read_timeout(Some(PATIENCE))?;
            packet(&mut server)
        });
        match heard.as_deref() {
            // An error instead of a greeting: its number, then its words.
            Ok([0xFF, _, _, words @ ..]) => {
                return Err(format!("{at}: {}", String::from_utf8_lossy(words)))
            }
            Ok([10, version @ ..]) => {
                let version = version.split(|b| *b == 0).next().unwrap_or_default();
                return Ok(Make::of(&String::from_utf8_lossy(version)));
            }
            Ok(_) => last = "what answers is something else".to_owned(),
            Err(e) => last = e.to_string(),
        }
    }
    Err(silent(&last))
}

/// One packet: three bytes of length, a number, and that many bytes.
fn packet(from: &mut impl Read) -> std::io::Result<Vec<u8>> {
    let mut head = [0; 4];
    from.read_exact(&mut head)?;
    let length = u32::from_le_bytes([head[0], head[1], head[2], 0]);
    let mut body = Vec::new();
    from.take(u64::from(length.min(1 << 12)))
        .read_to_end(&mut body)?;
    Ok(body)
}

/// The folders a dump program may be in: those on the path, beside `ace`, where a MySQL that needs no
/// installer is often put, then where the installers put it.
fn places(ace: &Path) -> Vec<PathBuf> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let mut places: Vec<PathBuf> = std::env::split_paths(&path)
        .filter(|p| p.is_absolute())
        .collect();
    for folder in [Some(ace), ace.parent()].into_iter().flatten() {
        places.extend(within(folder));
    }
    if cfg!(windows) {
        for name in ["ProgramFiles", "ProgramW6432", "ProgramFiles(x86)"] {
            if let Some(folder) = std::env::var_os(name) {
                places.extend(installed(Path::new(&folder)));
            }
        }
        places.push(PathBuf::from(r"C:\xampp\mysql\bin"));
    } else {
        places.extend(
            [
                "/usr/local/mysql/bin",
                "/opt/homebrew/opt/mysql-client/bin",
                "/opt/homebrew/opt/mariadb/bin",
                "/usr/local/opt/mysql-client/bin",
                "/usr/local/opt/mariadb/bin",
            ]
            .map(PathBuf::from),
        );
    }
    places
}

/// Where MySQL's and MariaDB's installers put their programs under `Program Files`:
/// `MySQL\MySQL Server 8.0\bin`, `MySQL\MySQL Workbench 8.0`, `MariaDB 10.11\bin`.
fn installed(program_files: &Path) -> Vec<PathBuf> {
    let mut places = within(&program_files.join("MySQL"));
    places.extend(within(program_files));
    places
}

/// The folders of a MySQL's or a MariaDB's programs in `folder`.
fn within(folder: &Path) -> Vec<PathBuf> {
    let named = |p: &PathBuf| {
        let name = p.file_name().unwrap_or_default().to_string_lossy();
        let name = name.to_ascii_lowercase();
        name.starts_with("mysql") || name.starts_with("mariadb")
    };
    (std::fs::read_dir(folder).into_iter().flatten().flatten())
        .map(|entry| entry.path())
        .filter(|p| p.is_dir() && named(p))
        .flat_map(|root| [root.join("bin"), root])
        .collect()
}

/// The dump programs in `places`, each once.
fn programs(places: &[PathBuf]) -> Vec<Program> {
    let mut seen = Vec::new();
    let mut found = Vec::new();
    for place in places {
        for name in ["mariadb-dump", "mysqldump"] {
            let path = place.join(format!("{name}{}", std::env::consts::EXE_SUFFIX));
            let Ok(real) = path.canonicalize() else {
                continue;
            };
            if seen.contains(&real) {
                continue;
            }
            seen.push(real);
            let mut ask = Command::new(&path);
            quiet(&mut ask);
            let Ok(said) = ask.arg("--version").stdin(Stdio::null()).output() else {
                continue;
            };
            if said.status.success() {
                let said = String::from_utf8_lossy(&said.stdout).into_owned();
                found.push(Program {
                    path,
                    make: Make::of(&said),
                    version: version(&said),
                });
            }
        }
    }
    found
}

/// The version of what a program says with `--version`. Some give the number of the dump program
/// first and then the one that counts, after `Distrib` or `from`.
fn version(said: &str) -> Vec<u32> {
    let after = |word: &str| {
        let mut words = said.split_whitespace().skip_while(|w| *w != word);
        words.nth(1)
    };
    let number = after("Distrib").or_else(|| after("from"));
    (number.or_else(|| after("Ver")).unwrap_or_default())
        .split(|c: char| !c.is_ascii_digit())
        .map_while(|n| n.parse().ok())
        .collect()
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (the operator's import command)

    use std::net::TcpListener;

    use super::*;

    fn database(port: u16) -> Database {
        Database {
            host: "127.0.0.1".to_owned(),
            port,
            user: "ace".to_owned(),
            password: "it's \"#x\\ y;".to_owned(),
            name: "ace_auth".to_owned(),
        }
    }

    /// A server that says `greeting` to whoever connects, and the port it is at.
    fn server(greeting: &'static [u8]) -> (u16, std::thread::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let told = std::thread::spawn(move || {
            let (mut who, _) = listener.accept().unwrap();
            let length = u8::try_from(greeting.len()).unwrap();
            who.write_all(&[length, 0, 0, 0]).unwrap();
            who.write_all(greeting).unwrap();
        });
        (port, told)
    }

    #[test]
    fn a_password_is_written_so_that_the_dump_programs_read_it_back() {
        let text = options_text(&database(3306));
        assert!(text.contains(r##"password="it's \"#x\\ y;""##), "{text}");
        assert!(text.contains("\nhost=\"127.0.0.1\"\nport=3306\nuser=\"ace\"\n"));
    }

    #[test]
    fn a_server_says_whose_it_is() {
        for (greeting_bytes, make) in [
            (b"\x0a8.4.10\0and more".as_slice(), Make::MySql),
            (b"\x0a5.5.5-10.11.14-MariaDB\0and more", Make::MariaDb),
        ] {
            let (port, told) = server(greeting_bytes);
            assert_eq!(greeting(&database(port)), Ok(make));
            told.join().unwrap();
        }
    }

    #[test]
    fn a_server_that_refuses_this_machine_is_quoted() {
        let (port, told) = server(b"\xff\x6a\x04Host 'here' is not allowed to connect");
        let why = greeting(&database(port)).unwrap_err();
        assert!(
            why.ends_with("Host 'here' is not allowed to connect"),
            "{why}"
        );
        told.join().unwrap();
    }

    #[test]
    fn what_hangs_up_without_a_word_is_named_by_its_address() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let told = std::thread::spawn(move || drop(listener.accept()));
        let why = greeting(&database(port)).unwrap_err();
        assert!(
            why.contains(&format!("answers at 127.0.0.1:{port}")),
            "{why}"
        );
        told.join().unwrap();
    }

    #[test]
    fn the_version_that_counts_is_read_from_every_kind_of_program() {
        for (said, make, number) in [
            (
                "mysqldump  Ver 8.4.10 for Win64 on x86_64 (MySQL Community Server - GPL)",
                Make::MySql,
                [8, 4, 10],
            ),
            (
                "mysqldump  Ver 10.13 Distrib 5.7.44, for Win64 (x86_64)",
                Make::MySql,
                [5, 7, 44],
            ),
            (
                "mariadb-dump  Ver 10.19 Distrib 10.11.14-MariaDB, for debian-linux-gnu (x86_64)",
                Make::MariaDb,
                [10, 11, 14],
            ),
            (
                "mariadb-dump.exe from 11.4.2-MariaDB, client 10.19 for Win64 (AMD64)",
                Make::MariaDb,
                [11, 4, 2],
            ),
        ] {
            assert_eq!(
                (Make::of(said), version(said)),
                (make, number.to_vec()),
                "{said}"
            );
        }
    }

    #[test]
    fn what_the_installers_put_under_program_files_is_found() {
        let scratch = Scratch::fresh();
        for folder in [
            "MySQL/MySQL Server 8.0/bin",
            "MySQL/MySQL Workbench 8.0",
            "MariaDB 10.11/bin",
            "Other/bin",
        ] {
            std::fs::create_dir_all(scratch.0.join(folder)).unwrap();
        }
        let found = installed(&scratch.0);
        for folder in [
            "MySQL/MySQL Server 8.0/bin",
            "MySQL/MySQL Workbench 8.0",
            "MariaDB 10.11/bin",
        ] {
            let folder = folder
                .split('/')
                .fold(scratch.0.clone(), |at, part| at.join(part));
            assert!(found.contains(&folder), "{folder:?} in {found:?}");
        }
        assert!(!found.contains(&scratch.0.join("Other").join("bin")));
    }

    #[test]
    fn a_database_server_kept_beside_ace_is_found() {
        let scratch = Scratch::fresh();
        let ace = scratch.0.join("Server");
        for folder in ["Server", "mariadb/bin"] {
            std::fs::create_dir_all(scratch.0.join(folder)).unwrap();
        }
        assert!(places(&ace).contains(&scratch.0.join("mariadb").join("bin")));
    }

    #[test]
    fn a_failure_is_told_in_words_and_never_with_the_password() {
        let d = database(3306);
        let told = |said: &str| match why(said, &d) {
            Failed::Told(why) => why,
            Failed::Program(why) => panic!("{why}"),
        };
        let refused = told("mysqldump: Got error: 1045: Access denied for user 'ace'@'localhost' (using password: YES) when trying to connect");
        assert!(refused.contains("the password in Config.js"), "{refused}");
        let missing = told("mariadb-dump: Got error: 1049: \"Unknown database 'ace_auth'\" when selecting the database");
        assert!(missing.contains("no database ace_auth"), "{missing}");
        let said = format!(
            "Warning: unknown option\nmysqldump: cannot use {}",
            d.password
        );
        assert_eq!(
            why(&said, &d),
            Failed::Program("mysqldump: cannot use ***".to_owned())
        );
    }

    #[test]
    fn a_taken_address_means_a_server_is_running() {
        let taken = UdpSocket::bind("127.0.0.1:0").unwrap();
        let port = taken.local_addr().unwrap().port();
        assert!(is_running("127.0.0.1", port));
        assert!(
            is_running("0.0.0.0", port),
            "whatever address ACE listens at"
        );
        // A port no program listens at.
        assert!(!is_running("0.0.0.0", 1));
    }

    #[test]
    fn with_no_dump_program_the_operator_is_told_how_to_do_it_by_hand() {
        let why = dump_one(&database(3306), Make::MySql, &[], Path::new("auth.sql")).unwrap_err();
        assert!(
            why.contains("mysqldump") && why.contains("--shard"),
            "{why}"
        );
    }

    /// What a shell script in the dump program's place is run with, and what it leaves.
    #[cfg(unix)]
    mod with_a_program {
        use super::*;

        fn run_script(script: &str) -> (Result<(), Failed>, Option<String>) {
            let scratch = Scratch::fresh();
            std::fs::create_dir_all(&scratch.0).unwrap();
            let file = scratch.0.join("auth.sql");
            let mut shell = Command::new("sh");
            shell.args(["-c", script, "dump"]);
            let done = run(shell, &database(3306), &file);
            (done, std::fs::read_to_string(&file).ok())
        }

        #[test]
        fn the_password_is_in_a_file_only_the_user_reads_and_gone_afterwards() {
            let (done, kept) = run_script(
                "echo \"args $*\"; pwd; ls -ld . options.cnf | cut -c1-10; cat options.cnf; echo '-- Dump completed on now'",
            );
            assert_eq!(done, Ok(()));
            let kept = kept.unwrap();
            let mut lines = kept.lines();
            let args = lines.next().unwrap();
            assert!(
                args.ends_with("-- ace_auth") && !args.contains("it's"),
                "{args}"
            );
            let folder = PathBuf::from(lines.next().unwrap());
            assert_eq!(lines.next(), Some("drwx------"));
            assert_eq!(lines.next(), Some("-rw-------"));
            assert!(kept.contains("password=\"it's"));
            assert!(!folder.exists(), "{folder:?} is still there");
        }

        #[test]
        fn a_dump_that_stops_early_is_no_dump() {
            for script in [
                "echo 'INSERT INTO'",
                "echo '-- Dump completed'; echo lost the server >&2; exit 2",
            ] {
                let (done, kept) = run_script(script);
                assert!(matches!(done, Err(Failed::Program(_))), "{done:?}");
                assert_eq!(kept, None, "{script}");
            }
        }
    }
}
