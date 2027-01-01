//! What the middle of the window shows: a page, as a browser has them.

use std::path::PathBuf;
use std::sync::Arc;

use egui::Ui;
use lyceum_annals::brought::Place;
use lyceum_annals::ItemId;

use crate::art::Sort;
use crate::map::Map;
use crate::panel::Now;

pub(crate) mod answer;
pub(crate) mod arrive;
pub(crate) mod art;
pub(crate) mod borrow;
pub(crate) mod cast;
pub(crate) mod change;
pub(crate) mod changes;
mod dye;
pub(crate) mod finish;
pub(crate) mod game;
pub(crate) mod groups;
pub(crate) mod icon;
pub(crate) mod inside;
pub(crate) mod life;
pub(crate) mod line;
pub(crate) mod list;
pub(crate) mod look;
pub(crate) mod make;
pub(crate) mod model;
pub(crate) mod month;
pub(crate) mod nothing;
pub(crate) mod own;
pub(crate) mod play;
pub(crate) mod reading;
pub(crate) mod recipe;
pub(crate) mod records;
pub(crate) mod review;
pub(crate) mod roll;
pub(crate) mod rule;
pub(crate) mod send;
pub(crate) mod sets;
pub(crate) mod take;
pub(crate) mod talk;
pub(crate) mod texture;
mod tried;
pub(crate) mod wrong;

pub use game::Which as Rules;
pub use icon::{Colored, IconFor};
pub use look::Lay;
pub(crate) use look::Stand;
pub use make::Making;
pub use model::For;
pub use recipe::Recipe;
pub use rule::Many;

/// A page a person goes to.
#[derive(Clone, Debug, PartialEq)]
pub enum Page {
    /// What the month being worked in did, things that changed alike told as one.
    Month,
    /// The things a question is about.
    List(Asked),
    /// The rules of the game in the month being worked in.
    Game(Rules),
    /// The same things where they stand in the world.
    Map(Asked),
    /// What is in a list of one thing.
    Inside(Inside),
    /// All that ever happened to a thing.
    Life(Life),
    /// Many things changed at once.
    Rule(Many),
    /// A thing that is to be made.
    Make(Making),
    /// What is used on what, how likely it works, and what comes of it.
    Recipe(Recipe),
    /// The person's changes.
    Changes,
    /// The same, at the first of those that are so.
    ChangesThat(Are),
    /// The changes on their way to whoever keeps the world; those someone sent, on their way into it.
    Send,
    /// What was written into the world's files last.
    Written,
    /// The person's other pieces of work, and those that are over.
    Shelf,
    /// What someone sent, for the person who keeps the world to look through.
    Review,
    /// What whoever keeps the world answered to the person's changes.
    Answer,
    /// The files someone may have sent, to open one.
    Arrive,
    /// The person's own copy of an older release, to take their changes along from.
    Own,
    /// These files and folders that people share, to take what they say into the month.
    Take(Vec<PathBuf>),
    /// The month being worked in, to be played in the real game.
    Play,
    /// A talk with this character, tried without the game.
    Talk(ItemId),
    /// What this loot table gives, drawn without the game.
    Roll(ItemId),
    /// The look of this thing, to be changed, or a look of the world's own.
    Look(Looked),
    /// This thing, to get a look from another month.
    Borrow(ItemId),
    /// This picture, to be a texture of the world's own, laid here.
    Texture(Option<PathBuf>, Option<Box<Lay>>),
    /// This model, to be one of the world's own, for this.
    Model(Option<PathBuf>, Option<For>),
    /// This picture, to be an icon of the world's own, for this.
    Icon(Option<PathBuf>, Option<IconFor>),
    /// The world's own artwork of this sort.
    Art(Sort),
    /// What may be wrong in the month being worked in.
    Wrong,
}

/// What there may be to do about a person's changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Are {
    /// They need an answer.
    Open,
    /// They say no reason.
    Unsaid,
    /// They make something wrong.
    Wrong,
}

/// What a list or a map is asked for.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Asked {
    /// The question, as a person types it ([`lyceum_annals::ask`]).
    pub text: String,
    /// The things it is asked of, when that isn't the whole world.
    pub among: Option<Arc<Among>>,
}

impl Asked {
    /// These things.
    #[must_use]
    pub fn of(among: Among) -> Self {
        Self {
            text: String::new(),
            among: Some(Arc::new(among)),
        }
    }
}

/// A list inside a thing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Inside {
    pub item: ItemId,
    /// The field that has it, by its whole name.
    pub field: String,
    /// The entry to begin at, by its place.
    pub entry: Option<usize>,
}

/// Which look is changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Looked {
    /// That of this thing, whichever it has.
    Of(ItemId),
    /// The one with this name in this file of a pack.
    Own(Place, String),
}

