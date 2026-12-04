//! The terrain tool's heightmaps: the land of a range of landblocks written as two images in the
//! world's `heightmaps` folder, for an outside tool to paint, and read back from them as one
//! change ([`lyceum_foundry::heightmap`]).

use std::path::{Path, PathBuf};

use lyceum_foundry::heightmap::{files, Heightmap, Range, FOLDER};

use super::{EditorApp, UiAction};

/// The heightmaps' state between frames: the range's corners, being typed.
#[derive(Debug, Default)]
pub struct HeightmapView {
    pub from: String,
    pub to: String,
}

/// Landblock `text`, four hex digits.
fn landblock(text: &str) -> Option<u16> {
    let t = text.trim();
    (t.len() == 4)
        .then(|| u16::from_str_radix(t, 16).ok())
        .flatten()
        .filter(|lb| lb >> 8 < 0xFF && lb & 0xFF < 0xFF)
}

impl EditorApp {
    /// The range typed, its `to` the same as its `from` when left empty.
    fn heightmap_range(&self) -> Result<Range, String> {
        let from = landblock(&self.heightmaps.from)
            .ok_or_else(|| self.say_with("heightmap.bad", &[("text", &self.heightmaps.from)]))?;
        let to = if self.heightmaps.to.trim().is_empty() {
            from
        } else {
            landblock(&self.heightmaps.to)
                .ok_or_else(|| self.say_with("heightmap.bad", &[("text", &self.heightmaps.to)]))?
        };
        Ok(Range::new(from, to))
    }

    fn heightmap_dir(&self) -> PathBuf {
        self.world_path
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join(FOLDER)
    }

    /// The range's land written as its two images.
    pub(super) fn export_heightmap(&mut self) -> Result<(), String> {
        let range = self.heightmap_range()?;
        let map = Heightmap::export(&self.session, range);
        let dir = self.heightmap_dir();
        std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let (heights, terrain) = files(&dir, range);
        for (path, bytes) in [
            (&heights, map.heights_png()?),
            (&terrain, map.terrain_png(&self.terrain_colors)?),
        ] {
            std::fs::write(path, bytes).map_err(|e| format!("{}: {e}", path.display()))?;
        }
        self.panels.message = self.say_with(
            "heightmap.exported",
            &[
                ("file", &heights.display()),
                ("w", &map.width),
                ("h", &map.height),
            ],
        );
        Ok(())
    }

    /// The range's land set from its images: the heights image, and the terrain image when there
    /// is one.
    pub(super) fn import_heightmap(&mut self) -> Result<(), String> {
        let range = self.heightmap_range()?;
        let (heights, terrain) = files(&self.heightmap_dir(), range);
        let read = |p: &Path| std::fs::read(p).map_err(|e| format!("{}: {e}", p.display()));
        let h = read(&heights)?;
        let t = terrain.exists().then(|| read(&terrain)).transpose()?;
        let (applied, moved) = self
            .session
            .import_heightmap(range, &h, t.as_deref(), self.panels.follow)
            .map_err(|e| e.to_string())?;
        let changed = !applied.touched.landblocks.is_empty();
        self.after(&applied.touched)?;
        self.panels.message = if moved > 0 {
            self.say_with(
                "heightmap.imported_moved",
                &[("range", &range.name()), ("n", &moved)],
            )
        } else if changed {
            self.say_with("heightmap.imported", &[("range", &range.name())])
        } else {
            self.say("heightmap.unchanged")
        };
        Ok(())
    }

    /// The terrain tool's heightmap section.
    pub(super) fn heightmap_panel(&mut self, ui: &mut egui::Ui, out: &mut Vec<UiAction>) {
        let t = self.text.table();
        ui.separator();
        ui.strong(t.get("heightmap.title"));
        if self.heightmaps.from.is_empty() {
            if let Some((lb, _)) = self.status_place() {
                self.heightmaps.from = format!("{lb:04X}");
            }
        }
        ui.horizontal(|ui| {
            ui.label(t.get("heightmap.from"));
            ui.add(egui::TextEdit::singleline(&mut self.heightmaps.from).desired_width(48.0));
            ui.label(t.get("heightmap.to"));
            ui.add(
                egui::TextEdit::singleline(&mut self.heightmaps.to)
                    .hint_text(t.get("heightmap.to_hint"))
                    .desired_width(48.0),
            );
        });
        ui.horizontal(|ui| {
            if ui
                .button(t.get("heightmap.export"))
                .on_hover_text(t.get("heightmap.export_tip"))
                .clicked()
            {
                out.push(UiAction::HeightmapExport);
            }
            if ui
                .button(t.get("heightmap.import"))
                .on_hover_text(t.get("heightmap.import_tip"))
                .clicked()
            {
                out.push(UiAction::HeightmapImport);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Behaviour: none (tooling: the heightmap images' names and the landblocks typed)
    #[test]
    fn a_heightmaps_images_are_named_by_its_range() {
        let dir = Path::new("w/heightmaps");
        let (h, t) = files(dir, Range::new(0xAAB5, 0xA9B4));
        assert_eq!(h, dir.join("A9B4-AAB5.heights.png"));
        assert_eq!(t, dir.join("A9B4-AAB5.terrain.png"));
        assert_eq!(
            files(dir, Range::new(0xA9B4, 0xA9B4)).0,
            dir.join("A9B4.heights.png")
        );
        assert_eq!(landblock(" a9b4 "), Some(0xA9B4));
        assert_eq!(landblock("A9B"), None);
        assert_eq!(landblock("FFB4"), None);
    }
}
