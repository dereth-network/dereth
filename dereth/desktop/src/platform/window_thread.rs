//! The windows of several sessions in one program.
//!
//! A program can make one event loop, and every window belongs to the thread that runs it. So with
//! several sessions, each on a thread of its own, one thread does nothing but run the loop
//! ([`serve`](crate::platform::window_thread::serve)): a session asks it for a window, holds and
//! calls that window itself, and is handed its events. A window being dragged or resized then holds
//! up no session.

use std::collections::HashMap;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Mutex;

use winit::event_loop::{ActiveEventLoop, EventLoop, EventLoopProxy};

/// What a session hears of its window.
#[derive(Debug)]
pub enum Said {
    Window(winit::event::WindowEvent),
    /// The mouse's own movement.
    Motion((f64, f64)),
}

/// The windows open, by the sessions they report to.
#[derive(Debug, Default)]
pub struct Windows(HashMap<winit::window::WindowId, Sender<Said>>);

impl Windows {
    /// Report the events of `window` from now on.
    pub fn follow(&mut self, window: winit::window::WindowId) -> Receiver<Said> {
        let (to, from) = channel();
        self.0.insert(window, to);
        #[cfg(target_os = "macos")]
        super::front::window_opened();
        from
    }
}

/// Something done on the loop's thread for a session.
type Ask = Box<dyn FnOnce(&ActiveEventLoop, &mut Windows) + Send>;

static LOOP: Mutex<Option<EventLoopProxy<Ask>>> = Mutex::new(None);

fn proxy() -> Option<EventLoopProxy<Ask>> {
    LOOP.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone()
}

/// Whether this program's windows are made by [`serve`].
#[must_use]
pub fn serving() -> bool {
    proxy().is_some()
}

/// Do `what` on the loop's thread and answer what it came to; `None` when no loop runs.
pub fn ask<T: Send + 'static>(
    what: impl FnOnce(&ActiveEventLoop, &mut Windows) -> T + Send + 'static,
) -> Option<T> {
    let (to, from) = channel();
    let ask: Ask = Box::new(move |event_loop, windows| {
        let _ = to.send(what(event_loop, windows));
    });
    proxy()?.send_event(ask).ok()?;
    from.recv().ok()
}

/// Run the event loop on this thread, which must be the program's first, while `sessions` runs
/// on another.
///
/// # Errors
/// The window system's reason when there can be no loop.
pub fn serve(sessions: impl FnOnce() + Send + 'static) -> Result<(), String> {
    let mut builder = EventLoop::<Ask>::with_user_event();
    #[cfg(windows)]
    {
        use winit::platform::windows::EventLoopBuilderExtWindows;
        builder.with_dpi_aware(true);
    }
    #[cfg(target_os = "macos")]
    {
        use winit::platform::macos::{ActivationPolicy, EventLoopBuilderExtMacOS};
        // There is no window yet, so nothing to stand in the Dock for or to bring to the front.
        builder
            .with_activation_policy(ActivationPolicy::Accessory)
            .with_activate_ignoring_other_apps(false);
    }
    let event_loop = builder.build().map_err(|e| format!("event loop: {e}"))?;
    let set = |to| {
        *LOOP
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = to;
    };
    set(Some(event_loop.create_proxy()));
    let sessions = std::thread::Builder::new()
        .name("sessions".to_owned())
        .spawn(move || {
            sessions();
            ask(|event_loop, _| event_loop.exit());
        })
        .map_err(|e| format!("no thread for the sessions: {e}"))?;
    let ran = event_loop
        .run_app(&mut Windows::default())
        .map_err(|e| format!("event loop: {e}"));
    set(None);
    let _ = sessions.join();
    ran
}

impl winit::application::ApplicationHandler<Ask> for Windows {
    fn resumed(&mut self, _event_loop: &ActiveEventLoop) {}

    fn user_event(&mut self, event_loop: &ActiveEventLoop, ask: Ask) {
        ask(event_loop, self);
    }

    fn window_event(
        &mut self,
        _event_loop: &ActiveEventLoop,
        window: winit::window::WindowId,
        event: winit::event::WindowEvent,
    ) {
        let gone = matches!(event, winit::event::WindowEvent::Destroyed);
        if let Some(to) = self.0.get(&window) {
            let _ = to.send(Said::Window(event));
        }
        if gone {
            self.0.remove(&window);
            #[cfg(target_os = "macos")]
            super::front::stand_in_dock(!self.0.is_empty());
        }
    }

    fn device_event(
        &mut self,
        _event_loop: &ActiveEventLoop,
        _device: winit::event::DeviceId,
        event: winit::event::DeviceEvent,
    ) {
        if let winit::event::DeviceEvent::MouseMotion { delta } = event {
            for to in self.0.values() {
                let _ = to.send(Said::Motion(delta));
            }
        }
    }
}
