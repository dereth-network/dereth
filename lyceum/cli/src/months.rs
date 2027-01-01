//! `lyceum month` and `lyceum change`: a world repository looked at and asked at any of its months,
//! and a person's change of it written, read, told, put in its files, or made into a file to send.

use std::collections::BTreeSet;
use std::fs::{File, TryLockError};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::mpsc::{channel, RecvTimeoutError};
use std::sync::Arc;
use std::time::Duration;

use lyceum_annals::answer::Sent;
use lyceum_annals::carried::Carried;
use lyceum_annals::change::{About, Change, Otherwise};
use lyceum_annals::own::{MadeFrom, Own};
use lyceum_annals::pieces::{self, Whose};
use lyceum_annals::taken::{self, Becomes};
use lyceum_annals::tell::{and_files, count, number, short, Told};
use lyceum_annals::timeline::Seen;
use lyceum_annals::words::Spot;
use lyceum_annals::writing::{forget, replace, resume, Ended};
use lyceum_annals::{
    parcel, repository, script, whole, Act, Annals, Answer, Ask, Does, Draft, Far, Fields, Moved,
};
use lyceum_annals::{Read, State, Sum, Timeline, Unwritten, Val, View, When, Work};
use lyceum_foundry::export::{cache_folder, ImportProgram};
use lyceum_foundry::months::{self, Getting, Step, Ways};
use lyceum_foundry::shared;

use crate::{import_program, play, usage, Args};

/// The flags every one of these commands takes: the folder of the server's import tool, the folder
/// of world databases, and where what is read once is kept.
const WAYS: [&str; 3] = ["empyrean", "databases", "kept"];

/// How often it is said how far a download is.
const SAYS: Duration = Duration::from_millis(250);

/// What keeps a command from its work.
enum No {
    /// What its line says.
    Line(String),
    /// The world, or a file of it.
    World(String),
}

impl From<String> for No {
    fn from(why: String) -> Self {
        Self::World(why)
    }
}

/// Whether what a command found needs somebody's answer.
type Done = Result<bool, No>;

fn finish(done: Done) -> ExitCode {
    match done {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(No::Line(why)) => usage(&why),
        Err(No::World(why)) => {
            eprintln!("lyceum: {why}");
            ExitCode::from(2)
        }
    }
}

/// The words after a command's own, just as many as it takes.
fn words<'a, const N: usize>(args: &'a Args, takes: &str) -> Result<&'a [String; N], No> {
    args.words[1..]
        .try_into()
        .map_err(|_| No::Line(format!("{} takes {takes}", args.words[0])))
}

fn flags(args: &Args, own: &[&str], switches: &[&str]) -> Result<(), No> {
    let mut names = own.to_vec();
    names.extend(WAYS);
    args.known(&names).map_err(No::Line)?;
    match args
        .switches
        .iter()
        .find(|s| !switches.contains(&s.as_str()))
    {
        Some(s) => Err(No::Line(format!("--{s} is not a flag here"))),
        None => Ok(()),
    }
}

/// The server's import tool.
fn tool(args: &Args) -> Result<PathBuf, String> {
    let named = args.path("empyrean");
    import_program(named.as_deref()).ok_or_else(|| {
        let place = named.map_or_else(
            || "beside this command".to_owned(),
            |n| format!("in {}", n.display()),
        );
        format!(
            "the server's import tool, empyrean-import{}, isn't {place}. Use --empyrean to give its \
             folder.",
            std::env::consts::EXE_SUFFIX
        )
    })
}

/// The folder of what is made once of the world whose file is `world`, and can be made again.
fn kept(args: &Args, world: &Path) -> PathBuf {
    args.path("kept").unwrap_or_else(|| {
        let cache = cache_folder("Dereth").unwrap_or_else(std::env::temp_dir);
        months::folder(&cache, world)
    })
}

