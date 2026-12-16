//! What a host keeps of its plugins' windows, bar and drawing, written as the conformance cases
//! expect them (`docs/plugins/conformance.md`): every host's fixture writes them here, so a case's
//! outcome reads the same whichever host played it.

use std::fmt::Write as _;

use crate::PluginHost;

impl PluginHost {
    /// Every window of every plugin, as the host keeps it: `window <plugin> <id> open=<bool>`, its
    /// size where its plugin keeps one (`size=<w>x<h>`) and `minimized=true` where it is rolled up,
    /// then its tree in `ui.md`'s text form.
    #[must_use]
    pub fn windows_text(&self) -> String {
        let mut out = String::new();
        for (p, w, win) in self.windows() {
            let _ = write!(out, "window {p} {w} open={}", win.open);
            if let Some((sw, sh)) = win.size {
                let _ = write!(out, " size={sw}x{sh}");
            }
            if win.minimized {
                out.push_str(" minimized=true");
            }
            out.push('\n');
            out.push_str(&win.tree.dump());
        }
        out
    }

    /// Every open window laid out as a host with no display lays it out (each character a cell), at
    /// the size its plugin keeps for it or else its natural size: `window <plugin> <window>`, then
    /// its nodes' places and sizes (`dereth_plugin_api::layout::reference_dump`).
    #[must_use]
    pub fn layout_text(&self) -> String {
        let mut out = String::new();
        for (p, w, win) in self.windows() {
            if !win.open {
                continue;
            }
            let _ = writeln!(out, "window {p} {w}");
            out.push_str(&dereth_plugin_api::layout::reference_dump(
                &win.tree, win.size,
            ));
        }
        out
    }

    /// The plugin bar, `id\tstate\topen|closed` each.
    #[must_use]
    pub fn bar_lines(&self) -> Vec<String> {
        self.bar()
            .into_iter()
            .map(|e| {
                format!(
                    "{}\t{}\t{}",
                    e.id,
                    e.state,
                    if e.open { "open" } else { "closed" }
                )
            })
            .collect()
    }

    /// The marks the plugins put in the world and on the map, as the host lists them, then each
    /// plugin's batch of world drawing (`batch <plugin> <summary>`).
    #[must_use]
    pub fn overlays_text(&self) -> String {
        let mut out = self.overlays().dump();
        for (plugin, b) in self.batches() {
            let _ = writeln!(out, "batch {plugin} {}", b.summary());
        }
        out
    }
}
