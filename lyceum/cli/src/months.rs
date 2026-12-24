//! `lyceum month` and `lyceum change`: a world repository looked at and asked at any of its months,
//! and a person's change of it written, read, told, put in its files, or made into a file to send.

use std::fs::{File, TryLockError};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use lyceum_annals::answer::Sent;
use lyceum_annals::change::{About, Change, Otherwise};
use lyceum_annals::tell::{number, short, Told};
use lyceum_annals::timeline::Seen;
use lyceum_annals::writing::{forget, replace, resume, Ended};
use lyceum_annals::{
    parcel, repository, script, whole, Annals, Answer, Ask, Does, Draft, Far, Fields, Moved,
};
use lyceum_annals::{Read, State, Sum, Timeline, Val, View, When, Work};
use lyceum_foundry::export::{cache_folder, ImportProgram};
use lyceum_foundry::months::{self, Ways};

use crate::{import_program, usage, Args};

/// The flags every one of these commands takes: the folder of the server's import tool, the folder
/// of world databases, and where what is read once is kept.
const WAYS: [&str; 3] = ["empyrean", "databases", "kept"];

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
    import_program(args.path("empyrean").as_deref()).ok_or_else(|| {
        "the server's import tool isn't here: --empyrean names the folder it is in".to_owned()
    })
}

/// The folder of what is made once of the world whose file is `world`, and can be made again.
fn kept(args: &Args, world: &Path) -> PathBuf {
    args.path("kept").unwrap_or_else(|| {
        let cache = cache_folder("Dereth").unwrap_or_else(std::env::temp_dir);
        months::folder(&cache, world)
    })
}

/// Every month of the world whose file is `world`.
fn open(args: &Args, world: &str) -> Result<Annals, No> {
    let tool = tool(args)?;
    let world = Path::new(world);
    let kept = kept(args, world);
    let databases = args.path("databases");
    let ways = Ways {
        import: &ImportProgram(tool),
        kept: &kept,
        databases: databases.as_deref(),
    };
    let a = months::open(world, &ways, &Far::default())?;
    if let Some(s) = &a.stopped {
        eprintln!("lyceum: the months stop before {}: {}", s.id, s.why);
    }
    for p in a.problems.iter().take(20) {
        eprintln!("lyceum: {p}");
    }
    Ok(a)
}

// ---- looking -------------------------------------------------------------------------------------

