//! Files and folders a person chooses in the system's own dialog.
//!
//! It is asked for while a frame is laid out ([`ask`]), goes on beside the window, and what was
//! chosen is there for whoever asked in a later frame ([`chosen`]). One dialog is open at a time.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use egui::{Context, Id};

/// What a person is to choose.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Browse {
    /// What the dialog is called.
    pub title: String,
    /// What the files are, and how their names end, without the dot. Without an end, any file.
    pub kind: String,
    pub ends: Vec<String>,
    /// More than one may be chosen.
    pub many: bool,
    /// A folder, not files.
    pub folder: bool,
}

/// What is asked for and what was chosen, kept with the interface.
#[derive(Clone, Default)]
struct Kept(Arc<Mutex<State>>);

#[derive(Default)]
struct State {
    asked: Option<(Id, Browse)>,
    /// A dialog is open.
    open: bool,
    chosen: Option<(Id, Vec<PathBuf>)>,
}

/// What a dialog answers with: what was chosen, or nothing.
pub(crate) type Answer = Box<dyn FnOnce(Vec<PathBuf>) + Send>;

fn with<T>(ctx: &Context, then: impl FnOnce(&mut State) -> T) -> T {
    let kept = ctx.data_mut(|d| d.get_temp_mut_or_default::<Kept>(Id::NULL).clone());
    let mut state = kept.0.lock().unwrap_or_else(PoisonError::into_inner);
    then(&mut state)
}

/// Opens the dialog after this frame, unless one is open. `id` is who asks.
pub fn ask(ctx: &Context, id: Id, what: Browse) {
    with(ctx, |s| {
        if !s.open {
            s.asked = Some((id, what));
        }
    });
}

/// What was chosen for `id`, once. Nothing until then, and when the person chose nothing.
pub fn chosen(ctx: &Context, id: Id) -> Option<Vec<PathBuf>> {
    with(ctx, |s| {
        s.chosen.take_if(|c| c.0 == id).map(|(_, paths)| paths)
    })
}

/// What was asked for in this frame, and what is done with what comes of it.
pub(crate) fn asked(ctx: &Context) -> Option<(Browse, Answer)> {
    let (id, what) = with(ctx, |s| {
        let asked = s.asked.take()?;
        (s.open, s.chosen) = (true, None);
        Some(asked)
    })?;
    let ctx = ctx.clone();
    let answer = move |paths: Vec<PathBuf>| {
        with(&ctx, |s| {
            s.open = false;
            s.chosen = (!paths.is_empty()).then_some((id, paths));
        });
        ctx.request_repaint();
    };
    Some((what, Box::new(answer)))
}

/// Opens the system's dialog over `window`. It is opened by the thread the window belongs to, as
/// one system wants it, and waited for by another.
pub(crate) fn open(window: &winit::window::Window, what: Browse, answer: Answer) {
    use std::future::Future;
    use std::pin::Pin;

    let mut dialog = rfd::AsyncFileDialog::new()
        .set_title(&what.title)
        .set_parent(window);
    if !what.ends.is_empty() {
        dialog = dialog.add_filter(&what.kind, &what.ends);
    }
    type Paths = Pin<Box<dyn Future<Output = Vec<PathBuf>> + Send>>;
    let one = |f: Option<rfd::FileHandle>| f.map(|f| f.path().to_owned()).into_iter().collect();
    let paths: Paths = match (what.folder, what.many) {
        (true, _) => {
            let asked = dialog.pick_folder();
            Box::pin(async move { one(asked.await) })
        }
        (false, false) => {
            let asked = dialog.pick_file();
            Box::pin(async move { one(asked.await) })
        }
        (false, true) => {
            let asked = dialog.pick_files();
            Box::pin(async move {
                let all = asked.await.unwrap_or_default();
                all.iter().map(|f| f.path().to_owned()).collect()
            })
        }
    };
    let waits = move || answer(pollster::block_on(paths));
    let named = std::thread::Builder::new().name("file dialog".into());
    if let Err(e) = named.spawn(waits) {
        tracing::warn!(%e, "nothing waits for the file dialog");
    }
}
