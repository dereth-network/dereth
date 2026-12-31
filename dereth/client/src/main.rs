//! The `dereth-client` entry point. Everything it calls lives in the library half of this crate,
//! so the integration tests in `tests/` can drive the same `App` the binary drives.
//!
//! `WinMain`'s steps 9 to 12: parse, initialize the client, run it, and clean up.
//! The library owns the application behavior; this binary only performs those startup steps.
//!
//! # The subsystem, and `--no-console`
//!
//! The retail entry point is `WinMain`, not `main`: the client is a **windowed** application and
//! Windows makes no console for one. Cargo's default is the console subsystem, and a
//! console-subsystem child of a windowed process gets a console *window* -- a black rectangle on
//! the screen beside the game.
//!
//! The attribute below fixes the subsystem to the one the original had, and [`dereth_console`]
//! gives back the one part of the console subsystem a developer wants: a run started from a
//! terminal borrows that terminal for its output. A run started from Explorer or the launcher has
//! no console to borrow and is shown none -- just the game's window. `--no-console` does not even
//! borrow one. A console is never created.
//!
//! One behaviour does change for a run started **by hand from a shell**: cmd and PowerShell do not
//! wait for a windows-subsystem process, so the prompt returns immediately and the client's output
//! arrives behind it. `cargo run`, and any launcher that waits on the process itself, are
//! unaffected.
#![windows_subsystem = "windows"]

use dereth_client::Dereth;
use dereth_client_runtime::config::Config;
use dereth_client_runtime::corestrings;
use dereth_desktop::crashlog;

mod input_live;
mod input_replay;

/// Lower the calling thread, one of the scene's background workers, below the frame's priority.
fn lower_background_thread() {
    let _ = dereth_priority::lower_this_thread();
}

fn main() -> std::process::ExitCode {
    dereth_console::share_heaps();
    // Before *everything*, including the crash log's own `START` record and the stderr line below:
    // `std` resolves the standard handles when it writes, so the console has to exist by the first
    // write or that write is lost. `--no-console` is read straight out of `argv` here rather than
    // taken off the parsed `Config`, because the parse comes later and reports its failures on the
    // stderr this call is what provides. See `dereth_client_runtime::config::no_console_in_argv`.
    let argv: Vec<String> = std::env::args().skip(1).collect();
    if dereth_client_runtime::config::no_console_in_argv(&argv) {
        // Nothing to do, and that is the whole feature: no console is borrowed, and the process's
        // streams stay as the windows subsystem left them.
    } else {
        let _ = dereth_console::attach();
    }
    // `--version` alone: what this build is, and nothing started, written or read.
    if argv == ["--version"] {
        print!("{}", dereth_client::version_text());
        return std::process::ExitCode::SUCCESS;
    }
    // `--sessions` and `--attach`: about the clients already running, and no client of its own.
    let settings = dereth_desktop::folders::default_settings_dir(
        <Dereth as dereth_desktop::Product>::SETTINGS_DIR_NAME,
    );
    let sessions = dereth_client::sessions::folder(settings.as_deref());
    if let Some(answer) = dereth_client::sessions::answer(&argv, sessions.as_deref()) {
        return match answer {
            Ok(said) => {
                println!("{said}");
                std::process::ExitCode::SUCCESS
            }
            Err(why) => {
                eprintln!("{why}");
                std::process::ExitCode::FAILURE
            }
        };
    }
    // Before anything else, so that a failure inside argument parsing is recorded too.
    crashlog::install::<Dereth>();
    // The scene's background work (the landscape's bakes) runs below the frame's priority.
    dereth_scene::workers::lower_background_with(lower_background_thread);
    match run() {
        Ok(()) => {
            crashlog::finished::<Dereth>(0, "ran to the end of main");
            // With NVIDIA's DLSS library started, the process ends here, everything of its own
            // closed: the library's goodbyes at a release build's exit end it with an access
            // violation.
            #[cfg(all(feature = "dlss", windows))]
            dereth_scene::world_scene::remaster_end_process(0);
            std::process::ExitCode::SUCCESS
        }
        Err(message) => {
            // The final error display is a modal dialog, after which the
            // process ends. Without a UI framework the honest equivalent is the same text on stderr
            // and a non-zero exit. It is the dialog's stand-in rather than a log line, and a parse
            // failure reaches it before the log is installed, so it is written directly.
            eprintln!("{}: {message}", corestrings::CAPTION_ERROR);
            crashlog::finished::<Dereth>(1, &format!("{}: {message}", corestrings::CAPTION_ERROR));
            std::process::ExitCode::FAILURE
        }
    }
}

