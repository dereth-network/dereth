//! The swap chain a window is presented through: when it is made again, and which chain a new one
//! replaces.
//!
//! The rules it keeps:
//!
//! * an acquire or a present that answers *out of date* means no image can be acquired from the
//!   chain again, so a new one is made before the next acquire (and an acquire made in that frame
//!   is tried once more on the new chain);
//! * one that answers *suboptimal* still shows its image, and the chain is made again before the
//!   next acquire, once: a chain made because the one before it was suboptimal, and which says so
//!   too, is kept until it answers otherwise, since some presentation engines never stop saying it;
//! * handing a chain over to be replaced retires it, whether or not the new one is made. A
//!   retired chain is never handed over again nor acquired from: when making its replacement
//!   fails it is destroyed, and the next frame makes one from nothing, and so on until one is made;
//! * a window with no extent (a minimized one) can have no chain made for it. Its frames are drawn
//!   and not presented, the chain held is kept, and the window counts as hidden until a frame
//!   presents again.
//!
//! A frame that changes nothing costs one check before its acquire. The book is generic over the
//! chain and the device that makes it, so the rules are tested without a device.

use crate::RenderError;

/// What acquiring an image answered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Acquired {
    /// An image to write and present. `suboptimal` when the chain no longer matches the surface
    /// exactly but can still be presented to.
    Image { index: u32, suboptimal: bool },
    /// No image: the chain no longer matches the surface and cannot be presented to.
    OutOfDate,
}

/// What presenting an image answered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Presented {
    /// The image was queued to be shown; `suboptimal` as for [`Acquired::Image`].
    Shown { suboptimal: bool },
    /// The chain no longer matches the surface.
    OutOfDate,
}

/// What the book asks of the device.
pub(super) trait ChainDevice {
    /// A swap chain.
    type Chain;

    /// Make a chain at the surface's extent, replacing `old` when there is one, which retires it
    /// whether or not the new one is made. `None` when the surface has no extent: then nothing is
    /// made and `old` is left as it was.
    ///
    /// # Errors
    /// The driver's failure.
    fn make(&mut self, old: Option<&Self::Chain>) -> Result<Option<Self::Chain>, RenderError>;

    /// Acquire the next image of `chain`.
    ///
    /// # Errors
    /// Any answer but an image or *out of date*.
    fn acquire(&mut self, chain: &Self::Chain) -> Result<Acquired, RenderError>;

    /// Destroy a chain no longer held, once the device has finished with its images.
    ///
    /// # Errors
    /// The driver's failure while waiting for the device.
    fn destroy(&mut self, chain: Self::Chain) -> Result<(), RenderError>;
}

/// Why the chain is to be made again, the stronger reason last.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Remake {
    /// It answered that it was suboptimal.
    Suboptimal,
    /// It cannot be acquired from (out of date, or none is held since a make failed), or it is to
    /// present in another mode, or at a new extent.
    Stale,
}

/// How a make came out.
#[derive(Debug)]
enum Made {
    /// A chain was made and is held.
    Chain,
    /// The surface has no extent; nothing was made.
    NoExtent,
    /// Making one failed. `first` when the make before it did not.
    Failed { error: RenderError, first: bool },
}

/// The chain held for a window, and what has to happen to it before the next acquire.
#[derive(Debug)]
pub(super) struct ChainBook<C> {
    /// Never a retired chain.
    held: Option<C>,
    /// Make the chain again before the next acquire.
    remake: Option<Remake>,
    /// The chain held was made because the one before it was suboptimal.
    made_for_suboptimal: bool,
    /// The last frame went unpresented because the window had no extent.
    hidden: bool,
    /// The last make failed.
    failing: bool,
}

impl<C> Default for ChainBook<C> {
    /// No chain yet: the first acquire makes one.
    fn default() -> Self {
        Self {
            held: None,
            remake: None,
            made_for_suboptimal: false,
            hidden: false,
            failing: false,
        }
    }
}

impl<C> ChainBook<C> {
    /// The chain held, when one is.
    pub(super) fn held(&self) -> Option<&C> {
        self.held.as_ref()
    }

    /// Give up the chain held, to be destroyed with the device.
    pub(super) fn take(&mut self) -> Option<C> {
        self.held.take()
    }

