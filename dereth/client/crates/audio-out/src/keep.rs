//! Keeping a stream open: one that is lost is dropped, and another is opened in its place as soon
//! as one will open.

use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::time::Duration;

enum Word {
    /// The stream of this number plays no more.
    Lost(u64),
    /// Time to try for another stream.
    Try,
    Stop,
}

/// How a stream says that it is lost.
pub struct Lost {
    stream: u64,
    to: Sender<Word>,
    told: bool,
}

impl Lost {
    /// The stream plays no more. A stream may say so many thousand times a second; only the first
    /// is passed on.
    pub fn tell(&mut self) {
        if !std::mem::replace(&mut self.told, true) {
            // Nobody listens once the output is closed.
            let _ = self.to.send(Word::Lost(self.stream));
        }
    }
}

/// A stream kept open until this is dropped.
pub struct Kept {
    to: Sender<Word>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Drop for Kept {
    fn drop(&mut self) {
        let _ = self.to.send(Word::Stop);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Open a stream with `open` and keep one open. After a loss there is a try every `pause`, and
/// `unheard` is told of each pause that went by with no stream.
///
/// # Errors
/// The first stream would not open.
pub fn keep<S: Send + 'static>(
    pause: Duration,
    mut open: impl FnMut(Lost) -> Result<S, String> + Send + 'static,
    mut unheard: impl FnMut(Duration) + Send + 'static,
) -> Result<Kept, String> {
    let (to, words) = channel();
    let lost = |stream, to: &Sender<Word>| Lost {
        stream,
        to: to.clone(),
        told: false,
    };
    let mut now = Some(open(lost(0, &to))?);
    let ours = to.clone();
    let run = move || {
        let (mut stream, mut refused) = (0, false);
        loop {
            match next(&words, now.is_none().then_some(pause)) {
                Word::Stop => return,
                Word::Lost(which) if which == stream => now = None,
                // Said by a stream that has been dropped since.
                Word::Lost(_) => {}
                Word::Try => {
                    unheard(pause);
                    stream += 1;
                    match open(lost(stream, &ours)) {
                        Ok(opened) => {
                            tracing::info!("sound is back");
                            (now, refused) = (Some(opened), false);
                        }
                        Err(e) => {
                            if !std::mem::replace(&mut refused, true) {
                                tracing::warn!("no sound, trying again until there is: {e}");
                            }
                        }
                    }
                }
            }
        }
    };
    let thread = std::thread::Builder::new()
        .name("sound-output".to_owned())
        .spawn(run)
        .map_err(|e| e.to_string())?;
    Ok(Kept {
        to,
        thread: Some(thread),
    })
}

/// The next word, or [`Word::Try`] once `pause` has gone by without one.
fn next(words: &Receiver<Word>, pause: Option<Duration>) -> Word {
    match pause {
        None => words.recv().unwrap_or(Word::Stop),
        Some(pause) => match words.recv_timeout(pause) {
            Ok(word) => word,
            Err(RecvTimeoutError::Timeout) => Word::Try,
            Err(RecvTimeoutError::Disconnected) => Word::Stop,
        },
    }
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (how the sound device is opened again; what is heard is the mixer's).
    use super::*;

    /// A stream that says when it is dropped.
    struct Stream(u32, Sender<String>);
    impl Drop for Stream {
        fn drop(&mut self) {
            let _ = self.1.send(format!("{} closed", self.0));
        }
    }

    /// The lost stream is closed before another is tried for, the tries go on until one opens,
    /// what the first stream still says changes nothing, and closing the output closes the stream.
    #[test]
    fn a_lost_stream_is_closed_and_tried_for_until_one_opens() {
        let (say, said) = channel();
        let (lend, lent) = channel();
        let (mut tries, log) = (0, say.clone());
        let open = move |lost: Lost| {
            tries += 1;
            let _ = lend.send(lost);
            if (2..4).contains(&tries) {
                let _ = log.send(format!("{tries} refused"));
                return Err("no device".to_owned());
            }
            let _ = log.send(format!("{tries} opened"));
            Ok(Stream(tries, log.clone()))
        };
        let kept = keep(Duration::ZERO, open, move |_| {
            let _ = say.send("unheard".to_owned());
        })
        .unwrap_or_else(|e| panic!("{e}"));
        let mut first = lent.recv().unwrap();
        first.tell();
        first.tell();
        let heard: Vec<String> = said.iter().take(8).collect();
        assert_eq!(
            heard,
            [
                "1 opened",
                "1 closed",
                "unheard",
                "2 refused",
                "unheard",
                "3 refused",
                "unheard",
                "4 opened"
            ]
        );
        first.told = false;
        first.tell();
        drop(kept);
        assert_eq!(said.iter().collect::<Vec<_>>(), ["4 closed"]);
    }

    /// With no stream to begin with there is nothing to keep, and the caller hears why.
    #[test]
    fn a_first_stream_that_will_not_open_is_an_error() {
        let refused = keep(Duration::ZERO, |_| Err::<(), _>("busy".to_owned()), |_| {});
        assert_eq!(refused.err().as_deref(), Some("busy"));
    }
}