/// What happened to a thing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Life {
    pub item: ItemId,
    /// The one field it is about, by its whole name; `None`, all of it.
    pub field: Option<String>,
}

/// Some things of a world, and what they are together.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Among {
    pub title: String,
    pub items: Vec<ItemId>,
    /// The fields they are shown for, by their whole names: a list shows these first.
    pub fields: Vec<String>,
    /// The thing they are to come with, when they are what it is without.
    pub come_with: Option<ItemId>,
}

impl Page {
    /// The things the question `text` is about.
    #[must_use]
    pub fn list(text: impl Into<String>) -> Self {
        Self::List(Asked {
            text: text.into(),
            among: None,
        })
    }

    /// These things.
    #[must_use]
    pub fn of(among: Among) -> Self {
        Self::List(Asked::of(among))
    }
}

/// A page with where a person stands in it: what going back comes back to.
#[derive(Debug)]
pub(crate) enum Leaf {
    Month(Box<month::Overview>),
    List(Box<list::Listing>),
    Game(Box<game::Game>),
    Map(Box<Map>),
    Inside(Box<inside::Whole>),
    Life(Box<life::Lived>),
    Rule(Box<rule::Ruling>),
    Make(Box<make::Maker>),
    Recipe(Box<recipe::Recipes>),
    Changes(Box<changes::Changes>),
    Send(Box<send::Sending>),
    Written(Box<send::Merged>),
    Shelf(Box<sets::Sets>),
    Review(Box<review::Review>),
    Answer(Box<answer::Answered>),
    Arrive(Box<arrive::Arriving>),
    Own(Box<own::Owned>),
    Take(Box<take::Taking>),
    Play(Box<play::Play>),
    Talk(Box<talk::Talking>),
    Roll(Box<roll::Rolling>),
    Look(Box<look::Looking>),
    Borrow(Box<borrow::Borrowing>),
    Texture(Box<texture::Importing>),
    Model(Box<model::Importing>),
    Icon(Box<icon::Importing>),
    Art(Box<art::Artworks>),
    Wrong(Box<wrong::Wrongs>),
}

impl Leaf {
    pub fn new(page: &Page) -> Self {
        match page {
            Page::Month => Self::Month(Box::default()),
            Page::List(asked) => Self::List(Box::new(list::Listing::new(asked.clone()))),
            Page::Game(which) => Self::Game(Box::new(game::Game::new(*which))),
            Page::Map(asked) => Self::Map(Box::new(Map::new(asked.clone()))),
            Page::Inside(of) => Self::Inside(Box::new(inside::Whole::new(of.clone()))),
            Page::Life(of) => Self::Life(Box::new(life::Lived::new(of.clone()))),
            Page::Rule(many) => Self::Rule(Box::new(rule::Ruling::new(many.clone()))),
            Page::Make(what) => Self::Make(Box::new(make::Maker::new(*what))),
            Page::Recipe(of) => Self::Recipe(Box::new(recipe::Recipes::new(*of))),
            Page::Changes => Self::Changes(Box::default()),
            Page::ChangesThat(are) => Self::Changes(Box::new(changes::Changes::at(*are))),
            Page::Send => Self::Send(Box::default()),
            Page::Written => Self::Written(Box::default()),
            Page::Shelf => Self::Shelf(Box::default()),
            Page::Review => Self::Review(Box::default()),
            Page::Answer => Self::Answer(Box::default()),
            Page::Arrive => Self::Arrive(Box::default()),
            Page::Own => Self::Own(Box::default()),
            Page::Take(files) => Self::Take(Box::new(take::Taking::new(files.clone()))),
            Page::Play => Self::Play(Box::default()),
            Page::Talk(of) => Self::Talk(Box::new(talk::Talking::new(*of))),
            Page::Roll(of) => Self::Roll(Box::new(roll::Rolling::new(*of))),
            Page::Look(of) => Self::Look(Box::new(look::Looking::new(of.clone()))),
            Page::Borrow(of) => Self::Borrow(Box::new(borrow::Borrowing::new(*of))),
            Page::Texture(file, lay) => {
                Self::Texture(Box::new(texture::Importing::new(file.clone(), lay.clone())))
            }
            Page::Model(file, what) => {
                Self::Model(Box::new(model::Importing::new(file.clone(), what.clone())))
            }
            Page::Icon(file, what) => {
                Self::Icon(Box::new(icon::Importing::new(file.clone(), what.clone())))
            }
            Page::Art(sort) => Self::Art(Box::new(art::Artworks::new(*sort))),
            Page::Wrong => Self::Wrong(Box::default()),
        }
    }