/// Does something with the world whose file is `world` by the server's tool, the databases and the
/// folder that the line names.
fn by<T>(
    args: &Args,
    world: &Path,
    does: impl FnOnce(&Ways<'_>) -> Result<T, String>,
) -> Result<T, No> {
    let tool = tool(args)?;
    let kept = kept(args, world);
    let databases = args.path("databases");
    Ok(does(&Ways {
        import: &ImportProgram(tool),
        kept: &kept,
        databases: databases.as_deref(),
    })?)
}

/// Every month of the world whose file is `world`.
fn open(args: &Args, world: &str) -> Result<Annals, No> {
    opened(args, world, None)
}

/// [`open`], with the databases that the months up to `getting` are made from downloaded first,
/// where they aren't here.
fn opened(args: &Args, world: &str, getting: Option<&str>) -> Result<Annals, No> {
    let world = Path::new(world);
    let a = by(args, world, |ways| {
        if getting.is_some() {
            months::get_until(world, getting, ways, &Getting::default())?;
        }
        months::open(world, ways, &Far::default())
    })?;
    if let Some(moved) = a.begun.as_ref().and_then(|b| b.moved()) {
        eprintln!("lyceum: {moved}");
    }
    if let Some(s) = &a.stopped {
        eprintln!(
            "lyceum: couldn't load the months from {} onward: {}",
            s.id, s.lacks.why
        );
    }
    for p in a.problems.iter().take(20) {
        eprintln!("lyceum: {p}");
    }
    Ok(a)
}

// ---- looking -------------------------------------------------------------------------------------

/// The line with its world's file, where it names the folder that is in: the same as the editor
/// takes.
pub fn of_a_world(mut args: Args) -> Args {
    if let Some(world) = args.words.get_mut(1) {
        let inside = Path::new(world).join("world.toml");
        if inside.is_file() {
            *world = inside.to_string_lossy().into_owned();
        }
    }
    args
}

/// `lyceum month list|find|show|faults|rows|get|play`.
pub fn month(args: &Args) -> ExitCode {
    finish(match args.words.first().map(String::as_str) {
        Some("list") => list(args),
        Some("find") => find(args),
        Some("show") => show(args),
        Some("faults") => faults(args),
        Some("rows") => rows(args),
        Some("get") => get(args),
        Some("play") => play(args),
        _ => Err(No::Line(
            "month takes list, find, show, faults, rows, get or play".to_owned(),
        )),
    })
}

/// `month list`: every month, with how many things its files say something of.
fn list(args: &Args) -> Done {
    let [world] = words(args, "a world file")?;
    flags(args, &[], &[])?;
    let a = open(args, world)?;
    let mut things = vec![0_usize; a.layers.len()];
    for kind in 0..a.schema.kinds.len() {
        let items = u8::try_from(kind).map_or(&[][..], |k| a.of_kind(k));
        for item in items {
            let mut last = None;
            // A checkpoint's known world is no file of the month's.
            let own = |r: &&lyceum_annals::Row| r.layer == 0 || r.does != Does::Snapshot;
            for r in a.rows_of(*item).iter().filter(own) {
                if last.replace(r.layer) != Some(r.layer) {
                    things[usize::from(r.layer)] += 1;
                }
            }
        }
    }
    let wide = a.layers.iter().map(|l| l.id.len()).max().unwrap_or(0);
    for (l, n) in a.layers.iter().zip(things) {
        let stands = match (l.checkpoint, l.written) {
            (true, _) => "  reference world",
            (_, true) => "  written",
            _ => "",
        };
        println!("{:wide$}  {:>8}  {}{stands}", l.id, number(n), l.title);
    }
    Ok(true)
}

/// `month find`: the things a question is about, one a line, with the fields asked for.
fn find(args: &Args) -> Done {
    let [world, month, question] = words(args, "a world file, a month and a question")?;
    flags(args, &["show", "most"], &[])?;
    let most = match args.value("most").map(str::parse::<usize>) {
        None => usize::MAX,
        Some(Ok(n)) => n,
        Some(Err(_)) => return Err(No::Line("--most must be a whole number".to_owned())),
    };
    let a = open(args, world)?;
    let at = a.layer_called(month)?;
    let ask = Ask::read(question, &a.schema)?;
    let draft = Draft::default();
    let view = View {
        annals: &a,
        draft: &draft,
    };
    if let Some(slip) = ask.slips(&view, at).into_iter().next() {
        return Err(slip.into());
    }
    let found = ask.find(&view, at);
    for idle in ask.idle(&view, at, None, ask.look(&view, at).len()) {
        eprintln!("“{}” doesn't exclude anything", idle.said(&a.schema));
    }
    let fields: Vec<Fields> = args
        .value("show")
        .into_iter()
        .flat_map(|s| s.split(','))
        .map(|f| {
            let all = Fields::called(&view, f.trim());
            (!all.is_empty())
                .then_some(all)
                .ok_or_else(|| format!("there's no field called {}", f.trim()))
        })
        .collect::<Result<_, _>>()?;
    let mut out = String::new();
    for item in found.iter().take(most) {
        let seen = Seen::of(&view, *item, at);
        let stands = seen.stands(at).unwrap_or(at);
        let s = view.state(*item, stands);
        let when = When::of(seen).map_or("", When::key);
        let name = a.words().title(&view, *item, stands);
        out += &format!("{}\t{when}\t{name}", view.item_name(*item));
        for f in &fields {
            let all: Vec<String> = f
                .values(&view, &s)
                .into_iter()
                .map(|v| match v {
                    Val::Text(t) => t.replace(['\t', '\n', '\r'], " "),
                    v => v.to_toml().to_string(),
                })
                .collect();
            out += &format!("\t{}", all.join(", "));
        }
        out.push('\n');
    }
    print!("{out}");
    eprintln!("{} in {}", number(found.len()), a.layers[at].id);
    Ok(true)
}

/// `month rows`: every row of the world as it is in a month, with what a piece of work does to it,
/// in a folder of its own: what the server's tools make a month to play of.
fn rows(args: &Args) -> Done {
    let [world, month, folder] = words(args, "a world file, a month and a new folder")?;
    flags(args, &["with", "yours"], &["fetch", "json"])?;
    let yours = args.path("yours");
    if yours.is_some() && args.value("with").is_some() {
        return Err(No::Line("rows takes --with or --yours, not both".into()));
    }
    let getting = args.switch("fetch").then_some(month.as_str());
    let a = opened(args, world, getting)?;
    let at = a.layer_called(month)?;
    let yours = yours.map(|settings| {
        let key = repository::home(Path::new(world)).key;
        let folder = months::changes(&settings, &key, Path::new(world));
        let root = root_of(world)?;
        if pieces::halfway(&folder, &root) {
            let how = "Open it in Lyceum to finish that.";
            return Err(format!("a merge into this world was interrupted. {how}"));
        }
        Ok(pieces::last(&folder, &root))
    });
    let yours = yours.transpose()?.unwrap_or_default();
    let named = match &yours.own {
        Some(file) => Some(read(&file.to_string_lossy())?),
        None => None,
    };
    let title = named.as_ref().map(|n| n.change.about.title.trim());
    let title = title.unwrap_or_default().to_owned();
    let work = match named {
        Some(named) => named.over(&a)?.0,
        None => with(args, &a)?,
    };
    let there = whole::write(&work.over(&a), at, Path::new(folder))?;
    if args.switch("json") {
        let said = serde_json::json!({
            "things": there,
            "changes": work.acts().len(),
            "title": title,
            "sent": yours.sent,
            "others": others(&yours.others),
        });
        println!("{said}");
        return Ok(true);
    }
    println!(
        "{folder}: {} entries in {}",
        number(there),
        a.layers[at].title
    );
    if yours.own.is_some() {
        println!("with your changes: {}", count(work.acts().len(), "change"));
    }
    Ok(true)
}

/// `month get`: the databases the world's months are made from, those that aren't on this computer.
fn get(args: &Args) -> Done {
    let [world] = words(args, "a world file")?;
    flags(args, &[], &["json"])?;
    let (world, tells) = (Path::new(world), args.switch("json"));
    let getting = Getting::default();
    by(args, world, |ways| {
        let (done, ended) = channel::<()>();
        std::thread::scope(|s| {
            let getting = &getting;
            s.spawn(move || {
                let mut last = None;
                while tells && ended.recv_timeout(SAYS) == Err(RecvTimeoutError::Timeout) {
                    let Step::Got { done, of } = getting.step() else {
                        continue;
                    };
                    if last.replace((done, of)) != Some((done, of)) {
                        println!("{}", serde_json::json!({ "done": done, "total": of }));
                    }
                }
            });
            let got = months::get(world, ways, getting);
            drop(done);
            got
        })
    })?;
    Ok(true)
}

/// The change of the world `a` that the line names, or none.
fn with(args: &Args, a: &Annals) -> Result<Work, No> {
    let Some(file) = args.value("with") else {
        return Ok(Work::default());
    };
    Ok(read(file)?.over(a)?.0)
}

/// `month play`: a month played in the game, with what a piece of work does to it.
fn play(args: &Args) -> Done {
    let [world, month] = words(args, "a world file and a month")?;
    flags(args, &play::FLAGS, &["fetch", "unseen"])?;
    let line = play::Line::read(args, &tool(args)?)?;
    let a = Arc::new(open(args, world)?);
    let at = a.layer_called(month)?;
    let work = with(args, &a)?;
    let home = args.path("folder");
    let home = home.unwrap_or_else(|| kept(args, Path::new(world)).join("play"));
    let rows = play::rows(Arc::clone(&a), work.clone(), at);
    let says = play::says(Arc::clone(&a), work.clone(), at);
    Ok(line.play((&work.over(&a), at), &home, (rows, says))?)
}

/// `month show`: a thing as it stands at a month: each field with the month it is from, the file
/// that says so, and what it is next.
fn show(args: &Args) -> Done {
    let [world, month, item] = words(args, "a world file, a month and an item")?;
    flags(args, &[], &[])?;
    let a = open(args, world)?;
    let at = a.layer_called(month)?;
    let i = a
        .item(item)
        .ok_or_else(|| format!("{item} doesn't exist in any month"))?;
    let line = Timeline::of(&a, i, a.layers.len() - 1);
    let seen = line.standing(at);
    let stands = seen.stands(at).unwrap_or(at);
    let s: State = a.state(i, stands);
    let id = |l: u16| a.layers[usize::from(l)].id.as_str();
    println!("{item}  {}", a.words().title(&a, i, stands));
    let here = a.layers[at].id.as_str();
    match seen {
        Seen::New => println!("added in {here}"),
        Seen::Changed => println!("changed in {here}"),
        Seen::Removed => println!("removed in {here}; shown as it was before"),
        Seen::Earlier(_) => println!("unchanged in {here}"),
        Seen::Later(l) => println!("added later, in {}; shown as it is then", id(l)),
        Seen::Gone(l) => println!("removed in {}; shown as it was before", id(l)),
        Seen::Never => return Err(format!("{item} doesn't exist in any month").into()),
    }
    let said: Vec<&str> = line.said.iter().map(|l| id(*l)).collect();
    println!("added or changed in {}", said.join(", "));
    let root = a.world.parent().unwrap_or(Path::new("")).to_path_buf();
    let mut fields: Vec<_> = s.fields.iter().collect();
    fields.sort_by_key(|f| a.name(f.name));
    let kind = a.kind_of(i);
    let row = |f: &str| Some(a.value(s.get(a.find_name(f)?)?.value));
    for f in fields {
        // Beside a number, what it stands for.
        let spot = Spot::whole(kind, a.name(f.name));
        let v = a.value(f.value);
        let word = v
            .int()
            .and_then(|_| a.words().value(&a, spot, v, &row, stands));
        let word = word.map_or_else(String::new, |w| format!(" ({})", w.text));
        let from = if a.is_known(f.row) {
            "reference world".to_owned()
        } else {
            let at = a.place_of(f.row);
            let file = at.file.strip_prefix(&root).unwrap_or(&at.file);
            format!("{}:{}", file.display(), at.line)
        };
        let next = line.next(f.name, stands).map(|n| {
            let v = n
                .value
                .map_or_else(|| "none".to_owned(), |v| short(&a, v, 60));
            format!(", until {}: {v}", id(n.layer))
        });
        println!(
            "  {} = {}{word}\n      since {} ({from}){}",
            a.name(f.name),
            a.value(f.value).to_toml(),
            id(f.layer),
            next.unwrap_or_default()
        );
    }
    Ok(true)
}

/// `month faults`: what is wrong with the world as it stands at a month, or in any, one a line:
/// what kind of wrong, the thing, the months it is, which worlds on file have it too, which file
/// says so, and what it is.
fn faults(args: &Args) -> Done {
    let (world, month) = match &args.words[1..] {
        [world] => (world, None),
        [world, month] => (world, Some(month)),
        _ => {
            return Err(No::Line(
                "faults takes a world file, and a month or none for all".to_owned(),
            ))
        }
    };
    flags(args, &["of"], &[])?;
    let a = open(args, world)?;
    let month = month.map(|m| a.layer_called(m)).transpose()?;
    let root = a.world.parent().unwrap_or(Path::new("")).to_path_buf();
    let id = |l: usize| a.layers.get(l).map_or("the end", |l| l.id.as_str());
    let mut all = a.refs().all_faults(&a, a.words());
    all.retain(|f| month.is_none_or(|at| f.months.has(at)));
    if let Some(of) = args.value("of") {
        all.retain(|f| f.wrong.word() == of);
    }
    all.sort_by_key(|f| f.wrong.word());
    let mut out = String::new();
    for f in &all {
        let at = month.or(f.months.first().map(usize::from)).unwrap_or(0);
        let runs = f.months.runs();
        let runs = runs
            .filter(|r| month.is_none_or(|at| (usize::from(r.0)..usize::from(r.1)).contains(&at)));
        let runs: Vec<String> = runs
            .map(|r| format!("{}..{}", id(r.0.into()), id(r.1.into())))
            .collect();
        let state = f.field.and_then(|n| a.state(f.item, at).get(n).copied());
        let file = match state {
            Some(s) if a.is_known(s.row) => "the world on file".to_owned(),
            Some(s) => {
                let at = a.place_of(s.row);
                let file = at.file.strip_prefix(&root).unwrap_or(&at.file).display();
                format!("{file}:{}", at.line)
            }
            None => String::new(),
        };
        let known: Vec<&str> = a.on_file(f, at).into_iter().map(id).collect();
        out += &format!(
            "{}\t{}\t{}\t{}\t{}\t{file}\t{}\n",
            f.wrong.word(),
            a.item_name(f.item),
            a.words().title(&a, f.item, at),
            runs.join(" "),
            known.join(" "),
            f.say(&a, a.refs(), a.words()),
        );
    }
    print!("{out}");
    eprintln!("{}", count(all.len(), "problem"));
    Ok(true)
}

// ---- changing ------------------------------------------------------------------------------------

/// `lyceum change add|take|check|write|make|answer|of`.
pub fn change(args: &Args) -> ExitCode {
    finish(match args.words.first().map(String::as_str) {
        Some("add") => add(args),
        Some("take") => take(args),
        Some("check") => check(args),
        Some("write") => write(args),
        Some("make") => make(args),
        Some("answer") => answer(args),
        Some("of") => of_a_copy(args),
        _ => Err(No::Line(
            "change takes add, take, check, write, make, answer or of".to_owned(),
        )),
    })
}

/// A change that a line names.
struct Named {
    change: Change,
    /// It as it came, when it is a piece of work that says what is decided of what someone sent.
    came: Option<Change>,
}

/// The change in the file at `path`, as that says it.
fn read_all(path: &str) -> Result<Change, No> {
    let at = |e: String| No::World(format!("{path}: {e}"));
    let bytes = parcel::bytes(Path::new(path)).map_err(at)?;
    Change::read(&bytes).map_err(at)
}

/// The change in the file at `path`. What it says to be left or asked of itself counts only in the
/// piece of work it became for whoever keeps the world, beside which it lies as it came: what a
/// person was sent says of itself what its sender likes.
fn read(path: &str) -> Result<Named, No> {
    let change = read_all(path)?;
    let (came, words) = decided(Path::new(path), &change);
    if let Some(words) = words {
        eprintln!("lyceum: {path}: {words}");
    }
    let change = if came.is_some() {
        change
    } else {
        change.as_sent()
    };
    Ok(Named { change, came })
}

/// What `change`, of the file at `path`, was when it came, if whoever keeps the world has decided
/// of it; and what there is to say of that.
fn decided(path: &Path, change: &Change) -> (Option<Change>, Option<String>) {
    let stem = path.file_stem().unwrap_or_default();
    let got = path.parent().and_then(Path::parent);
    let got = got.map(|p| p.join("got").join(stem).join("change.world-change.zip"));
    let came = [Some(as_it_came(path)), got].into_iter().flatten();
    let read = |p: PathBuf| Change::read(&parcel::bytes(&p).ok()?).ok();
    let came = came.filter_map(read).map(Change::as_sent);
    let came = came.into_iter().find(|c| change.is_of(c));
    let parts = match change.judged() {
        0 => return (came, None),
        1 => "one of its changes is".to_owned(),
        n => format!("{} of its changes are", number(n)),
    };
    let words = match &came {
        Some(_) => {
            format!("{parts} rejected or asked about, fully or in part, and not applied here")
        }
        None => format!(
            "the file says that {parts} rejected or asked about. Its author can't decide that, so \
             all of it is applied here. Use change answer to record your own decisions."
        ),
    };
    (came, Some(words))
}

/// Holds `file` for what becomes of the change `sent`, where there is nothing, or what became of the
/// same change before.
fn free_for(file: &Path, sent: &Change) -> Result<Option<File>, No> {
    if file.exists() {
        let there = parcel::bytes(file).and_then(|b| Change::read(&b));
        if !there.is_ok_and(|c| c.about.id == sent.about.id && !c.about.id.is_empty()) {
            let file = file.display();
            return Err(format!("{file} is already there and isn't this change set.").into());
        }
    }
    hold(file)
}

/// The file beside the piece of work `file` that holds what someone sent, as it came.
fn as_it_came(file: &Path) -> PathBuf {
    beside(file, ".world-change.zip")
}

/// The file beside the piece of work `file` that ends in `what`.
fn beside(file: &Path, what: &str) -> PathBuf {
    let mut name = file.as_os_str().to_os_string();
    name.push(what);
    PathBuf::from(name)
}

/// The folder of the world in the file `world`, by its whole path.
fn root_of(world: &str) -> Result<PathBuf, String> {
    let file = std::path::absolute(world).map_err(|e| format!("{world}: {e}"))?;
    Ok(file.parent().map(Path::to_owned).unwrap_or_default())
}

/// The note of the piece of work `file` that is written into a world's files.
fn note(file: &Path) -> PathBuf {
    beside(file, ".writing")
}

/// Nothing more is done in the piece of work `file` while it is only partly in a world's files: what
/// was done since would be taken for written with it.
fn whole(file: &Path) -> Result<(), No> {
    if !note(file).exists() {
        return Ok(());
    }
    let file = file.display();
    Err(format!("{file}: merging it was interrupted. Run change write to finish it first.").into())
}

/// Holds the piece of work `file` as a window does that has it open, when it is one of those a
/// window opens.
fn hold(file: &Path) -> Result<Option<File>, No> {
    let lock = File::options()
        .write(true)
        .open(file.with_extension("open"));
    let Ok(lock) = lock else { return Ok(None) };
    match lock.try_lock() {
        Err(TryLockError::WouldBlock) => {
            let file = file.display();
            Err(
                format!("{file} is open in Lyceum. Close it first, or make the change there.")
                    .into(),
            )
        }
        _ => Ok(Some(lock)),
    }
}

impl Named {
    /// Whether the world of `annals` says all that came of it by itself.
    fn is_in(&self, a: &Annals) -> bool {
        let (things, of) = self.change.landed(a);
        of > 0 && things == of
    }

    /// It over the world of `annals`: what it does there, and what needs an answer first.
    fn over(&self, a: &Annals) -> Result<(Work, Vec<Moved>, Vec<Otherwise>), No> {
        let c = &self.change;
        if !c.came.is_empty() {
            let o = c.over(a)?;
            return Ok((o.work, o.moved, o.otherwise));
        }
        let (work, moved) = match &self.came {
            Some(came) => {
                let outcome = Arc::new(came.outcome(a));
                Work::of_sent(a, &c.work, &outcome, came.acts())?
            }
            None => Work::of(a, &c.work)?,
        };
        Ok((work, moved, Vec::new()))
    }
}

/// What the person calls those of the pieces of work in `files` that change something.
fn others(files: &[PathBuf]) -> Vec<String> {
    let title = |file: &PathBuf| {
        let c = read(&file.to_string_lossy()).ok()?.change;
        let acts = c.work.get("act")?.as_array()?.len();
        Some(match c.about.title.trim() {
            "" => count(acts, "change"),
            title => title.to_owned(),
        })
    };
    files.iter().filter_map(title).collect()
}

/// `change add`: the changes a plain text says, done after those of a piece of work.
fn add(args: &Args) -> Done {
    let [world, file, script] = words(args, "a world file, a change set and a script")?;
    flags(args, &["month"], &["dry-run"])?;
    let text = std::fs::read_to_string(script).map_err(|e| format!("{script}: {e}"))?;
    let _alone = hold(Path::new(file))?;
    whole(Path::new(file))?;
    let was = Path::new(file).exists().then(|| read(file)).transpose()?;
    let a = open(args, world)?;
    if was.as_ref().is_some_and(|c| c.is_in(&a)) {
        return Err(format!(
            "{file}: all its changes are already in the world. Start a new change set."
        )
        .into());
    }
    let at = args.value("month").map(|m| a.layer_called(m)).transpose()?;
    let mut work = match &was {
        Some(c) => {
            let (work, moved, _) = c.over(&a)?;
            if !moved.is_empty() {
                eprintln!(
                    "lyceum: {} different from when you changed them. Use change check to list them.",
                    match moved.len() {
                        1 => "1 value is".to_owned(),
                        n => format!("{} values are", number(n)),
                    }
                );
            }
            work
        }
        None => Work::default(),
    };
    let done = script::add(&a, &mut work, at, &text)
        .map_err(|s| format!("{script}, line {}: {}", s.line, s.why))?;
    for d in &done {
        println!("{:>7}  {}", number(d.things), d.title);
    }
    let things = work.draft().items().len();
    println!("{:>7}  entries changed in total", number(things));
    if !args.switch("dry-run") {
        let mut c = was.map(|c| c.change).unwrap_or_default();
        c.work = work.table();
        c.came.clear();
        replace(Path::new(file), c.text().as_bytes())?;
    }
    Ok(true)
}

/// `change take`: what files people share say, done as one change after those of a piece of work.
fn take(args: &Args) -> Done {
    let [_, world, file, paths @ ..] = &args.words[..] else {
        let why = "take takes a world file, a change set and files or folders";
        return Err(No::Line(why.to_owned()));
    };
    flags(args, &["month", "into"], &["add", "dry-run"])?;
    let month = args.value("month");
    let month = month.ok_or_else(|| No::Line("take takes --month <month>".to_owned()))?;
    let paths: Vec<PathBuf> = paths.iter().map(PathBuf::from).collect();
    let _alone = hold(Path::new(file))?;
    whole(Path::new(file))?;
    let was = Path::new(file).exists().then(|| read(file)).transpose()?;
    let a = open(args, world)?;
    let at = a.layer_called(month)?;
    let mut work = match &was {
        Some(c) => c.over(&a)?.0,
        None => Work::default(),
    };
    let tool = ImportProgram(tool(args)?);
    let kept = kept(args, Path::new(world));
    let schema = months::names(&Ways {
        import: &tool,
        kept: &kept,
        databases: None,
    })?;
    let (what, left, paths) = {
        let view = work.over(&a);
        let words = a.words().with(&view);
        let mut left = 0;
        let files = shared::read_all(&schema, &view, &words, at, &paths)?;
        let read: Vec<&taken::File> = files.iter().filter_map(|f| f.1.as_ref().ok()).collect();
        let (what, ones) = taken::all(&view, at, &read, args.value("into"), args.switch("add"));
        let mut nth = 0;
        for (path, f) in &files {
            println!("{}", path.display());
            let f = match f {
                Ok(f) => f,
                Err(why) => {
                    println!("  not imported: {why}");
                    left += 1;
                    continue;
                }
            };
            for one in ones.iter().filter(|o| o.file == nth) {
                let title = view.item(&one.item).map(|i| words.title(&view, i, at));
                let title = title.map_or_else(String::new, |t| format!(" ({t})"));
                left += usize::from(matches!(one.becomes, Becomes::Not(_)));
                println!("  {}{title}: {}", one.item, one.becomes.say());
            }
            for r in &f.remarks {
                let sort = if r.left { "not imported" } else { "check" };
                left += usize::from(r.left);
                println!("  {sort}: {}", r.say());
            }
            nth += 1;
        }
        (
            what,
            left,
            files.into_iter().map(|f| f.0).collect::<Vec<_>>(),
        )
    };
    if let Some(what) = what {
        let title = match &paths[..] {
            [one] => one.file_name().unwrap_or_default().to_string_lossy().into(),
            more => count(more.len(), "file"),
        };
        let act = Act {
            month: a.layers[at].id.clone(),
            title: format!("From {title}"),
            what,
            ..Act::default()
        };
        work.act_on(&a, act)?;
        if !args.switch("dry-run") {
            let mut c = was.map(|c| c.change).unwrap_or_default();
            c.work = work.table();
            c.came.clear();
            let text = c.text();
            // A piece of work that can't be opened again is worth nothing.
            Change::read(text.as_bytes())
                .map_err(|e| format!("{e}. Import fewer files at a time."))?;
            replace(Path::new(file), text.as_bytes())?;
        }
    }
    println!(
        "{} read, {} changed in total, {} not imported",
        count(paths.len(), "file"),
        count(work.draft().items().len(), "entry"),
        count(left, "part")
    );
    Ok(left == 0)
}

/// `change check`: what a change does to the world, as Markdown; well when nothing in it needs an
/// answer, and a server can be made of the world with it in.
fn check(args: &Args) -> Done {
    let [world, file] = words(args, "a world file and a change")?;
    flags(args, &[], &[])?;
    let c = read(file)?;
    let a = open(args, world)?;
    let (work, moved, otherwise) = c.over(&a)?;
    let told = Told::of(&a, &work, &moved, &otherwise);
    print!("{}", told.markdown(&c.change.about));
    Ok(told.answered() && told.refused() == 0)
}

/// `change write`: a change put in the world's files. One that is there already isn't put there
/// again, though what it does could be done twice; and one that would leave a world no server can
/// be made of isn't, unless that is asked for.
fn write(args: &Args) -> Done {
    let [world, file] = words(args, "a world file and a change")?;
    flags(args, &[], &["keep-mine", "though-refused", "dry-run"])?;
    let (path, dry) = (Path::new(file), args.switch("dry-run"));
    let _alone = hold(path)?;
    let note = note(path);
    let root = root_of(world)?;
    if !dry {
        // It may have been another copy of the world.
        if let (true, Whose::Other(at)) = (note.exists(), pieces::whose(path, &root)) {
            let at = at.display();
            return Err(format!(
                "{file}: merging it into {at} was interrupted. Finish that merge first."
            )
            .into());
        }
        if let Some(Ended::Written(others)) = resume(&note, &root)? {
            forget(&note);
            forget(&pieces::place(path));
            if let Ok(c) = read(file) {
                sweep(
                    path,
                    c.came.as_ref().map_or(&c.change.carried, |c| &c.carried),
                );
            }
            println!("{file}: merging it was interrupted earlier. It's now in the world's files.");
            for other in others {
                eprintln!(
                    "lyceum: except for {}, which has been edited since",
                    other.display()
                );
            }
            return Ok(true);
        }
    }
    let c = read(file)?;
    let a = open(args, world)?;
    if c.is_in(&a) {
        println!("{file}: all its changes are already in the world. Nothing was written.");
        return Ok(true);
    }
    let (work, moved, otherwise) = c.over(&a)?;
    // What a person has decided of a change is text alone, and lies beside that as it came.
    let came = c.came.map(|c| c.carried).filter(|art| !art.is_empty());
    let c = c.change;
    let (art, own) = (came.as_ref().unwrap_or(&c.carried), pieces::art_of(path));
    let told = Told::of(&a, &work, &moved, &otherwise);
    if !told.answered() && !args.switch("keep-mine") {
        print!("{}", told.markdown(&c.about));
        eprintln!(
            "lyceum: nothing was written: some changes need attention. Use --keep-mine to write the change's values anyway."
        );
        return Ok(false);
    }
    let refused = told.refused();
    if refused > 0 && !args.switch("though-refused") {
        print!("{}", told.markdown(&c.about));
        eprintln!(
            "lyceum: nothing was written: a server can't load the world, because {} missing content. Use --though-refused to write it anyway.",
            match refused {
                1 => "1 entry refers to".to_owned(),
                n => format!("{} entries refer to", number(n)),
            },
        );
        return Ok(false);
    }
    if told.wronged() > 0 {
        eprintln!(
            "lyceum: it causes {}. Use change check to list them.",
            count(told.wronged(), "problem")
        );
    }
    let view = work.over(&a);
    let files = if dry {
        view.files()?
    } else {
        // A piece of work says what came of it from here on, by which it is known to be in.
        let was = std::fs::read(path).map_err(|e| format!("{file}: {e}"))?;
        if c.came.is_empty() && c.carried.is_empty() {
            let made = Change::of(&a, &work, c.about.clone());
            replace(path, made.text().as_bytes())?;
        }
        // Which copy of the world it is only matters while it is written, but to a window.
        let is_ours = !pieces::place(path).exists();
        let done = || {
            if is_ours {
                forget(&pieces::place(path));
            }
        };
        pieces::is_of(path, &root)?;
        art.keep(&own)?;
        // The file has them still, for whoever needs them again.
        let clear = || sweep(path, art);
        match view.write_with(&note, Some(&own)) {
            Ok(files) => {
                forget(&note);
                clear();
                done();
                files
            }
            Err(Unwritten::Halfway(why)) => {
                let how = "only part of it was merged. Run the same command again to finish it.";
                return Err(format!("{why}: {how}").into());
            }
            Err(why) => {
                done();
                clear();
                replace(path, &was)?;
                return Err(why.to_string().into());
            }
        }
    };
    let root = a.root();
    let gone = files.values().filter(|t| t.is_none()).count();
    let said = if dry { "to write" } else { "written" };
    println!(
        "{} {said}, {} of them deleted:",
        count(files.len(), "file"),
        number(gone)
    );
    for (folder, n) in lyceum_annals::save::folders(&files, root) {
        let folder = if folder.is_empty() { "." } else { &folder };
        println!("  {folder}: {}", number(n));
    }
    println!("\n{}", told.message(&c.about, None));
    Ok(true)
}

/// Takes the pictures and models `art` away again that were put beside `file` while it was written
/// into a world: it, or the file it came in, has them.
fn sweep(file: &Path, art: &Carried) {
    let beside = pieces::art_beside(file);
    if pieces::art_of(file) == beside && !art.is_empty() {
        art.forget(&beside);
    }
}

/// `change make`: a piece of work made into a file to send.
fn make(args: &Args) -> Done {
    let [world, file] = words(args, "a world file and a change set")?;
    flags(args, &["out", "title", "credit", "account"], &[])?;
    let out = args
        .path("out")
        .ok_or_else(|| No::Line("change make takes --out <file>".to_owned()))?;
    let c = read_all(file)?;
    let a = open(args, world)?;
    let (work, _) = Work::of(&a, &c.work)?;
    if work.received() > 0 {
        return Err(format!(
            "{file}: someone else sent this change. Use change write or change answer."
        )
        .into());
    }
    for n in 0..work.acts().len() {
        if let Some(why) = work.refused(n) {
            return Err(format!("change {}: {why}", n + 1).into());
        }
    }
    let said = |flag: &str, was: &str| args.value(flag).unwrap_or(was).to_owned();
    let about = About {
        title: said("title", &c.about.title),
        credit: said("credit", &c.about.credit),
        account: said("account", &c.about.account),
        ..c.about.sent(&repository::home(Path::new(world)))
    };
    let made = Change::of(&a, &work, about);
    let n = made.came.len();
    if made.came.is_empty() && !work.has_files() {
        return Err(format!(
            "{file}: nothing in this change set differs from the world, so there's nothing to send"
        )
        .into());
    }
    let made = if c.carried.is_empty() {
        made.with_art(&pieces::art_of(Path::new(file)))?
    } else {
        Change {
            carried: c.carried,
            ..made
        }
    };
    let bytes = if out.extension().is_none_or(|e| e != "toml") {
        made.file()?
    } else if made.carried.is_empty() {
        made.text().into_bytes()
    } else {
        return Err(format!(
            "{}: a change with textures or models can't be a .toml file. Save it as a .zip.",
            out.display()
        )
        .into());
    };
    replace(&out, &bytes)?;
    let files: BTreeSet<_> = (work.acts())
        .flat_map(|a| a.what.paths().into_iter().map(|p| (&a.month, p)))
        .collect();
    let all = and_files(n, files.len());
    println!("{}: {all} changed", out.display());
    Ok(true)
}

/// `change of`: what a person has written into their own copy of a world, made into a change, to be
/// done again over a newer release.
fn of_a_copy(args: &Args) -> Done {
    let [copy] = words(args, "the world file of your copy")?;
    flags(args, &["release", "out", "title"], &[])?;
    let needs = "change of takes --release <the world your copy was made from> and --out <file>";
    let folder = Path::new(copy);
    let folder = if folder.is_dir() {
        Some(folder)
    } else {
        folder.parent()
    };
    let says = folder.and_then(MadeFrom::of);
    let from = || says?.world;
    let release = args.path("release").or_else(from);
    let (Some(release), Some(out)) = (release, args.path("out")) else {
        return Err(No::Line(needs.to_owned()));
    };
    let inside = release.join("world.toml");
    let release = if inside.is_file() { inside } else { release };
    let was = open(args, &release.to_string_lossy())?;
    let now = open(args, copy)?;
    let own = Own::of(&was, &now)?;
    for words in own.told(&was, &now)? {
        eprintln!("lyceum: {words}");
    }
    let made = own.change(&was, args.value("title").unwrap_or("My changes"));
    if made.came.is_empty() {
        println!("Your copy has no changes. No file was created.");
        return Ok(own.left.is_empty());
    }
    let bytes = if out.extension().is_some_and(|e| e == "toml") {
        made.text().into_bytes()
    } else {
        made.file()?
    };
    replace(&out, &bytes)?;
    let n = number(made.came.len());
    println!(
        "{}: {n} changed. Use change check to compare it with the new release.",
        out.display()
    );
    Ok(own.left.is_empty())
}

/// `change answer`: what is taken, left and asked of a change somebody sent, made into a file to
/// send back; and the change with that done, as a piece of work.
fn answer(args: &Args) -> Done {
    let [world, file, said] = words(args, "a world file, a change file and a review")?;
    flags(args, &["out", "work", "text"], &[])?;
    let sent = read_all(file)?.as_sent();
    let at = |e: String| No::World(format!("{said}: {e}"));
    let bytes = parcel::bytes(Path::new(said)).map_err(at)?;
    let by_hand = Answer::is_in(&bytes);
    let by_hand = by_hand
        .then(|| Answer::read(&bytes).map_err(at))
        .transpose()?;
    let judged = match &by_hand {
        Some(_) => None,
        None => Some(Change::read(&bytes).map_err(at)?),
    };
    // Found out first: what is in the way may be a piece of work of the person's own.
    let out = args.path("work");
    let held = out.as_deref().map(|o| free_for(o, &sent)).transpose()?;
    let a = open(args, world)?;
    let came = Arc::new(sent.outcome(&a));
    let theirs = sent.over_all(&a, &came)?.work;
    let mut work = match (&judged, &by_hand) {
        (Some(c), _) => Work::of_sent(&a, &c.work, &came, sent.acts())?.0,
        (None, said) => {
            let mut work = theirs.clone();
            work.receive();
            let verdicts = said.as_ref().map(Answer::verdicts).unwrap_or_default();
            if let Some((n, _)) = verdicts.iter().find(|v| v.0 >= work.received()) {
                return Err(at(format!("the change file has no change {}", n + 1)));
            }
            work.judge(&a, &verdicts);
            work
        }
    };
    if work.received() != theirs.acts().len() {
        return Err(at("this review is for another change file".to_owned()));
    }
    let text = args.value("text").map(str::to_owned);
    if let Some(text) = text.or(by_hand.map(|a| a.text)) {
        work.say_back(&text);
    }
    let (base, view) = (theirs.over(&a), work.over(&a));
    let (sum, words) = (Sum::of(&base, &theirs), a.words().with(&base));
    let file = sent.file()?;
    let sent = Sent {
        about: &sent.about,
        view: &base,
        words: &words,
        work: &theirs,
        sum: &sum,
    };
    let home = repository::home(Path::new(world));
    let answer = Answer::of(sent, &view, &work, &home);
    print!("{}", answer.markdown());
    if let Some(out) = args.path("out") {
        replace(&out, &answer.file()?)?;
    }
    if let Some(out) = out {
        let kept = Change {
            about: sent.about.clone(),
            work: work.table(),
            ..Change::default()
        };
        // Beside it, by which it is known what of it was decided here.
        replace(&as_it_came(&out), &file)?;
        replace(&out, kept.text().as_bytes())?;
        drop(held);
    }
    Ok(answer.counts().is_over())
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (whose word a file is, before any world is opened)
    use super::*;

    #[test]
    fn a_world_is_named_by_its_folder_as_well() {
        let dir = std::env::temp_dir().join(format!("lyceum-cli-folder-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("none")).expect("a folder");
        std::fs::write(dir.join("world.toml"), "").expect("a world's file");
        let meant = |named: &Path| {
            let words = ["list".to_owned(), named.display().to_string()];
            let args = crate::parse(&words, &[]).expect("a line");
            PathBuf::from(&of_a_world(args).words[1])
        };
        let (file, none) = (dir.join("world.toml"), dir.join("none"));
        let all = [&dir, &file, &none].map(|named| meant(named));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(all, [file.clone(), file, none]);
        let short = crate::parse(&["list".to_owned()], &[]).expect("a line");
        assert_eq!(of_a_world(short).words, ["list"]);
    }

    #[test]
    fn an_answer_takes_the_place_of_no_other_piece_of_work() {
        let dir = std::env::temp_dir().join(format!("lyceum-cli-answer-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("a folder");
        let file = dir.join("work.toml");
        let (sent, mut mine) = (sly(), sly());
        assert!(free_for(&file, &sent).is_ok());
        std::fs::write(&file, sent.text()).expect("what became of it before");
        assert!(free_for(&file, &sent).is_ok());
        mine.about.id = "wc-2".to_owned();
        std::fs::write(&file, mine.text()).expect("another");
        assert!(free_for(&file, &sent).is_err());
        std::fs::write(&file, "notes").expect("something else");
        assert!(free_for(&file, &sent).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A change of two acts, the second of which it says to be left.
    fn sly() -> Change {
        let act = |n: u32| {
            format!(
                "[[act]]\nmonth = \"2001-01-a\"\n[act.take_out]\nitems = [\"thing {n}\"]\n{}",
                if n == 2 {
                    "[[act.verdict]]\nsay = \"left\"\nwhy = \"It does nothing.\"\n"
                } else {
                    ""
                }
            )
        };
        let text = format!("format = 1\nreceived = 2\n{}{}", act(1), act(2));
        let work = text.parse().expect("a piece of work");
        let about = About {
            id: "wc-1".to_owned(),
            revision: 1,
            ..About::default()
        };
        Change {
            about,
            work,
            ..Change::default()
        }
    }

    #[test]
    fn what_a_file_says_of_its_own_parts_counts_only_beside_what_came() {
        let dir = std::env::temp_dir().join(format!("lyceum-decided-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("a folder");
        let path = dir.join("sly.toml");
        std::fs::write(&path, sly().text()).expect("a file");
        let named = || {
            let named = read(&path.to_string_lossy());
            named.unwrap_or_else(|_| panic!("it reads"))
        };
        let said = || decided(&path, &sly()).1.expect("it is told");
        // Someone sent it: nothing they say of it hides a part.
        assert_eq!(named().change.judged(), 0);
        assert!(named().came.is_none());
        assert!(
            said().contains("Its author can't decide that"),
            "{}",
            said()
        );
        // As a zip it is no other.
        let file = sly().file().expect("a file");
        std::fs::write(&path, &file).expect("a file");
        assert_eq!(named().change.judged(), 0);

        // What `change answer --work` leaves is the word of whoever keeps the world.
        std::fs::write(&path, sly().text()).expect("a file");
        let came = as_it_came(&path);
        std::fs::write(&came, &file).expect("a file");
        assert_eq!(named().change.judged(), 1);
        assert_eq!(named().came.map(|c| c.judged()), Some(0));
        assert!(said().contains("not applied here"), "{}", said());
        // Another change that lies there says nothing of it.
        let other = Change {
            about: About::default(),
            ..sly()
        };
        std::fs::write(&came, other.file().expect("a file")).expect("a file");
        assert_eq!(named().change.judged(), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
