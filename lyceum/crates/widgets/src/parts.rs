//! The accessibility tree of what a widget draws itself: the cells of a table and the entries of a
//! list are no widgets to egui, but a screen reader and a script find them all the same.

use std::collections::HashSet;

use egui::accesskit::{self, Node, NodeId};
use egui::{Context, Id, Rect, Ui};

/// The parts of a widget, gathered as they are drawn. Nothing is done while nobody reads the tree.
pub(crate) struct Parts {
    ctx: Context,
    /// What the widget is drawn in.
    around: Id,
    whole: Id,
    all: Option<Vec<NodeId>>,
}

impl Parts {
    /// Begins with the parts of the widget `whole`, of which `tell` says what it is.
    pub fn of(ui: &Ui, whole: Id, tell: impl FnOnce(&mut Node)) -> Self {
        let read = ui.ctx().accesskit_node_builder(whole, tell);
        Self {
            ctx: ui.ctx().clone(),
            around: ui.unique_id(),
            whole,
            all: read.map(|()| Vec::new()),
        }
    }

    /// One of them, of which this much is seen.
    pub fn tell(&mut self, id: Id, seen: Rect, tell: impl FnOnce(&mut Node)) {
        if let Some(all) = &mut self.all {
            all.push(id.accesskit_id());
            self.ctx.accesskit_node_builder(id, |n| {
                n.set_bounds(bounds(seen));
                tell(n);
            });
        }
    }

    /// That was all of them.
    pub fn done(self) {
        let Some(all) = self.all else {
            return;
        };
        // Egui has them beside the widget, or right below the window.
        let own: HashSet<NodeId> = all.iter().copied().collect();
        for above in [egui::accesskit_root_id(), self.around] {
            self.ctx.accesskit_node_builder(above, |n| {
                let others = n.children().iter().copied();
                let others: Vec<NodeId> = others.filter(|c| !own.contains(c)).collect();
                n.set_children(others);
            });
        }
        let whole = self.whole;
        self.ctx
            .accesskit_node_builder(whole, |n| n.set_children(all));
    }
}

/// Where a thing is, as the accessibility tree has it.
pub(crate) fn bounds(r: Rect) -> accesskit::Rect {
    accesskit::Rect {
        x0: r.min.x.into(),
        y0: r.min.y.into(),
        x1: r.max.x.into(),
        y1: r.max.y.into(),
    }
}