/// `WinMain` steps 9 to 12: parse, initialize the client, run it, and clean up.
fn run() -> Result<(), String> {
    // parse the command line, make the settings folder and install the log.
    let mut argv: Vec<String> = std::env::args().skip(1).collect();
    if let [switch, file] = argv.as_slice() {
        if switch == "--together" {
            return run_together(std::path::Path::new(file));
        }
    }
    let replay = input_replay::Replay::load(&mut argv)?;
    let live = input_live::LiveInput::load(&mut argv)?;
    // `--detached`: start with no window, for one to be put on it later.
    let detached = argv.iter().any(|a| a == "--detached");
    argv.retain(|a| a != "--detached");
    // The log's writer is held to the end of the run, and drained when it goes.
    let (cfg, _log) = dereth_desktop::start::<Dereth>(&argv)?;
    let mut again = Again::default();
    let mut next = cfg.clone();
    let from = std::time::Instant::now();
    let mut end = run_with(cfg, replay, live, detached, None, None);
    let mut ran = from.elapsed();
    loop {
        let ended = how_ended(&end);
        match &ended {
            Ended::CutOff { character, .. } if !character.is_empty() => {
                next = entering_as(next, character);
            }
            // At the character screen nobody is there to pick one.
            _ if !next.enter_world => return end,
            _ => {}
        }
        if !again.start(&ended, ran, std::time::Instant::now()) {
            return end;
        }
        tracing::warn!("nobody watches the game and its connection is gone: it connects again");
        if again.wait(&next, dereth_desktop::platform::window::rest_closed) {
            return end;
        }
        let from = std::time::Instant::now();
        end = run_with(next.clone(), None, None, true, None, Some(&again));
        ran = from.elapsed();
    }
}

/// How the session of this thread ended that came to `end`. One that could not even begin found
/// no network, if it did before.
fn how_ended(end: &Result<(), String>) -> Ended {
    match end {
        Ok(()) => ENDED.take(),
        Err(_) => Ended::Unreached,
    }
}

/// `cfg` for a game that goes on with `character`, which the player may have picked by hand.
fn entering_as(mut cfg: Config, character: &str) -> Config {
    cfg.start_char = character.to_owned();
    cfg.create_char.clear();
    cfg.enter_world = true;
    cfg.hosted_entry = true;
    cfg.say.clear();
    cfg
}

/// A session's stack: it runs a whole client, which has the program's first thread otherwise.
const SESSION_STACK: usize = 16 << 20;

/// `--together <file>`: several sessions in this one program, each on a thread of its own and none
/// with a window until one is opened on it. Each line of the file is one session's command line, a
/// JSON array of its words, the first the folder its plugins keep their data in.
///
/// A session whose client fails starts again, alone: the others go on, and its window, if it had
/// one, closes with it.
fn run_together(file: &std::path::Path) -> Result<(), String> {
    let text = std::fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?;
    let mut sessions = Vec::new();
    let mut logs = Vec::new();
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        let mut words: Vec<String> =
            serde_json::from_str(line).map_err(|e| format!("{}: {e}", file.display()))?;
        let folder = std::path::PathBuf::from(words.remove(0));
        let (cfg, log) = dereth_desktop::start::<Dereth>(&words)?;
        logs.push(log);
        sessions.push((cfg, folder));
    }
    dereth_desktop::platform::window_thread::serve(move || keep_running(&sessions))
}

/// How long after its client failed a session starts again, and after each time the server turned
/// it away since: it keeps a character whose client went without a word for some two minutes.
const START_AGAIN: std::time::Duration = std::time::Duration::from_secs(15);
/// How long a failed session goes on trying that is turned away.
const TRY_FOR: std::time::Duration = std::time::Duration::from_secs(300);
/// How long one goes on that can't reach its server, or whose client fails each time.
const GIVE_UP: std::time::Duration = std::time::Duration::from_secs(3600);
/// A run that ends sooner than this after a failure was turned away.
const TURNED_AWAY: std::time::Duration = std::time::Duration::from_secs(12);

/// How a session came to its end.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
enum Ended {
    /// By itself: it was refused or sent away, or it never got as far as a connection.
    #[default]
    Itself,
    /// Its connection was lost while it had no window, so nobody was there to see it and to log
    /// `character` in again on `world`.
    CutOff { character: String, world: String },
    /// Its server could not be reached.
    Unreached,
    /// The player ended it.
    Asked,
}

