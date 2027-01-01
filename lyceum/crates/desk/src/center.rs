//! The middle of the window: pages in tabs, each with those it came from, and one box to ask the
//! world a question in.

use egui::{pos2, vec2, Align2, CornerRadius, Rect, Sense, Stroke, Ui, WidgetInfo, WidgetType};
use lyceum_annals::ItemId;
use lyceum_widgets::question::{Question, QuestionState};
use lyceum_widgets::theme::{self, Look, PAD, ROW};
use lyceum_widgets::Icon;

use crate::draw;
use crate::hands::Part;
use crate::offers::{made, of_question};
use crate::page::list::Listing;
use crate::page::{rule, Asked, Leaf, Many, Page, Stand};
use crate::panel::{Now, Wish};
use crate::pick::{choices, Pick};

/// How many pages a tab goes back.
const PAST: usize = 24;
/// How wide a tab is at most.
const TAB: f32 = 220.0;

/// The pages of the window.
#[derive(Debug)]
pub(crate) struct Center {
    tabs: Vec<Tab>,
    at: usize,
    typed: String,
    question: QuestionState,
}

/// A page, and those before and after it.
#[derive(Debug)]
struct Tab {
    past: Vec<View>,
    now: View,
    ahead: Vec<View>,
}

/// A page, and the thing that is looked at beside it.
#[derive(Debug)]
struct View {
    leaf: Leaf,
    thing: Option<ItemId>,
}

impl Tab {
    fn new(page: &Page, thing: Option<ItemId>) -> Self {
        let leaf = Leaf::new(page);
        Self {
            past: Vec::new(),
            now: View { leaf, thing },
            ahead: Vec::new(),
        }
    }
}

/// The room for the way to the examples.
const HOW: f32 = 24.0;

/// Something that can be asked, and what it finds.
#[derive(Debug, serde::Deserialize)]
struct Example {
    text: String,
    finds: String,
}

/// What can be asked, by examples: the chosen one is asked.
pub(crate) fn examples() -> Pick {
    #[derive(serde::Deserialize)]
    struct Asks {
        ask: Vec<Example>,
    }
    let all = toml::from_str::<Asks>(include_str!("asks.toml"));
    let all = all.map(|a| a.ask).unwrap_or_default();
    let words = all.iter().map(|e| (e.text.clone(), e.finds.clone()));
    Pick {
        asks: "Search syntax: select an example to try it",
        all: choices(words),
        then: Box::new(move |i| Wish::Open(Page::list(all[i].text.clone()))),
    }
}

impl Center {
    /// With a tab for each of `pages`, and the thing that is looked at beside it.
    pub fn new(pages: &[(Page, Option<ItemId>)]) -> Self {
        let mut tabs: Vec<Tab> = pages.iter().map(|(p, t)| Tab::new(p, *t)).collect();
        if tabs.is_empty() {
            tabs.push(Tab::new(&Page::Month, None));
        }
        Self {
            tabs,
            at: 0,
            typed: String::new(),
            question: QuestionState::default(),
        }
    }

    /// The pages of the tabs, and which is shown.
    pub fn pages(&self) -> (Vec<Page>, usize) {
        let pages = self.tabs.iter().map(|t| t.now.leaf.page());
        (pages.collect(), self.at)
    }

    /// Where a person is on each of them, of those that are kept.
    pub fn stands(&self) -> Vec<Option<Stand>> {
        let stand = |t: &Tab| match &t.now.leaf {
            Leaf::Look(l) => l.stand(),
            _ => None,
        };
        self.tabs.iter().map(stand).collect()
    }

    /// Has a person where they were on each of them.
    pub fn stand(&mut self, at: impl IntoIterator<Item = Option<Stand>>) {
        for (tab, at) in self.tabs.iter_mut().zip(at) {
            if let (Leaf::Look(l), Some(at)) = (&mut tab.now.leaf, at) {
                l.stands(at);
            }
        }
    }

    /// The things that are looked at beside them.
    pub fn things(&self) -> Vec<Option<ItemId>> {
        self.tabs.iter().map(|t| t.now.thing).collect()
    }

    /// The thing that is looked at beside the page that is shown.
    pub fn thing(&self) -> Option<ItemId> {
        self.tabs[self.at].now.thing
    }

    /// The list that is shown, if the page is one.
    pub fn list(&self) -> Option<&Listing> {
        match &self.tabs[self.at].now.leaf {
            Leaf::List(l) => Some(l),
            _ => None,
        }
    }

    /// Has it be this one.
    pub fn choose(&mut self, thing: Option<ItemId>) {
        self.tabs[self.at].now.thing = thing;
    }

