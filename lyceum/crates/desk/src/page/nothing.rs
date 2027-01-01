//! What is said of a question that finds nothing: which part of it leaves nothing, and what near
//! it finds some, to go on with.

use std::sync::Arc;

use egui::{vec2, CornerRadius, Rect, Sense, Stroke, StrokeKind, Ui, WidgetInfo, WidgetType};
use lyceum_annals::ask::{Ask, Is, When};
use lyceum_annals::nothing::{How, Near, Nothing};
use lyceum_annals::tell::{count, number};
use lyceum_annals::Schema;
use lyceum_widgets::list::{Entry, List, ListState};
use lyceum_widgets::theme::{self, Look, PAD, ROUND};

use super::{Among, Asked};
use crate::draw;
use crate::job::Slot;
use crate::panel::Now;

/// How wide it is at most.
const WIDE: f32 = 560.0;

/// What is asked, of what, when, and of which picture, by its number.
#[derive(Clone, Debug, PartialEq)]
struct Key {
    text: String,
    among: Option<Arc<Among>>,
    at: usize,
    of: u64,
}

/// The help a page has for a question that finds nothing.
#[derive(Debug, Default)]
pub(crate) struct Help {
    told: Slot<Key, Nothing>,
    list: ListState,
}

impl Help {
    /// Says at the top of `rect` what there is to say of `asked`, and answers with the question
    /// the person goes on with.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        rect: Rect,
        now: &Now<'_>,
        asked: &Asked,
    ) -> Option<String> {
        let key = Key {
            text: asked.text.clone(),
            among: asked.among.clone(),
            at: now.at,
            of: now.picture.revision,
        };
        let (picture, k) = (Arc::clone(now.picture), key.clone());
        let job = move || {
            let among = k.among.as_ref().map(|a| &a.items[..]);
            Nothing::of(&k.text, &picture.view(), k.at, among)
        };
        if self.told.want(now.jobs, &key, job) {
            self.list = ListState::default();
        }
        let told = self.told.get().filter(|_| self.told.has(&key));
        if told.is_none() && !self.told.is_broken(&key) {
            now.hands.first_comes();
        }
        let near = told.map_or(&[][..], |t| &t.near);
        let list = List::new("near", near.len());

        // As large as what is said.
        let look = Look::of(ui);
        let wide = WIDE.min(rect.width());
        let why = why(told, now);
        let font = theme::bold();
        let said = (ui.painter()).layout(why.clone(), font, look.text, wide - 4.0 * PAD);
        let head = said.size().y + 2.0 * PAD;
        let rest = if near.is_empty() {
            0.0
        } else {
            list.height() + PAD
        };
        let card = Rect::from_min_size(rect.min, vec2(wide, head + rest));
        let round = CornerRadius::same(ROUND);
        let edge = Stroke::new(1.0, look.edge);
        ui.painter()
            .rect(card, round, look.paper, edge, StrokeKind::Inside);
        let r = ui.interact(card, ui.id().with("nothing"), Sense::CLICK | Sense::DRAG);
        r.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, &why));
        let at = card.min + vec2(2.0 * PAD, PAD);
        ui.painter().galley(at, said, look.text);
        if near.is_empty() {
            return None;
        }
        let (_, below) = draw::cut(card, head);
        let below = below.with_max_y(below.max.y - PAD);
        let mut below = draw::area(ui, below.shrink2(vec2(PAD, 0.0)));
        let answer = list.show(&mut below, &mut self.list, |row| {
            Entry::new(&*near[row].text).note(gloss(&near[row], now))
        });
        now.hands.first(answer.response.id);
        let pressed = answer.response.clicked().then(|| self.list.cursor());
        let to = answer.opened.or(pressed)?;
        near.get(to).map(|n| n.text.clone())
    }
}

/// Why there is nothing, once that is known.
fn why(told: Option<&Nothing>, now: &Now<'_>) -> String {
    let month = now.month(now.at);
    let Some(told) = told.filter(|t| t.near.is_empty() || !t.part.is_empty()) else {
        return format!("No results in {month}");
    };
    let part = &told.part;
    if part.is_empty() {
        // Said over the map, of things there are.
        return format!("None of the results are placed in {month}");
    }
    if let Some(but) = &told.but {
        let finds = count(but.finds, "result");
        return format!("{finds} for “{}”, but none match “{part}”", but.text);
    }
    match is_word(part, now.schema()) {
        true => format!("No content named “{part}”"),
        false => format!("No results for “{part}”"),
    }
}

/// Whether `part` of a question is a word things are called by.
fn is_word(part: &str, schema: &Schema) -> bool {
    let ask = Ask::read(part, schema);
    ask.is_ok_and(|a| {
        a.terms
            .iter()
            .all(|t| !t.not && matches!(t.is, Is::Called(_)))
    })
}

/// What a question finds, and how it differs from what was asked.
fn gloss(near: &Near, now: &Now<'_>) -> String {
    let (n, one) = (near.finds, near.finds == 1);
    let how = |of_one: &str, of_many: &str| {
        let how = if one { of_one } else { of_many };
        format!("{} {how}", count(n, "entry"))
    };
    let month = || now.month(now.at);
    match near.how {
        How::Less => count(n, "result"),
        How::Says => how("with this text", "with this text"),
        How::Uses => how("that uses or mentions it", "that use or mention it"),
        How::When(When::Later) => how("added later", "added later"),
        How::When(When::Out) => format!("{} removed in {}", number(n), month()),
        How::When(_) => format!("{} removed earlier", number(n)),
    }
}