std::thread_local! {
    /// How this thread's last session ended.
    static ENDED: std::cell::RefCell<Ended> = const { std::cell::RefCell::new(Ended::Itself) };
}

/// Whether a session that ended starts again.
#[derive(Debug, Clone, Default)]
struct Again {
    /// When its client failed or lost its connection, and has not been in the world since.
    failed: Option<std::time::Instant>,
    /// Who was last in the world, and which world that was.
    character: String,
    world: String,
}

impl Again {
    /// The line `cfg` for the game that goes on: with who was last in the world, where the player had
    /// picked another than the line names.
    fn entering(&self, cfg: Config) -> Config {
        let named = cfg.enter_world && cfg.start_char.eq_ignore_ascii_case(&self.character);
        if self.character.is_empty() || named {
            cfg
        } else {
            entering_as(cfg, &self.character)
        }
    }

    /// Wait until it is time to start `cfg`'s game again, on the list of sessions meanwhile and
    /// calling `rest`. Whether the player ended it there.
    fn wait(&self, cfg: &Config, rest: impl FnMut()) -> bool {
        let (account, server) = dereth_client::sessions::played_on(cfg);
        let waits = dereth_client::sessions::Session {
            character: self.who(cfg),
            world: self.world.clone(),
            account,
            server,
            ..Default::default()
        };
        dereth_client::sessions::wait(list().as_deref(), &waits, START_AGAIN, rest)
    }

    /// Who comes back with `cfg`.
    fn who(&self, cfg: &Config) -> String {
        if self.character.is_empty() {
            cfg.start_char.clone()
        } else {
            self.character.clone()
        }
    }

    /// It ended at `now` as `ended` says, after it `ran` so long.
    fn start(&mut self, ended: &Ended, ran: std::time::Duration, now: std::time::Instant) -> bool {
        match ended {
            Ended::Asked => false,
            Ended::CutOff { character, world } => {
                if !character.is_empty() {
                    self.failed = None;
                    self.character.clone_from(character);
                    self.world.clone_from(world);
                }
                self.goes_on(now)
            }
            // One that was never there may never be; one that was comes back.
            Ended::Unreached => self.failed.is_some() && self.goes_on(now),
            // Turned away: the server still has the character the last client left there.
            Ended::Itself => ran < TURNED_AWAY && self.failed.is_some_and(|at| now - at < TRY_FOR),
        }
    }

    /// The client itself failed at `now`, after it `ran` so long.
    fn crashed(&mut self, ran: std::time::Duration, now: std::time::Instant) -> bool {
        if ran > TRY_FOR {
            self.failed = None;
        }
        self.goes_on(now)
    }

    /// Whether it tries again at `now`, having failed: nobody sees that it does, so not for ever.
    fn goes_on(&mut self, now: std::time::Instant) -> bool {
        now - *self.failed.get_or_insert(now) < GIVE_UP
    }
}

/// Run every session on a thread of its own, a new one each time it starts, until all have ended.
fn keep_running(sessions: &[(Config, std::path::PathBuf)]) {
    let (to, ended) = std::sync::mpsc::channel();
    let start = |n: usize, again: Option<Again>| {
        let (cfg, folder) = sessions[n].clone();
        let to = to.clone();
        let name = cfg.account_name().to_owned();
        std::thread::Builder::new()
            .name(name.clone())
            .stack_size(SESSION_STACK)
            .spawn(move || {
                let cfg = match &again {
                    Some(again) => again.entering(cfg),
                    None => cfg,
                };
                if again.as_ref().is_some_and(|again| again.wait(&cfg, || {})) {
                    let _ = to.send((n, Ok(Ok(())), Ended::Asked, START_AGAIN));
                    return;
                }
                let from = std::time::Instant::now();
                let run = || run_with(cfg, None, None, true, Some(folder), again.as_ref());
                let end = std::panic::catch_unwind(std::panic::AssertUnwindSafe(run));
                let how = end.as_ref().map(how_ended).unwrap_or_default();
                let _ = to.send((n, end.map_err(|_| ()), how, from.elapsed()));
            })
            .map_err(|e| tracing::error!("no thread for {name}: {e}"))
            .is_ok()
    };
    let mut tries = vec![Again::default(); sessions.len()];
    let mut going = (0..sessions.len()).filter(|n| start(*n, None)).count();
    while going > 0 {
        let Ok((n, end, how, ran)) = ended.recv() else {
            return;
        };
        let name = sessions[n].0.account_name().to_owned();
        let now = std::time::Instant::now();
        let again = match &end {
            Err(()) => {
                tracing::error!("{name} failed and starts again");
                tries[n].crashed(ran, now)
            }
            Ok(_) => tries[n].start(&how, ran, now),
        };
        match end {
            Ok(_) if again => tracing::warn!("{name} ended ({how:?}) and connects again"),
            Ok(Ok(())) => tracing::info!("{name} has ended"),
            Ok(Err(why)) => tracing::error!("{name} has ended: {why}"),
            Err(()) => {}
        }
        if !(again && start(n, Some(tries[n].clone()))) {
            going -= 1;
        }
    }
}

