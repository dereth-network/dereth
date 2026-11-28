//! A pack's pictures as an open pack holds them ([`Picture`]): read from its packed file, or made
//! again from its folder's files, each time one is asked for. An open pack holds no picture's
//! texels, and whoever asks for one lets it go once it is drawn. A picture made from files handed
//! to [`super::ArtPack::open`] is held as it was made.

use std::sync::{Arc, Mutex, PoisonError};

use super::images::Image;

/// Where a picture is read or made from: of the pictures it gives, the one at a place, or why it
/// will not come.
pub(crate) type Source = Arc<dyn Fn(usize) -> Result<Image, String> + Send + Sync>;

/// A source of the pictures `make` makes together, each handed out once from one making before
/// they are made again: pictures made together are asked for one after another.
pub(crate) fn made_together(
    make: impl Fn() -> Result<Vec<Image>, String> + Send + Sync + 'static,
) -> Source {
    let kept: Mutex<Vec<Option<Image>>> = Mutex::new(Vec::new());
    Arc::new(move |i| {
        let mut kept = kept.lock().unwrap_or_else(PoisonError::into_inner);
        if kept.get(i).is_none_or(Option::is_none) {
            *kept = make()?.into_iter().map(Some).collect();
        }
        kept.get_mut(i)
            .and_then(Option::take)
            .ok_or_else(|| format!("no picture {i}"))
    })
}

/// One of a pack's pictures: held, or read when it is asked for.
#[derive(Clone)]
pub struct Picture {
    /// What it is read or made from, so two pictures from the same are known to be one.
    name: Arc<str>,
    /// Which of its source's pictures it is.
    index: usize,
    from: From,
}

#[derive(Clone)]
enum From {
    Held(Arc<Image>),
    Asked(Source),
}

impl Picture {
    /// A picture held as it was made.
    #[must_use]
    pub fn held(image: Image) -> Self {
        Self {
            name: Arc::from(""),
            index: 0,
            from: From::Held(Arc::new(image)),
        }
    }

    /// Picture `index` of what `source` gives, named `name`, read each time it is asked for.
    pub(crate) fn asked(name: &str, index: usize, source: Source) -> Self {
        Self {
            name: Arc::from(name),
            index,
            from: From::Asked(source),
        }
    }

    /// The picture: as it is held, or read or made now.
    ///
    /// # Errors
    /// Why it will not read or make.
    pub fn image(&self) -> Result<Image, String> {
        match &self.from {
            From::Held(image) => Ok(Image::clone(image)),
            From::Asked(source) => source(self.index).map_err(|e| format!("{}: {e}", self.name)),
        }
    }

    /// The picture, which must read: for a test.
    #[cfg(test)]
    pub(crate) fn im(&self) -> Image {
        self.image().expect("the picture reads")
    }

    /// Whether it is held, rather than read each time it is asked for.
    #[must_use]
    pub fn is_held(&self) -> bool {
        matches!(self.from, From::Held(_))
    }

    /// Whether `other` is the same picture: the same one held, or one read from the same place.
    #[must_use]
    pub fn same(&self, other: &Self) -> bool {
        match (&self.from, &other.from) {
            (From::Held(a), From::Held(b)) => Arc::ptr_eq(a, b) || a == b,
            (From::Asked(_), From::Asked(_)) => {
                self.name == other.name && self.index == other.index
            }
            _ => false,
        }
    }
}

impl std::fmt::Debug for Picture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.from {
            From::Held(image) => f
                .debug_struct("Picture")
                .field("width", &image.width)
                .field("height", &image.height)
                .field("format", &image.format)
                .finish_non_exhaustive(),
            From::Asked(_) => f
                .debug_struct("Picture")
                .field("name", &self.name)
                .field("index", &self.index)
                .finish_non_exhaustive(),
        }
    }
}

/// Two pictures are equal when they are the same one, or read as the same texels.
impl PartialEq for Picture {
    fn eq(&self, other: &Self) -> bool {
        self.same(other) || matches!((self.image(), other.image()), (Ok(a), Ok(b)) if a == b)
    }
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (experimental hi-fi art packs)
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn image(texel: u8) -> Image {
        Image {
            width: 1,
            height: 1,
            srgb: false,
            levels: vec![Arc::new(vec![texel; 4])],
            format: None,
        }
    }

    #[test]
    fn a_picture_read_when_asked_is_read_again_each_time_and_holds_nothing_between() {
        let reads = Arc::new(AtomicUsize::new(0));
        let counted = Arc::clone(&reads);
        let source: Source = Arc::new(move |i| {
            counted.fetch_add(1, Ordering::SeqCst);
            [image(1), image(2), image(3)]
                .into_iter()
                .nth(i)
                .ok_or_else(|| format!("no picture {i}"))
        });
        let second = Picture::asked("pack#ground:a", 1, Arc::clone(&source));
        assert!(!second.is_held());
        assert_eq!(reads.load(Ordering::SeqCst), 0, "nothing read until asked");
        assert_eq!(second.image().expect("reads"), image(2));
        assert_eq!(second.image().expect("reads"), image(2));
        assert_eq!(
            reads.load(Ordering::SeqCst),
            2,
            "read again when asked again"
        );
        // Pictures read from the same place are one; another of its pictures is not.
        assert!(second.same(&Picture::asked("pack#ground:a", 1, Arc::clone(&source))));
        assert!(!second.same(&Picture::asked("pack#ground:a", 2, Arc::clone(&source))));
        let past = Picture::asked("pack#ground:a", 3, source);
        assert!(past.image().is_err(), "a place its source does not fill");
        // Held, it is equal to a picture read as the same texels.
        let held = Picture::held(image(2));
        assert!(held.is_held());
        assert_eq!(held, second);
        assert!(!held.same(&second));
    }

    #[test]
    fn pictures_made_together_are_each_handed_out_once_from_one_making() {
        let makings = Arc::new(AtomicUsize::new(0));
        let counted = Arc::clone(&makings);
        let source = made_together(move || {
            counted.fetch_add(1, Ordering::SeqCst);
            Ok(vec![image(1), image(2), image(3)])
        });
        let [a, b, c] =
            [0, 1, 2].map(|i| Picture::asked("folder#ground:a", i, Arc::clone(&source)));
        assert_eq!(
            [a.image(), b.image(), c.image()].map(Result::unwrap),
            [image(1), image(2), image(3)]
        );
        assert_eq!(makings.load(Ordering::SeqCst), 1, "made once for the three");
        assert_eq!(b.image().expect("made again"), image(2));
        assert_eq!(makings.load(Ordering::SeqCst), 2, "asked again, made again");
    }
}