    /// The page it is.
    pub fn page(&self) -> Page {
        match self {
            Self::Month(_) => Page::Month,
            Self::List(l) => Page::List(l.asked.clone()),
            Self::Game(g) => Page::Game(g.which),
            Self::Map(m) => Page::Map(m.asked.clone()),
            Self::Inside(l) => Page::Inside(l.of.clone()),
            Self::Life(l) => Page::Life(l.of.clone()),
            Self::Rule(r) => Page::Rule(r.many.clone()),
            Self::Make(m) => Page::Make(m.making),
            Self::Recipe(r) => Page::Recipe(r.of),
            Self::Changes(_) => Page::Changes,
            Self::Send(_) => Page::Send,
            Self::Written(_) => Page::Written,
            Self::Shelf(_) => Page::Shelf,
            Self::Review(_) => Page::Review,
            Self::Answer(_) => Page::Answer,
            Self::Arrive(_) => Page::Arrive,
            Self::Own(_) => Page::Own,
            Self::Take(t) => Page::Take(t.files.clone()),
            Self::Play(_) => Page::Play,
            Self::Talk(t) => Page::Talk(t.of),
            Self::Roll(r) => Page::Roll(r.of),
            Self::Look(l) => Page::Look(l.of.clone()),
            Self::Borrow(b) => Page::Borrow(b.of),
            Self::Texture(t) => Page::Texture(t.file.clone(), t.lay.clone()),
            Self::Model(m) => Page::Model(m.file.clone(), m.what.clone()),
            Self::Icon(i) => Page::Icon(i.file.clone(), i.what.clone()),
            Self::Art(a) => Page::Art(a.sort),
            Self::Wrong(_) => Page::Wrong,
        }
    }

    /// What its tab says.
    pub fn title(&self, now: &Now<'_>) -> String {
        match self {
            Self::Month(_) => now.month(now.at).to_owned(),
            Self::List(l) => l.title(now),
            Self::Game(_) => "Era features / rules".to_owned(),
            Self::Map(m) => m.title(now),
            Self::Inside(l) => l.title(now),
            Self::Life(l) => l.title(now),
            Self::Rule(r) => r.title(),
            Self::Make(_) => "Create Content".to_owned(),
            Self::Recipe(r) => r.title(now),
            Self::Changes(_) if now.picture.theirs.is_some() => "All Changes".to_owned(),
            Self::Changes(_) => "Your Changes".to_owned(),
            Self::Send(_) if now.picture.theirs.is_some() => "Finish Review".to_owned(),
            Self::Send(_) => "Send for Review".to_owned(),
            Self::Written(_) => "Merged into World".to_owned(),
            Self::Shelf(_) => "All Change Sets".to_owned(),
            Self::Review(_) => "Review".to_owned(),
            Self::Answer(_) => "Review Results".to_owned(),
            Self::Arrive(_) => "Open Change File or Review".to_owned(),
            Self::Own(_) => "Import from Older Copy".to_owned(),
            Self::Take(_) => "Import Files".to_owned(),
            Self::Play(_) => "Play".to_owned(),
            Self::Talk(t) => t.title(now),
            Self::Roll(r) => r.title(now),
            Self::Look(l) => l.title(now),
            Self::Borrow(b) => b.title(now),
            Self::Texture(_) => "Import Texture".to_owned(),
            Self::Model(_) => "Import Model".to_owned(),
            Self::Icon(_) => "Import Icon".to_owned(),
            Self::Art(a) => a.sort.words().to_owned(),
            Self::Wrong(_) => "Possible Problems".to_owned(),
        }
    }

    pub fn show(&mut self, ui: &mut Ui, now: &Now<'_>) {
        match self {
            Self::Month(p) => p.show(ui, now),
            Self::List(p) => p.show(ui, now),
            Self::Game(p) => p.show(ui, now),
            Self::Map(p) => p.show(ui, now),
            Self::Inside(p) => p.show(ui, now),
            Self::Life(p) => p.show(ui, now),
            Self::Rule(p) => p.show(ui, now),
            Self::Make(p) => p.show(ui, now),
            Self::Recipe(p) => p.show(ui, now),
            Self::Changes(p) => p.show(ui, now),
            Self::Send(p) => p.show(ui, now),
            Self::Written(p) => send::written(ui, now, p),
            Self::Shelf(p) => p.show(ui, now),
            Self::Review(p) => p.show(ui, now),
            Self::Answer(p) => p.show(ui, now),
            Self::Arrive(p) => p.show(ui, now),
            Self::Own(p) => p.show(ui, now),
            Self::Take(p) => p.show(ui, now),
            Self::Play(p) => p.show(ui, now),
            Self::Talk(p) => p.show(ui, now),
            Self::Roll(p) => p.show(ui, now),
            Self::Look(p) => p.show(ui, now),
            Self::Borrow(p) => p.show(ui, now),
            Self::Texture(p) => p.show(ui, now),
            Self::Model(p) => p.show(ui, now),
            Self::Icon(p) => p.show(ui, now),
            Self::Art(p) => p.show(ui, now),
            Self::Wrong(p) => p.show(ui, now),
        }
    }
}