    /// Whether the last frame went unpresented because its window had no extent.
    pub(super) fn hidden(&self) -> bool {
        self.hidden
    }

    /// Make the chain again before the next acquire, as when it is to present in another mode.
    pub(super) fn remake_before_next_acquire(&mut self) {
        self.remake = Some(Remake::Stale);
    }

    /// Make the chain again now, at the surface's extent, as when the window has a new size.
    ///
    /// # Errors
    /// When the surface has no extent or no chain could be made; the next acquire then tries
    /// again.
    pub(super) fn remake_now<D: ChainDevice<Chain = C>>(
        &mut self,
        device: &mut D,
    ) -> Result<(), RenderError> {
        self.remake = Some(Remake::Stale);
        match self.make(device)? {
            Made::Chain => Ok(()),
            Made::NoExtent => Err(RenderError::Device(
                "the surface has a zero extent (minimized?)".into(),
            )),
            Made::Failed { error, .. } => Err(error),
        }
    }

    /// The image this frame presents to, making the chain again first where it has to be. `None`
    /// when the frame cannot be presented (the window has no extent, or no chain could be made);
    /// it is still drawn.
    ///
    /// # Errors
    /// A lost device, or any answer from the acquire but an image or *out of date*.
    pub(super) fn acquire<D: ChainDevice<Chain = C>>(
        &mut self,
        device: &mut D,
    ) -> Result<Option<u32>, RenderError> {
        // A chain made in this call that is out of date already is left for the next frame.
        for _ in 0..2 {
            if self.remake.is_some() || self.held.is_none() {
                match self.make(device)? {
                    Made::Chain => {}
                    Made::NoExtent => return Ok(None),
                    Made::Failed { error, first } => {
                        if first {
                            tracing::warn!(
                                target: "dereth::render",
                                "the swap chain could not be made again, and is tried again each frame: {error}"
                            );
                        }
                        return Ok(None);
                    }
                }
            }
            let Some(chain) = self.held.as_ref() else {
                return Ok(None);
            };
            match device.acquire(chain)? {
                Acquired::Image { index, suboptimal } => {
                    self.note_suboptimal(suboptimal);
                    return Ok(Some(index));
                }
                Acquired::OutOfDate => self.remake = Some(Remake::Stale),
            }
        }
        Ok(None)
    }

    /// What presenting the acquired image answered.
    pub(super) fn presented(&mut self, answer: Presented) {
        self.hidden = false;
        match answer {
            Presented::Shown { suboptimal } => self.note_suboptimal(suboptimal),
            Presented::OutOfDate => self.remake = Some(Remake::Stale),
        }
    }

    /// A chain that answered suboptimal is made again before the next acquire, unless it was
    /// itself made for that reason and has said nothing else since.
    fn note_suboptimal(&mut self, suboptimal: bool) {
        if !suboptimal {
            self.made_for_suboptimal = false;
        } else if !self.made_for_suboptimal {
            self.remake = self.remake.max(Some(Remake::Suboptimal));
        }
    }

    /// Make a chain, handing over the one held.
    fn make<D: ChainDevice<Chain = C>>(&mut self, device: &mut D) -> Result<Made, RenderError> {
        match device.make(self.held.as_ref()) {
            Ok(Some(new)) => {
                self.made_for_suboptimal = self.remake == Some(Remake::Suboptimal);
                self.remake = None;
                self.hidden = false;
                self.failing = false;
                if let Some(old) = self.held.replace(new) {
                    device.destroy(old)?;
                }
                Ok(Made::Chain)
            }
            Ok(None) => {
                self.remake = Some(Remake::Stale);
                self.hidden = true;
                Ok(Made::NoExtent)
            }
            Err(e @ RenderError::DeviceLost { .. }) => Err(e),
            Err(error) => {
                self.remake = Some(Remake::Stale);
                self.hidden = false;
                let first = !std::mem::replace(&mut self.failing, true);
                // The chain handed over is retired, made or not: it is destroyed rather than
                // handed over again, and the next make starts from nothing.
                if let Some(retired) = self.held.take() {
                    device.destroy(retired)?;
                }
                Ok(Made::Failed { error, first })
            }
        }
    }
}