/// A `StartupError` on its way to `main`'s stderr sentence, with its cause logged first.
///
/// `StartupError::Device`'s text is corestrings 127, which only reports a fatal Windows API issue.
/// The variant also carries the underlying failure for this log line, so a start-up that dies on,
/// say, a missing Vulkan loader says so instead of asking the player to reboot.
#[cfg(gpu)]
fn fatal(e: dereth_client_runtime::app::StartupError) -> String {
    if let Some(cause) = e.cause() {
        tracing::error!("{cause}");
    }
    e.to_string()
}

#[cfg(gpu)]
fn run_with(
    cfg: Config,
    replay: Option<input_replay::Replay>,
    live: Option<input_live::LiveInput>,
    detached: bool,
    plugin_data: Option<std::path::PathBuf>,
    again: Option<&Again>,
) -> Result<(), String> {
    let capture = cfg.capture.clone();
    let headless = cfg.headless;
    let minimize = cfg.minimize_on_enter && !headless;
    let linger = cfg.linger;
    let mut scene = cfg.scene_config();
    let want_world = cfg.world;
    let terrain_blending = cfg.terrain_blending;
    let cfg_connect = cfg.will_connect();
    let want_ui = cfg.ui;
    let cfg_ui_mode = cfg.ui_mode;
    let host = cfg.host.clone();
    let port = cfg.port;
    let account = cfg.account_name().to_owned();
    let plugins = cfg.plugins.then(|| dereth_client::plugins::DesktopPlugins {
        settings_dir: plugin_data.or_else(|| {
            dereth_desktop::folders::default_settings_dir(
                <dereth_client::Dereth as dereth_desktop::Product>::SETTINGS_DIR_NAME,
            )
        }),
        extra_dirs: cfg.plugin_dirs.clone(),
        offered_dirs: cfg.offered_plugin_dirs.clone(),
        bundled_dir: std::env::current_exe()
            .ok()
            .and_then(|exe| dereth_client::plugins::bundled_dir_for(&exe)),
        watch: cfg.plugin_dev,
        policy: cfg.plugin_policy.clone(),
        call_budget_ms: None,
    });

    let conformance = cfg.conformance.clone();
    let nav_published = cfg.nav_published.clone();
    let world_status = cfg.world_status.clone();
    // initialize the client application and its presentation.
    let mut app = if detached {
        let (w, h) = (cfg.width, cfg.height);
        let mut app = dereth_client::app::App::with_platform(
            cfg,
            Box::new(dereth_client_runtime::sim_present::SimPresentation::new(
                w, h,
            )),
            dereth_client_runtime::app::Platform::headless_live(w, h),
        )
        .map_err(fatal)?;
        app.rest_detached();
        app
    } else {
        dereth_client::app::App::new(cfg).map_err(fatal)?
    };
    // What the server publishes, fetched off the frame's thread: the document `--nav-published`
    // names, and those the world's status names.
    if nav_published.is_some() || world_status.is_some() {
        let inbox = std::sync::Arc::clone(&app.published);
        std::thread::spawn(move || {
            dereth_client::published::read(
                world_status.as_deref(),
                nav_published,
                dereth_client::plugins::fetched,
                |seconds| std::thread::sleep(std::time::Duration::from_secs_f64(seconds)),
                &inbox,
            );
        });
    }
    if detached {
        tracing::info!("no window: --attach opens one");
    } else {
        tracing::info!(
            "{} device, {}x{}",
            app.renderer_mut().adapter(),
            app.renderer_mut().size().0,
            app.renderer_mut().size().1
        );
    }
    // On a software rasteriser the compute shader runs on the CPU too, and far more slowly than
    // the CPU compositor it would replace (a minute against six seconds for one Extreme-distance
    // load on WARP). The two are bit-identical, so the CPU one is taken instead.
    if !detached && app.renderer_mut().software() && scene.gpu_terrain_merge {
        scene.gpu_terrain_merge = false;
        if terrain_blending == dereth_client_runtime::render_prefs::TerrainBlending::Gpu {
            tracing::info!(
                "TerrainBlending=gpu on a software device -- composing on the CPU, which is faster there and identical"
            );
        }
    }

    // Initialize the keymap, sound and UI. The keymap and sound come up whatever the switches
    // say, because the pump has somewhere to send a `MSG` and the device is the thing being
    // proved; the screens come up with `--ui`.
    app.start_shell().map_err(fatal)?;
    if detached {
        // With the sound the start has just opened.
        app.rest_detached();
    }
    // Started for the plugin conformance runner: no plugins of the client's own, each case's made
    // at the runner's request, which a thread of its own takes over the plugin connection.
    let mut fixture = None;
    if let Some(file) = &conformance {
        let (to_frame, from_runner) = std::sync::mpsc::channel();
        let file = file.clone();
        std::thread::Builder::new()
            .name("dereth-conformance".to_owned())
            .spawn(
                move || match dereth_client::conformance::serve(&file, &to_frame) {
                    Ok(()) => tracing::info!("conformance: the runner is done"),
                    Err(e) => tracing::warn!("conformance: the runner's connection failed: {e}"),
                },
            )
            .map_err(|e| format!("no thread for the conformance runner: {e}"))?;
        let sound = app.audio.as_ref().is_some_and(|a| a.has_device());
        fixture = Some(dereth_client::conformance::Conformance::new(
            from_runner,
            &plugins.clone().unwrap_or_default(),
            sound,
            cfg_connect,
        ));
    } else if let Some(plugins) = &plugins {
        plugins.install(&mut app);
    }

    if want_world && cfg_connect {
        // With a server the block to build the landscape around is the one the *server*
        // puts the player in, and nothing knows that until the player's `0xF745` arrives. So the
        // scene is deferred until world entry supplies a position and the landscape can load
        // landblocks. `--landblock` still chooses the scenery radius and the rest of the config.
        app.defer_static_scene(scene);
        tracing::info!("the landscape waits for the server to place the player");
    } else if want_world {
        // A missing region or landblock is fatal for the same reason a missing portal dat
        // is: there is nothing to draw and nothing else this build does.
        app.load_static_scene(scene).map_err(fatal)?;
        app.log_load_report(scene);
    } else {
        // The full-screen quad, kept reachable so its regression still runs.
        app.load_first_pixel_scene().map_err(fatal)?;
        tracing::info!(
            "surface 0x{:08X}",
            dereth_client_runtime::assets::FIRST_PIXEL_SURFACE
        );
    }

    if cfg_connect {
        // The connection step keeps the UI alive until the link reaches Connected; `App::run`
        // owns that frame loop. This branch therefore only reports which server was selected.
        tracing::info!("connecting to {host} as {account}");
        if let Some(reporter) = dereth_client::player_count::reporter(&host, port) {
            app.on_world_players(reporter);
        }
    }

    if let Some(m) = cfg_ui_mode {
        app.queue_ui_mode(dereth_ui::UiMode(m));
        tracing::info!("--ui-mode queues {m:#010X}");
    }

    // The one sound that proves the device path end to end: the UI button-press sound out of the UI
    // sound table, played centred on the listener. It is played before the loop rather than from a
    // button because a run without the UI has no buttons to press.
    app.play_startup_sound();

    // run the client frame loop. With `--linger`, a capture is of the world, a moment before the
    // run logs off.
    let mut captured = false;
    let frames = if let Some(mut fixture) = fixture {
        // The runner's cases, each request carried out at a frame, until the client is closed.
        app.state = dereth_client_runtime::app::AppState::Running;
        loop {
            fixture.frame(&mut app);
            if !app.frame() {
                break;
            }
        }
        app.state = dereth_client_runtime::app::AppState::ShuttingDown;
        app.frames_drawn()
    } else if let Some(mut replay) = replay {
        app.state = dereth_client_runtime::app::AppState::Running;
        let mut frame = 1;
        loop {
            replay.drain_frame(frame, |event| app.queue_window_event(event));
            if let Some(pad) = replay.drain_pad(frame) {
                app.set_scripted_pad(pad);
            }
            if !app.frame() {
                break;
            }
            frame += 1;
        }
        app.state = dereth_client_runtime::app::AppState::ShuttingDown;
        app.frames_drawn()
    } else if let Some(mut live) = live {
        app.state = dereth_client_runtime::app::AppState::Running;
        // When the last attach began, until its world is drawn whole; and whether a frame of it has
        // been.
        let mut attached: Option<(std::time::Instant, bool)> = None;
        loop {
            match live.next_step() {
                Some(input_live::Step::Event(event)) => app.queue_window_event(event),
                Some(input_live::Step::Capture(path)) => {
                    // A frame that was not drawn has no picture; the one held is an older frame's.
                    if app.detached() || !app.last_frame_drawn() {
                        tracing::warn!("--input-live capture: the last frame was not drawn");
                    } else if let Err(e) = app.renderer_mut().capture_png(&path) {
                        tracing::warn!("--input-live capture: {e}");
                    }
                }
                Some(input_live::Step::Detach) => {
                    let from = std::time::Instant::now();
                    app.detach();
                    tracing::info!("detached in {:.0} ms", from.elapsed().as_secs_f64() * 1e3);
                }
                Some(input_live::Step::Attach) => {
                    let from = std::time::Instant::now();
                    match app.attach() {
                        Ok(()) => {
                            tracing::info!(
                                "attached: a device in {:.0} ms",
                                from.elapsed().as_secs_f64() * 1e3
                            );
                            attached = Some((from, false));
                        }
                        Err(e) => tracing::error!("attaching: {e}"),
                    }
                }
                Some(input_live::Step::Quit) => break,
                None => {}
            }
            if !app.frame() {
                break;
            }
            if let Some((from, drawn)) = attached.filter(|_| app.last_frame_drawn()) {
                let pending = app
                    .present
                    .scene(app.world.as_ref())
                    .map(|s| (s.loading_near_viewer(), s.blocks_pending()));
                let ms = from.elapsed().as_secs_f64() * 1e3;
                if !drawn {
                    tracing::info!("attached: the first frame in {ms:.0} ms; {pending:?} to come");
                    attached = Some((from, true));
                }
                if pending == Some((false, 0)) {
                    tracing::info!("attached: the whole world in {ms:.0} ms");
                    attached = None;
                }
            }
        }
        app.state = dereth_client_runtime::app::AppState::ShuttingDown;
        app.frames_drawn()
    } else if let (Some(path), true) = (&capture, headless && linger > 0.0) {
        app.run_with_moment((linger - 0.5).max(0.0), |app| {
            match app.renderer_mut().capture_png(path) {
                Ok(()) => {
                    tracing::info!("wrote {} (in the world)", path.display());
                    captured = true;
                }
                Err(e) => tracing::warn!("capture in the world: {e}"),
            }
        })
    } else if minimize {
        app.run_with_moment(1.0, |app| app.window.minimize())
    } else {
        run_session(&mut app, again)
    };
    app.log_run_report(frames, cfg_connect, want_ui);
    // A run that ended on a lost graphics device has told the player; it exits with the reason,
    // so the crash report keeps it.
    let lost = app
        .device_lost()
        .map(dereth_client_runtime::device_lost::exit_message)
        // So does one that ended on a data record it could not save, read or write.
        .or_else(|| {
            app.ended_on_record()
                .map(|(ending, why)| ending.exit_message(why))
        });

    if let Some(path) = capture.filter(|_| !captured && lost.is_none()) {
        if !headless {
            tracing::warn!("--capture reads the offscreen target and needs --headless");
        }
        app.renderer_mut()
            .capture_png(&path)
            .map_err(|e| format!("capture: {e}"))?;
        tracing::info!("wrote {}", path.display());
    }

    // clean up the client, in the documented order; the log is printed rather
    // than dropped so a windowed run says what it tore down and in what order.
    dereth_client::plugins::flush(&mut app);
    let log = app.shutdown();
    for (step, outcome) in &log.0 {
        tracing::debug!("cleanup {step:?}: {outcome:?}");
    }
    lost.map_or(Ok(()), Err)
}