    /// Looks at none any more that isn't `known`.
    pub fn forget(&mut self, known: impl Fn(ItemId) -> bool) {
        for t in &mut self.tabs {
            let views = t.past.iter_mut().chain(&mut t.ahead);
            for v in views.chain([&mut t.now]) {
                v.thing = v.thing.filter(|t| known(*t));
            }
        }
    }

    /// `item` was made on the page that is shown, `like` another: it is what is looked at, and a
    /// list has it where that one is, whatever it asks for.
    pub fn made(&mut self, item: ItemId, like: Option<ItemId>) {
        self.choose(Some(item));
        match self.leaf() {
            Leaf::List(l) => l.made(item, like),
            _ => self.ask_again(),
        }
    }

    /// The one that is shown.
    pub fn page(&self) -> Page {
        self.tabs[self.at].now.leaf.page()
    }

    pub fn leaf(&mut self) -> &mut Leaf {
        &mut self.tabs[self.at].now.leaf
    }

    /// Whether there is a page to go back to, and one to go ahead to.
    pub fn can(&self) -> (bool, bool) {
        let t = &self.tabs[self.at];
        (!t.past.is_empty(), !t.ahead.is_empty())
    }

    /// Shows `page` in the place of the one that is shown. The thing that is looked at stays, and
    /// a list begins with it.
    pub fn open(&mut self, page: &Page) {
        self.leave_for(page);
        if let (Some(thing), Leaf::List(l)) = (self.thing(), self.leaf()) {
            l.stand_on(thing);
        }
    }

    fn leave_for(&mut self, page: &Page) {
        let t = &mut self.tabs[self.at];
        if *page == Page::Month && t.now.leaf.page() == *page {
            // Beside what a month did stands what it was about.
            t.now.thing = None;
        }
        if let (Leaf::Inside(l), Page::Inside(of)) = (&mut t.now.leaf, page) {
            if l.is(of) {
                return l.go_to(of.entry);
            }
        }
        if t.now.leaf.page() == *page {
            return;
        }
        let new = View {
            leaf: Leaf::new(page),
            thing: t.now.thing.filter(|_| *page != Page::Month),
        };
        t.past.push(std::mem::replace(&mut t.now, new));
        if t.past.len() > PAST {
            t.past.remove(0);
        }
        t.ahead.clear();
    }

    /// Shows `page` in a tab of its own, beside which nothing is looked at yet.
    pub fn beside(&mut self, page: &Page) {
        self.tabs.insert(self.at + 1, Tab::new(page, None));
        self.at += 1;
    }

    pub fn back(&mut self) {
        let t = &mut self.tabs[self.at];
        if let Some(view) = t.past.pop() {
            t.ahead.push(std::mem::replace(&mut t.now, view));
        }
    }

    pub fn ahead(&mut self) {
        let t = &mut self.tabs[self.at];
        if let Some(view) = t.ahead.pop() {
            t.past.push(std::mem::replace(&mut t.now, view));
        }
    }

    pub fn tab(&mut self, by: isize) {
        let n = isize::try_from(self.tabs.len()).unwrap_or(1);
        let at = isize::try_from(self.at).unwrap_or(0);
        self.at = usize::try_from((at + by).rem_euclid(n)).unwrap_or(0);
    }

    /// Goes to the tab at `at`.
    pub fn go_to(&mut self, at: usize) {
        self.at = at.min(self.tabs.len() - 1);
    }

    pub fn close(&mut self, i: usize) {
        if self.tabs.len() > 1 && i < self.tabs.len() {
            self.tabs.remove(i);
            if self.at > i || self.at == self.tabs.len() {
                self.at -= 1;
            }
        }
    }

    pub fn close_this(&mut self) {
        self.close(self.at);
    }

    /// Shows what the page asks on the map when it is a list, and in a list when it is a map: the
    /// one it was seen in before, as it was, when that is the page beside it. The same thing is
    /// looked at.
    pub fn swap(&mut self) {
        let thing = self.thing();
        let page = match self.leaf().page() {
            Page::List(asked) => Page::Map(asked),
            Page::Map(asked) => Page::List(asked),
            _ => Page::Map(Asked::default()),
        };
        self.turn_to(&page);
        self.choose(thing);
        if let (Some(thing), Leaf::List(l)) = (thing, self.leaf()) {
            l.stand_on(thing);
        }
    }

    /// Shows `page`, which is one step back or ahead when it is there.
    fn turn_to(&mut self, page: &Page) {
        let t = &self.tabs[self.at];
        if t.past.last().is_some_and(|v| v.leaf.page() == *page) {
            self.back();
        } else if t.ahead.last().is_some_and(|v| v.leaf.page() == *page) {
            self.ahead();
        } else {
            self.open(page);
        }
    }

    /// Many things changed at once, about what the page shows: what its list or map asks for.
    pub fn many(&self, now: &Now<'_>) -> Page {
        Page::Rule(match &self.tabs[self.at].now.leaf {
            Leaf::List(l) => return l.many(now),
            Leaf::Map(m) => rule::about(now, &m.asked.text, m.asked.among.as_deref()),
            _ => Many::default(),
        })
    }