/// `lyceum month list|find|show|faults|rows`.
pub fn month(args: &Args) -> ExitCode {
    finish(match args.words.first().map(String::as_str) {
        Some("list") => list(args),
        Some("find") => find(args),
        Some("show") => show(args),
        Some("faults") => faults(args),
        Some("rows") => rows(args),
        _ => Err(No::Line(
            "month takes list, find, show, faults or rows".to_owned(),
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
            (true, _) => "  the world on file",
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
        Some(Err(_)) => return Err(No::Line("--most is a whole number".to_owned())),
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
        eprintln!("“{}” leaves nothing out", idle.said(&a.schema));
    }
    let fields: Vec<Fields> = args
        .value("show")
        .into_iter()
        .flat_map(|s| s.split(','))
        .map(|f| {
            let all = Fields::called(&view, f.trim());
            (!all.is_empty())
                .then_some(all)
                .ok_or_else(|| format!("nothing has a field called {}", f.trim()))
        })
        .collect::<Result<_, _>>()?;
    let mut out = String::new();
    for item in found.iter().take(most) {
        let seen = Seen::of(&view, *item, at);
        let stands = seen.stands(at).unwrap_or(at);
        let s = view.state(*item, stands);
        let when = When::of(seen).map_or("", When::word);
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
    flags(args, &["with"], &[])?;
    let a = open(args, world)?;
    let at = a.layer_called(month)?;
    let work = with(args, &a)?;
    let there = whole::write(&work.over(&a), at, Path::new(folder))?;
    println!(
        "{folder}: {} things in {}",
        number(there),
        a.layers[at].title
    );
    Ok(true)
}

/// The change of the world `a` that the line names, or none.
fn with(args: &Args, a: &Annals) -> Result<Work, No> {
    let Some(file) = args.value("with") else {
        return Ok(Work::default());
    };
    Ok(Work::of(a, &read(file)?.work)?.0)
}

/// `month show`: a thing as it stands at a month: each field with the month it is from, the file
/// that says so, and what it is next.
fn show(args: &Args) -> Done {
    let [world, month, item] = words(args, "a world file, a month and a thing")?;
    flags(args, &[], &[])?;
    let a = open(args, world)?;
    let at = a.layer_called(month)?;
    let i = a
        .item(item)
        .ok_or_else(|| format!("the world never has {item}"))?;
    let line = Timeline::of(&a, i, a.layers.len() - 1);
    let seen = line.standing(at);
    let stands = seen.stands(at).unwrap_or(at);
    let s: State = a.state(i, stands);
    let id = |l: u16| a.layers[usize::from(l)].id.as_str();
    println!("{item}  {}", a.words().title(&a, i, stands));
    let here = a.layers[at].id.as_str();
    match seen {
        Seen::New => println!("new in {here}"),
        Seen::Changed => println!("changed in {here}"),
        Seen::Removed => println!("taken out in {here}; as it was before"),
        Seen::Earlier(_) => println!("in {here}, which leaves it as it was"),
        Seen::Later(l) => println!("not in {here}; as it comes in {}", id(l)),
        Seen::Gone(l) => println!("gone since {}; as it was before", id(l)),
        Seen::Never => return Err(format!("the world never has {item}").into()),
    }
    let said: Vec<&str> = line.said.iter().map(|l| id(*l)).collect();
    println!("said of in {}", said.join(", "));
    let root = a.world.parent().unwrap_or(Path::new("")).to_path_buf();
    let mut fields: Vec<_> = s.fields.iter().collect();
    fields.sort_by_key(|f| a.name(f.name));
    for f in fields {
        let from = if a.is_known(f.row) {
            "the world on file".to_owned()
        } else {
            let at = a.place_of(f.row);
            let file = at.file.strip_prefix(&root).unwrap_or(&at.file);
            format!("{}:{}", file.display(), at.line)
        };
        let next = line.next(f.name, stands).map(|n| {
            let v = n
                .value
                .map_or_else(|| "nothing".to_owned(), |v| short(&a, v, 60));
            format!(", until {}: {v}", id(n.layer))
        });
        println!(
            "  {} = {}\n      since {} ({from}){}",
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
    eprintln!("{} faults", number(all.len()));
    Ok(true)
}

// ---- changing ------------------------------------------------------------------------------------

/// `lyceum change add|check|write|make|answer`.
pub fn change(args: &Args) -> ExitCode {
    finish(match args.words.first().map(String::as_str) {
        Some("add") => add(args),
        Some("check") => check(args),
        Some("write") => write(args),
        Some("make") => make(args),
        Some("answer") => answer(args),
        _ => Err(No::Line(
            "change takes add, check, write, make or answer".to_owned(),
        )),
    })
}

/// The change in the file at `path`.
fn read(path: &str) -> Result<Change, No> {
    let at = |e: String| No::World(format!("{path}: {e}"));
    let bytes = parcel::bytes(Path::new(path)).map_err(at)?;
    Change::read(&bytes).map_err(at)
}

/// The file beside the piece of work `file` that ends in `what`.
fn beside(file: &Path, what: &str) -> PathBuf {
    let mut name = file.as_os_str().to_os_string();
    name.push(what);
    PathBuf::from(name)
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
            Err(format!("{file}: Lyceum has it open: close it there, or do it there").into())
        }
        _ => Ok(Some(lock)),
    }
}

/// Whether the world of `annals` says all that came of `c` by itself.
fn has(a: &Annals, c: &Change) -> bool {
    let (things, of) = c.landed(a);
    of > 0 && things == of
}

/// A change over the world of `annals`: what it does there, and what needs an answer first.
fn over(a: &Annals, c: &Change) -> Result<(Work, Vec<Moved>, Vec<Otherwise>), No> {
    if c.came.is_empty() {
        let (work, moved) = Work::of(a, &c.work)?;
        return Ok((work, moved, Vec::new()));
    }
    let o = c.over(a)?;
    Ok((o.work, o.moved, o.otherwise))
}

/// `change add`: the changes a plain text says, done after those of a piece of work.
fn add(args: &Args) -> Done {
    let [world, file, script] = words(args, "a world file, a piece of work and a text")?;
    flags(args, &["month"], &["dry-run"])?;
    let text = std::fs::read_to_string(script).map_err(|e| format!("{script}: {e}"))?;
    let _alone = hold(Path::new(file))?;
    let was = Path::new(file).exists().then(|| read(file)).transpose()?;
    let a = open(args, world)?;
    if was.as_ref().is_some_and(|c| has(&a, c)) {
        return Err(format!("{file}: the world has all of it already: begin another").into());
    }
    let at = args.value("month").map(|m| a.layer_called(m)).transpose()?;
    let mut work = match &was {
        Some(c) => {
            let (work, moved, _) = over(&a, c)?;
            if !moved.is_empty() {
                eprintln!(
                    "lyceum: {} of its values read otherwise now than when they were changed: change check says which",
                    number(moved.len())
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
    println!(
        "{:>7}  things in all are changed by the work",
        number(things)
    );
    if !args.switch("dry-run") {
        let mut c = was.unwrap_or_default();
        c.work = work.table();
        c.came.clear();
        replace(Path::new(file), c.text().as_bytes())?;
    }
    Ok(true)
}

/// `change check`: what a change does to the world, as Markdown; well when nothing in it needs an
/// answer.
fn check(args: &Args) -> Done {
    let [world, file] = words(args, "a world file and a change")?;
    flags(args, &[], &[])?;
    let c = read(file)?;
    let a = open(args, world)?;
    let (work, moved, otherwise) = over(&a, &c)?;
    let told = Told::of(&a, &work, &moved, &otherwise);
    print!("{}", told.markdown(&c.about));
    Ok(told.answered())
}

/// `change write`: a change put in the world's files. One that is there already isn't put there
/// again, though what it does could be done twice.
fn write(args: &Args) -> Done {
    let [world, file] = words(args, "a world file and a change")?;
    flags(args, &[], &["keep-mine", "dry-run"])?;
    let (path, dry) = (Path::new(file), args.switch("dry-run"));
    let _alone = hold(path)?;
    let note = beside(path, ".writing");
    if !dry {
        if let Some(Ended::Written(others)) = resume(&note)? {
            forget(&note);
            println!("{file}: writing it was stopped before; it is in the world's files now");
            for other in others {
                eprintln!(
                    "lyceum: all but what it says in {}, which someone has written since",
                    other.display()
                );
            }
            return Ok(true);
        }
    }
    let c = read(file)?;
    let a = open(args, world)?;
    if has(&a, &c) {
        println!("{file}: the world has all of it already: nothing is written");
        return Ok(true);
    }
    let (work, moved, otherwise) = over(&a, &c)?;
    let told = Told::of(&a, &work, &moved, &otherwise);
    if !told.answered() && !args.switch("keep-mine") {
        print!("{}", told.markdown(&c.about));
        eprintln!(
            "lyceum: nothing is written: some of it needs an answer; --keep-mine writes what the change says all the same"
        );
        return Ok(false);
    }
    let view = work.over(&a);
    let files = if dry {
        view.files()?
    } else {
        // A piece of work says what came of it from here on, by which it is known to be in.
        let was = std::fs::read(path).map_err(|e| format!("{file}: {e}"))?;
        if c.came.is_empty() {
            let made = Change::of(&a, &work, c.about.clone());
            replace(path, made.text().as_bytes())?;
        }
        match view.write(&note) {
            Ok(files) => {
                forget(&note);
                files
            }
            Err(why) => {
                replace(path, &was)?;
                return Err(why.to_string().into());
            }
        }
    };
    let root = a.root();
    let gone = files.values().filter(|t| t.is_none()).count();
    let said = if dry { "to write" } else { "written" };
    println!(
        "{} files {said}, {} of them taken away:",
        number(files.len()),
        number(gone)
    );
    for (folder, n) in lyceum_annals::save::folders(&files, root) {
        let folder = if folder.is_empty() { "." } else { &folder };
        println!("  {folder}: {}", number(n));
    }
    println!("\n{}", told.message(&c.about, None));
    Ok(true)
}

/// `change make`: a piece of work made into a file to send.
fn make(args: &Args) -> Done {
    let [world, file] = words(args, "a world file and a piece of work")?;
    flags(args, &["out", "title", "credit", "account"], &[])?;
    let out = args
        .path("out")
        .ok_or_else(|| No::Line("change make takes --out <file>".to_owned()))?;
    let c = read(file)?;
    let a = open(args, world)?;
    let (work, _) = Work::of(&a, &c.work)?;
    if work.received() > 0 {
        return Err(format!("{file}: it is someone else's change: write it, or answer it").into());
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
    if made.came.is_empty() {
        return Err(format!(
            "{file}: it changes nothing in this world, so there is nothing to send"
        )
        .into());
    }
    let bytes = if out.extension().is_some_and(|e| e == "toml") {
        made.text().into_bytes()
    } else {
        made.file()?
    };
    replace(&out, &bytes)?;
    println!("{}: {} changed", out.display(), number(made.came.len()));
    Ok(true)
}

/// `change answer`: what is taken, left and asked of a change somebody sent, made into a file to
/// send back; and the change with that done, as a piece of work.
fn answer(args: &Args) -> Done {
    let [world, file, said] = words(args, "a world file, a change and what is said of it")?;
    flags(args, &["out", "work", "text"], &[])?;
    let sent = read(file)?.as_sent();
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
    let a = open(args, world)?;
    let (theirs, ..) = over(&a, &sent)?;
    let mut work = match (&judged, &by_hand) {
        (Some(c), _) => Work::of(&a, &c.work)?.0,
        (None, said) => {
            let mut work = theirs.clone();
            work.receive();
            let verdicts = said.as_ref().map(Answer::verdicts).unwrap_or_default();
            if let Some((n, _)) = verdicts.iter().find(|v| v.0 >= work.received()) {
                return Err(at(format!("the change has no part {}", n + 1)));
            }
            work.judge(&a, &verdicts);
            work
        }
    };
    if work.received() != theirs.acts().len() {
        return Err(at("it isn't said of that change".to_owned()));
    }
    let text = args.value("text").map(str::to_owned);
    if let Some(text) = text.or(by_hand.map(|a| a.text)) {
        work.say_back(&text);
    }
    let (base, view) = (theirs.over(&a), work.over(&a));
    let (sum, words) = (Sum::of(&base, &theirs), a.words().with(&base));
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
    if let Some(out) = args.path("work") {
        let kept = Change {
            about: sent.about.clone(),
            work: work.table(),
            came: Vec::new(),
        };
        replace(&out, kept.text().as_bytes())?;
    }
    Ok(answer.counts().is_over())
}