/// The folder with the list of the sessions, if this client is to be on it.
fn list() -> Option<std::path::PathBuf> {
    let settings = dereth_desktop::folders::default_settings_dir(
        <Dereth as dereth_desktop::Product>::SETTINGS_DIR_NAME,
    );
    dereth_client::sessions::folder(settings.as_deref())
}

/// The ordinary run: frame after frame until the client ends, its window closed and opened again as
/// the player asks, and its entry among the running sessions kept up to date.
#[cfg(gpu)]
fn run_session(app: &mut dereth_client::app::App, again: Option<&Again>) -> u64 {
    use dereth_client::sessions::{played_on, Ask, Entry, Session};
    use dereth_client_contract::UiRequest;

    let (account, server) = played_on(&app.cfg);
    // Who is to enter the world, and which world that is as far as it is known, until somebody is in
    // it.
    let enters = match again {
        Some(again) => (again.who(&app.cfg), again.world.clone()),
        None if app.cfg.enter_world => (app.cfg.start_char.clone(), String::new()),
        None => Default::default(),
    };
    let mut comes_back = again.is_some();
    let mut entry = list().and_then(|dir| {
        Entry::open(&dir)
            .map_err(|e| tracing::warn!("this session can't be listed: {e}"))
            .ok()
    });
    // A game on no list could never be found again once its window is gone.
    dereth_client_contract::options::detach::offer(entry.is_some());
    app.state = dereth_client_runtime::app::AppState::Running;
    // When the memory a closed window let go of is handed back: soon after, and again once what the
    // workers held has gone too.
    let mut hand_back: Vec<std::time::Instant> = Vec::new();
    // The lines of `--say` are typed into the interface. A session can be without one at any
    // moment, so its lines are said here, a while after its character is in the world and then
    // one every two seconds, whether it has a window or not.
    let mut to_say: Vec<String> = if app.detached() || !app.cfg.scripted_run_ends() {
        std::mem::take(&mut app.cfg.say)
    } else {
        Vec::new()
    };
    to_say.reverse();
    let mut say_at: Option<std::time::Instant> = None;
    let mut told_to_quit = false;
    // Who was in the world while there was a connection, and in which.
    let mut played = (String::new(), String::new());
    let mut round = || {
        if hand_back
            .last()
            .is_some_and(|at| std::time::Instant::now() > *at)
        {
            hand_back.pop();
            let mb = |(used, held): (usize, usize)| (used >> 20, held >> 20);
            let before = mb(dereth_console::heap_use());
            let from = std::time::Instant::now();
            dereth_console::give_back_unused_memory();
            let ms = from.elapsed().as_secs_f64() * 1e3;
            let after = mb(dereth_console::heap_use());
            tracing::debug!("rested: (used, held) {before:?} MB, then {after:?} MB, in {ms:.0} ms");
        }
        let asked = entry.as_mut().and_then(Entry::asked);
        if let Some(text) = entry.as_mut().and_then(Entry::say) {
            app.submit_requests(vec![UiRequest::ChatLine { text, window: 0 }]);
        }
        let typed = app.interaction.take_detach_request() && entry.is_some();
        if typed || asked == Some(Ask::Detach) {
            let from = std::time::Instant::now();
            app.detach();
            tracing::info!("detached in {:.0} ms", from.elapsed().as_secs_f64() * 1e3);
            let now = std::time::Instant::now();
            hand_back = [12, 5, 2]
                .map(|s| now + std::time::Duration::from_secs(s))
                .to_vec();
        }
        if matches!(asked, Some(Ask::Attach | Ask::Watch)) && app.detached() {
            let from = std::time::Instant::now();
            match app.attach() {
                Ok(()) => {
                    app.bring_window_to_front();
                    tracing::info!("attached in {:.0} ms", from.elapsed().as_secs_f64() * 1e3)
                }
                Err(e) => tracing::error!("attaching: {e}"),
            }
        }
        match asked {
            Some(Ask::Watch) if !app.detached() => app.watch(true),
            Some(Ask::Attach | Ask::Quit) if app.watching() => app.watch(false),
            Some(Ask::Front) => app.bring_window_to_front(),
            _ => {}
        }
        if asked == Some(Ask::Quit) {
            told_to_quit = true;
            // As the window's own close button asks.
            app.queue_window_event(dereth_input::host::HostEvent::CloseRequested);
        }
        if app.detached() {
            // The thread that had the window still answers the window system.
            dereth_desktop::platform::window::rest_closed();
        }
        if !app.frame() {
            return false;
        }
        let (character, world) = app.session_names();
        if app.disconnected().is_none() {
            played = (character.clone(), world.clone());
        }
        if app.detached() && app.disconnected().is_some() {
            // The screen that says so has nobody to read it.
            return false;
        }
        if !to_say.is_empty() && !character.is_empty() {
            let now = std::time::Instant::now();
            let at = *say_at.get_or_insert(now + std::time::Duration::from_secs(9));
            if now >= at {
                say_at = Some(now + std::time::Duration::from_secs(2));
                if let Some(text) = to_say.pop() {
                    app.submit_requests(vec![UiRequest::ChatLine { text, window: 0 }]);
                }
            }
        }
        // Once the server answers there is something to see, the character screen at least.
        comes_back &= character.is_empty() && world.is_empty();
        if let Some(entry) = &mut entry {
            let known = |now: String, or: &String| if now.is_empty() { or.clone() } else { now };
            entry.tell(Session {
                character: known(character, &enters.0),
                world: known(world, &enters.1),
                reconnecting: comes_back,
                account: account.clone(),
                server: server.clone(),
                detached: app.detached(),
                watching: app.watching() && !app.detached(),
                now: app.session_now(),
                ..Session::default()
            });
            let chat = &app.hud.latest_chat;
            entry.tell_chat(chat.count(), chat.iter());
        }
        true
    };
    while dereth_desktop::platform::front::round(&mut round) {}
    // A window had its player there: nothing ends in one that the player doesn't know of.
    let ended = match app.disconnected() {
        _ if told_to_quit || !app.detached() => Ended::Asked,
        Some(true) => Ended::CutOff {
            character: played.0,
            world: played.1,
        },
        None if app.unanswered() => Ended::Unreached,
        _ => Ended::Itself,
    };
    ENDED.set(ended);
    app.state = dereth_client_runtime::app::AppState::ShuttingDown;
    app.frames_drawn()
}