    /// Asks what the page shows again, of the world as it is by now.
    pub fn ask_again(&mut self) {
        match self.leaf() {
            Leaf::Month(p) => p.ask_again(),
            Leaf::List(p) => p.ask_again(),
            Leaf::Map(p) => p.ask_again(),
            Leaf::Wrong(p) => p.ask_again(),
            Leaf::Texture(p) => p.ask_again(),
            Leaf::Model(p) => p.ask_again(),
            Leaf::Icon(p) => p.ask_again(),
            Leaf::Shelf(p) => **p = <_>::default(),
            Leaf::Written(p) => **p = <_>::default(),
            Leaf::Game(_)
            | Leaf::Inside(_)
            | Leaf::Rule(_)
            | Leaf::Make(_)
            | Leaf::Recipe(_)
            | Leaf::Changes(_)
            | Leaf::Send(_)
            | Leaf::Review(_)
            | Leaf::Answer(_)
            | Leaf::Arrive(_)
            | Leaf::Own(_)
            | Leaf::Take(_)
            | Leaf::Play(_)
            | Leaf::Talk(_)
            | Leaf::Roll(_)
            | Leaf::Look(_)
            | Leaf::Borrow(_)
            | Leaf::Art(_)
            | Leaf::Life(_) => {}
        }
    }

    pub fn show(&mut self, ui: &mut Ui, now: &Now<'_>) {
        let look = Look::of(ui);
        let rect = ui.max_rect();
        let ground = CornerRadius::ZERO;
        ui.painter().rect_filled(rect, ground, look.panel);
        let (tabs, rest) = draw::cut(rect, 28.0);
        let (bar, page) = draw::cut(rest, 36.0);
        self.tabs(ui, tabs, now);
        self.bar(ui, bar, now);
        now.hands.whole(ui, page);
        let mut below = draw::area(ui, page);
        let id = self.tabs[self.at].past.len();
        below.push_id((self.at, id), |ui| self.leaf().show(ui, now));
    }

    fn tabs(&mut self, ui: &mut Ui, rect: Rect, now: &Now<'_>) {
        let look = Look::of(ui);
        let painter = ui.painter().clone();
        painter.rect_filled(rect, CornerRadius::ZERO, look.page);
        let plus = 26.0;
        #[allow(clippy::cast_precision_loss)] // a handful of tabs
        let wide = ((rect.width() - plus) / self.tabs.len() as f32).min(TAB);
        let (mut go, mut close) = (None, None);
        let mut x = rect.min.x;
        for (i, t) in self.tabs.iter().enumerate() {
            let place = Rect::from_min_size(pos2(x, rect.min.y + 2.0), vec2(wide - 2.0, 26.0));
            x += wide;
            let on = i == self.at;
            let title = t.now.leaf.title(now);
            let r = ui.interact(place, ui.id().with(("tab", i)), Sense::CLICK);
            r.widget_info(|| WidgetInfo::selected(WidgetType::SelectableLabel, true, on, &title));
            let round = CornerRadius {
                nw: theme::ROUND,
                ne: theme::ROUND,
                sw: 0,
                se: 0,
            };
            let ground = match (on, r.hovered()) {
                (true, _) => look.panel,
                (false, true) => look.hover,
                (false, false) => look.page,
            };
            painter.rect_filled(place, round, ground);
            let cross = Rect::from_center_size(
                pos2(place.max.x - 13.0, place.center().y),
                vec2(16.0, 16.0),
            );
            let room = Rect::from_min_max(
                pos2(place.min.x + PAD + 2.0, place.min.y),
                pos2(cross.min.x - 2.0, place.max.y),
            );
            let ink = if on { look.text } else { look.weak };
            let words =
                lyceum_widgets::one_line(&painter, &title, theme::text(), ink, room.width());
            let at = Align2::LEFT_CENTER.align_size_within_rect(words.size(), room);
            painter.galley(at.min, words, ink);
            if self.tabs.len() > 1 && (on || r.hovered() || r.contains_pointer()) {
                let c = ui.interact(cross, ui.id().with(("close", i)), Sense::CLICK);
                c.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, "Close Tab"));
                let ink = if c.hovered() { look.text } else { look.faint };
                Icon::Cross.paint(&painter, cross.center(), 10.0, ink);
                if c.clicked() {
                    close = Some(i);
                }
            }
            if r.clicked() {
                go = Some(i);
            }
            if r.middle_clicked() {
                close = Some(i);
            }
        }
        let place = Rect::from_min_size(pos2(x + 2.0, rect.min.y + 3.0), vec2(22.0, 22.0));
        let r = ui.interact(place, ui.id().with("new tab"), Sense::CLICK);
        r.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, "New Tab"));
        if r.hovered() {
            painter.rect_filled(place, CornerRadius::same(theme::ROUND), look.hover);
        }
        Icon::Plus.paint(&painter, place.center(), 11.0, look.weak);
        if r.clicked() {
            now.wish(Wish::Beside(Page::Month));
            now.wish(Wish::Find);
        }
        // A tab has no use for the keys: they are its page's.
        if let Some(i) = close {
            self.close(i);
            now.hands.go(Part::Page);
        } else if let Some(i) = go {
            self.at = i;
            now.hands.go(Part::Page);
        }
    }

    /// The two ways to look at what is asked, at the right end of `rect`: where they begin.
    fn ways(&mut self, ui: &mut Ui, rect: Rect, now: &Now<'_>) -> f32 {
        let left = rect.max.x - 96.0;
        let mut ui = draw::line(ui, Rect::from_min_max(pos2(left, rect.min.y), rect.max));
        ui.spacing_mut().item_spacing.x = 2.0;
        let page = self.leaf().page();
        let lists = matches!(page, Page::List(_));
        let list = draw::way(&mut ui, "List", lists);
        if list
            .on_hover_text("Show results in a list (Ctrl+M)")
            .clicked()
            && !lists
        {
            match page {
                Page::Map(_) => self.swap(),
                _ => self.open(&Page::list("")),
            }
            now.hands.go(Part::Page);
        }
        let maps = matches!(page, Page::Map(_));
        let map = draw::way(&mut ui, "Map", maps);
        if map
            .on_hover_text("Show results on the map (Ctrl+M)")
            .clicked()
            && !maps
        {
            self.swap();
            now.hands.go(Part::Page);
        }
        left
    }

    fn bar(&mut self, ui: &mut Ui, rect: Rect, now: &Now<'_>) {
        let mut inner = rect.shrink2(vec2(PAD, 4.0));
        inner.max.x = self.ways(ui, inner, now) - 6.0;
        let (rest, end) = inner.split_left_right_at_x(inner.max.x - HOW);
        let mut how = draw::line(ui, end);
        if draw::quiet_button(&mut how, "?", true)
            .on_hover_text("Search syntax help")
            .clicked()
        {
            now.wish(Wish::Pick(examples()));
        }
        inner = rest;
        inner.max.x -= 4.0;
        let mut ui = draw::line(ui, inner);
        ui.spacing_mut().item_spacing.x = 4.0;
        let (back, ahead) = self.can();
        for (icon, words, can, wish) in [
            (Icon::Left, "Back", back, Wish::Back),
            (Icon::Right, "Forward", ahead, Wish::Ahead),
        ] {
            let look = Look::of(&ui);
            let (r, press) = ui.allocate_exact_size(vec2(ROW + 4.0, ROW + 4.0), Sense::CLICK);
            press.widget_info(|| WidgetInfo::labeled(WidgetType::Button, can, words));
            if can && press.hovered() {
                ui.painter()
                    .rect_filled(r, CornerRadius::same(theme::ROUND), look.hover);
            }
            let ink = if can { look.text } else { look.faint };
            icon.paint(ui.painter(), r.center(), 12.0, ink);
            if can && press.clicked() {
                now.wish(wish);
            }
        }
        // What is typed asks at once: in the list that is there, or in one of its own.
        let tab = &mut self.tabs[self.at];
        let maps = matches!(tab.now.leaf, Leaf::Map(_));
        let text = match &mut tab.now.leaf {
            Leaf::List(l) => &mut l.asked.text,
            Leaf::Map(m) => &mut m.asked.text,
            _ => &mut self.typed,
        };
        let hint = "Search (click ? for help)";
        let offers = |text: &str, at: usize| of_question(now, text, at, maps);
        let asks = Question::new("find in the world")
            .hint(hint)
            .offers(&offers)
            .of(made(now));
        let answer = asks.show(&mut ui, text, &mut self.question);
        if now.hands.find(&answer.response) {
            self.question.begin_again();
        }
        match &mut tab.now.leaf {
            Leaf::List(l) => l.typing = answer.response.has_focus() && !answer.asked,
            Leaf::Map(m) if answer.asked => m.asked_for(),
            _ => {}
        }
        if answer.asked {
            // The page takes over where the typing ends.
            now.hands.go(Part::Page);
        }
        if !self.typed.is_empty() && !matches!(tab.now.leaf, Leaf::List(_) | Leaf::Map(_)) {
            let text = std::mem::take(&mut self.typed);
            self.leave_for(&Page::List(Asked { text, among: None }));
            ui.ctx().request_repaint();
        }
        let look = Look::of(&ui);
        let line = Stroke::new(1.0, look.line);
        ui.painter().hline(rect.x_range(), rect.max.y - 0.5, line);
    }
}