#[cfg(not(gpu))]
fn run_with(
    _cfg: Config,
    _replay: Option<input_replay::Replay>,
    _live: Option<input_live::LiveInput>,
    _detached: bool,
    _plugin_data: Option<std::path::PathBuf>,
    _again: Option<&Again>,
) -> Result<(), String> {
    Err(
        "dereth-client needs a graphics backend: build with --features vulkan, d3d12 or wgpu"
            .into(),
    )
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (when a game nobody watches starts again; the connection itself is live).
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn a_game_cut_off_tries_until_it_is_let_in_and_one_its_player_ended_does_not() {
        let from = Instant::now();
        let at = |s| from + Duration::from_secs(s);
        let (long, short) = (Duration::from_secs(600), Duration::from_secs(3));
        let cut_off = Ended::CutOff {
            character: "Ann".to_owned(),
            world: "Test".to_owned(),
        };
        let mut again = Again::default();
        assert!(!again.start(&Ended::Itself, short, at(0)), "never got in");
        assert!(again.start(&cut_off, long, at(0)));
        assert!(again.start(&Ended::Itself, short, at(20)), "turned away");
        assert!(!again.start(&Ended::Asked, short, at(40)));
        assert!(!again.start(&Ended::Itself, long, at(60)), "was let in");
        assert!(!again.start(&Ended::Itself, short, at(301)), "long enough");
        // The server is away: it is tried for an hour, and as long again once it was reached.
        assert!(!Again::default().start(&Ended::Unreached, long, at(0)));
        assert!(again.start(&Ended::Unreached, long, at(3000)));
        assert!(!again.start(&Ended::Unreached, long, at(3600)));
        assert!(again.start(&cut_off, long, at(4000)));
        assert!(again.start(&Ended::Unreached, long, at(7000)));
        // So is a client that fails.
        assert!(!again.crashed(short, at(7600)));
        assert!(again.crashed(long, at(9000)));
        // The list goes on naming who was playing.
        assert_eq!(
            (again.character.as_str(), again.world.as_str()),
            ("Ann", "Test")
        );
    }

    #[test]
    fn a_game_goes_on_with_the_character_that_was_playing() {
        let cfg = Config {
            start_char: "Bo".to_owned(),
            say: vec!["/tell someone hello".to_owned()],
            ..Config::default()
        };
        let cfg = entering_as(cfg, "Ann");
        assert_eq!(cfg.start_char, "Ann");
        assert!(cfg.enter_world && !cfg.scripted_run_ends() && cfg.say.is_empty());

        // One of several goes on as its line says, or as whoever was picked in its window since.
        let line = |enter_world| Config {
            start_char: "Bo".to_owned(),
            enter_world,
            say: vec!["/tell someone hello".to_owned()],
            ..Config::default()
        };
        let last = |character: &str| Again {
            character: character.to_owned(),
            ..Again::default()
        };
        assert_eq!(last("").entering(line(true)).say.len(), 1);
        assert_eq!(last("Bo").entering(line(true)).say.len(), 1);
        for (who, enter_world) in [("Ann", true), ("Ann", false), ("Bo", false)] {
            let cfg = last(who).entering(line(enter_world));
            assert_eq!((cfg.start_char.as_str(), cfg.enter_world), (who, true));
            assert_eq!(last(who).who(&line(enter_world)), who);
        }
        assert_eq!(last("").who(&line(true)), "Bo");
    }
}
