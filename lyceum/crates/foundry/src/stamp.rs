//! Stamps: a rectangle of the land copied with what stands on it, to be put down elsewhere,
//! turned in quarter turns, and kept in a library as a small pack.
//!
//! A stamp holds its vertices (height, terrain, scene and road), counted from its south-west
//! corner, and the statics and spawns that stand on it, each where it stands from that corner and
//! how high above the ground there. Buildings are not taken: their rooms are another matter.
//!
//! Kept, a stamp is a pack placed at the world's corner: `pack.toml`, the landblock files of
//! `edits/landblocks` (its vertices and statics, a static's height in meters above the ground),
//! and `stamp.toml`, which says its size, its land's spacing and its spawns.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;

use dereth_primitives::{DataId, Quat, Vec3};

use crate::compile::Field;
use crate::edit::{Applied, Op, Session, VertexSet, Weenie};
use crate::error::Error;
use crate::source::{Height, Place, Rotation};

/// The file that makes a pack a stamp: its size, its land's spacing and its spawns.
pub const HEAD: &str = "stamp.toml";

/// One vertex of a stamp, counted in steps from its south-west corner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StampVertex {
    pub dx: u32,
    pub dy: u32,
    pub height: u8,
    pub terrain: u16,
    pub scene: u16,
    pub road: u16,
}

/// A static of a stamp: its model, where it stands from the corner (meters), how high above the
/// ground there, and its turn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StampStatic {
    pub model: DataId,
    pub at: [f32; 2],
    pub above: f32,
    pub rotation: Quat,
}

/// A spawn of a stamp: its weenie, where it stands from the corner, how high above the ground,
/// and its heading (degrees clockwise from north).
#[derive(Clone, Debug, PartialEq)]
pub struct StampSpawn {
    pub weenie: Weenie,
    pub at: [f32; 2],
    pub above: f32,
    pub heading: f32,
}

/// A rectangle of the land and what stands on it.
#[derive(Clone, Debug, PartialEq)]
pub struct Stamp {
    /// Its size in vertex steps, east and north: `w + 1` by `h + 1` vertices.
    pub w: u32,
    pub h: u32,
    /// The meters between its vertices, and the steps along a landblock's side of the land it
    /// was taken from: it is put down only on land of the same spacing.
    pub spacing: f32,
    pub steps: u32,
    pub vertices: Vec<StampVertex>,
    pub statics: Vec<StampStatic>,
    pub spawns: Vec<StampSpawn>,
}

/// Height above the ground under which a thing stands on it.
const ON_GROUND: f32 = 0.05;

/// The landblock world meters `(x, y)` are in, and the meters in it.
fn local(x: f32, y: f32) -> Option<(u16, f32, f32)> {
    let block = |m: f32| {
        let b = (m / 192.0).floor();
        (0.0..255.0).contains(&b).then_some(b)
    };
    let (bx, by) = (block(x)?, block(y)?);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // 0..255
    let lb = ((bx as u16) << 8) | by as u16;
    Some((lb, x - bx * 192.0, y - by * 192.0))
}

/// The ground's height at world meters `(x, y)`.
fn ground(session: &Session, x: f32, y: f32) -> Option<f32> {
    let (lb, lx, ly) = local(x, y)?;
    session.ground(lb, lx, ly)
}

/// `q` turned a quarter turn clockwise about up, `turns` times.
fn turned_quat(q: Quat, turns: u32) -> Quat {
    let mut q = q;
    for _ in 0..turns % 4 {
        let r = Quat::from_heading(90.0);
        // r * q, r a turn about up alone.
        q = Quat::new(
            r.w * q.w - r.z * q.z,
            r.w * q.x - r.z * q.y,
            r.w * q.y + r.z * q.x,
            r.w * q.z + r.z * q.w,
        );
    }
    q
}

impl Stamp {
    /// The stamp of the land between grid points `a` and `b` (any two opposite corners) and the
    /// statics and, when `spawns`, the outdoor spawns standing on it.
    #[must_use]
    pub fn copy(session: &Session, a: (u32, u32), b: (u32, u32), spawns: bool) -> Self {
        let grid = crate::land::world_grid(session.grid());
        let g = grid.spacing();
        let (x0, x1) = (a.0.min(b.0), a.0.max(b.0));
        let (y0, y1) = (a.1.min(b.1), a.1.max(b.1));
        let mut vertices = Vec::new();
        for gx in x0..=x1 {
            for gy in y0..=y1 {
                if let Some(v) = session.vertex(gx, gy) {
                    vertices.push(StampVertex {
                        dx: gx - x0,
                        dy: gy - y0,
                        height: v.height,
                        terrain: v.terrain,
                        scene: v.scene,
                        road: v.road,
                    });
                }
            }
        }
        #[allow(clippy::cast_precision_loss)] // grid points, a few thousand
        let (cx, cy, ex, ey) = (x0 as f32 * g, y0 as f32 * g, x1 as f32 * g, y1 as f32 * g);
        let inside = |x: f32, y: f32| (cx..=ex).contains(&x) && (cy..=ey).contains(&y);
        let mut statics = Vec::new();
        let block = |m: f32| {
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // 0..255
            let b = (m / 192.0).floor().clamp(0.0, 254.0) as u16;
            b
        };
        for bx in block(cx)..=block(ex) {
            for by in block(cy)..=block(ey) {
                let lb = (bx << 8) | by;
                let Some(info) = session.statics(lb) else {
                    continue;
                };
                let o = crate::pick::block_origin(lb);
                for obj in &info.objects {
                    let (x, y) = (o.x + obj.frame.origin.x, o.y + obj.frame.origin.y);
                    if !inside(x, y) {
                        continue;
                    }
                    let floor = ground(session, x, y).unwrap_or(obj.frame.origin.z);
                    statics.push(StampStatic {
                        model: obj.id,
                        at: [x - cx, y - cy],
                        above: obj.frame.origin.z - floor,
                        rotation: obj.frame.rotation,
                    });
                }
            }
        }
        let spawns = if spawns {
            session
                .spawns()
                .into_iter()
                .filter(|s| s.cell & 0xFFFF < 0x0100)
                .filter_map(|s| {
                    let lb = u16::try_from(s.cell >> 16).ok()?;
                    let o = crate::pick::block_origin(lb);
                    let (x, y) = (o.x + s.frame.origin.x, o.y + s.frame.origin.y);
                    if !inside(x, y) {
                        return None;
                    }
                    let weenie = session.spawn_weenie(&s)?;
                    let floor = ground(session, x, y).unwrap_or(s.frame.origin.z);
                    Some(StampSpawn {
                        weenie,
                        at: [x - cx, y - cy],
                        above: s.frame.origin.z - floor,
                        heading: dereth_primitives::frame::get_heading(&s.frame),
                    })
                })
                .collect()
        } else {
            Vec::new()
        };
        Self {
            w: x1 - x0,
            h: y1 - y0,
            spacing: g,
            steps: grid.steps_per_block(),
            vertices,
            statics,
            spawns,
        }
    }

    /// The stamp turned a quarter turn clockwise, `turns` times: its south-west corner stays its
    /// south-west corner.
    #[must_use]
    pub fn turned(&self, turns: u32) -> Self {
        let mut s = self.clone();
        for _ in 0..turns % 4 {
            #[allow(clippy::cast_precision_loss)] // a few hundred steps
            let width = s.w as f32 * s.spacing;
            for v in &mut s.vertices {
                (v.dx, v.dy) = (v.dy, s.w - v.dx);
            }
            for st in &mut s.statics {
                st.at = [st.at[1], width - st.at[0]];
                st.rotation = turned_quat(st.rotation, 1);
            }
            for sp in &mut s.spawns {
                sp.at = [sp.at[1], width - sp.at[0]];
                sp.heading = (sp.heading + 90.0).rem_euclid(360.0);
            }
            (s.w, s.h) = (s.h, s.w);
        }
        s
    }

    /// The buildings standing where the stamp would go down with its south-west corner at grid
    /// point `corner`, by landblock and their index in its statics record: a stamp takes no
    /// buildings, so its land would bury them.
    #[must_use]
    pub fn buried(&self, session: &Session, corner: (u32, u32)) -> Vec<(u16, usize)> {
        let g = session.grid().vertex_spacing();
        #[allow(clippy::cast_precision_loss)] // grid points
        let (x0, y0, x1, y1) = (
            corner.0 as f32 * g,
            corner.1 as f32 * g,
            (corner.0 + self.w) as f32 * g,
            (corner.1 + self.h) as f32 * g,
        );
        let block = |m: f32| {
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // 0..255
            let b = (m / 192.0).floor().clamp(0.0, 254.0) as u16;
            b
        };
        let mut out = Vec::new();
        for bx in block(x0)..=block(x1) {
            for by in block(y0)..=block(y1) {
                let lb = (bx << 8) | by;
                let Some(info) = session.statics(lb) else {
                    continue;
                };
                let o = crate::pick::block_origin(lb);
                for (i, b) in info.buildings.iter().enumerate() {
                    let (x, y) = (o.x + b.frame.origin.x, o.y + b.frame.origin.y);
                    if (x0..=x1).contains(&x) && (y0..=y1).contains(&y) {
                        out.push((lb, i));
                    }
                }
            }
        }
        out
    }

    /// Put the stamp down with its south-west corner at grid point `corner`, as one step of the
    /// history called a paste: its vertices first, then its statics and spawns, each as high
    /// above the new ground as it stood. A vertex a missing landblock shares is left as it is.
    ///
    /// # Errors
    /// Land of another spacing, or an operation the sources refuse; nothing changes then.
    pub fn paste(&self, session: &mut Session, corner: (u32, u32)) -> Result<Applied, Error> {
        let g = session.grid().vertex_spacing();
        if (g - self.spacing).abs() > 1e-3 {
            return Err(Error::Refused(format!(
                "the stamp's land is {} m between vertices, this world's {g} m",
                self.spacing
            )));
        }
        let mut held = std::collections::HashMap::new();
        let mut sets = Vec::new();
        for v in &self.vertices {
            let (gx, gy) = (corner.0 + v.dx, corner.1 + v.dy);
            let Some(now) = session.vertex(gx, gy) else {
                continue;
            };
            if !crate::brush::writable(session, &mut held, gx, gy) {
                continue;
            }
            for (field, from, to) in [
                (Field::Height, u16::from(now.height), u16::from(v.height)),
                (Field::Terrain, now.terrain, v.terrain),
                (Field::Scene, now.scene, v.scene),
                (Field::Road, now.road, v.road),
            ] {
                if from != to {
                    sets.push(VertexSet {
                        gx,
                        gy,
                        field,
                        value: to,
                    });
                }
            }
        }
        #[allow(clippy::cast_precision_loss)] // a grid point
        let (cx, cy) = (corner.0 as f32 * g, corner.1 as f32 * g);
        let detail = local(cx, cy).map_or_else(String::new, |(lb, _, _)| format!("{lb:04X}"));
        let start = session.history().0;
        let mut applied = Applied::default();
        if !sets.is_empty() {
            applied = session.apply_as(&Op::SetVertices(sets), "paste", &detail)?;
        }
        // Placed on the ground as it now is.
        let mut ops = Vec::new();
        for st in &self.statics {
            let (x, y) = (cx + st.at[0], cy + st.at[1]);
            let Some((lb, lx, ly)) = local(x, y) else {
                continue;
            };
            let z = if st.above.abs() < ON_GROUND {
                Height::Ground
            } else {
                Height::At(ground(session, x, y).unwrap_or(0.0) + st.above)
            };
            let q = st.rotation;
            ops.push(Op::PlaceStatic {
                landblock: lb,
                model: st.model,
                at: Place { x: lx, y: ly, z },
                rotation: Rotation::Quat([q.w, q.x, q.y, q.z]),
                name: None,
            });
        }
        for sp in &self.spawns {
            let (x, y) = (cx + sp.at[0], cy + sp.at[1]);
            let Some((lb, lx, ly)) = local(x, y) else {
                continue;
            };
            let z = ground(session, x, y).unwrap_or(0.0) + sp.above;
            ops.push(Op::PlaceSpawn {
                landblock: lb,
                weenie: sp.weenie.clone(),
                origin: Vec3::new(lx, ly, z),
                heading: sp.heading,
            });
        }
        if !ops.is_empty() {
            let more = if session.history().0 > start {
                session.apply_into_last(&Op::Batch(ops))?
            } else {
                session.apply_as(&Op::Batch(ops), "paste", &detail)?
            };
            applied.touched.add(more.touched);
        }
        Ok(applied)
    }

    /// Keep the stamp as a pack named `name` in folder `dir`, which it fills (made if missing;
    /// what a stamp writes there is written again).
    ///
    /// # Errors
    /// A file that cannot be written.
    pub fn write(&self, dir: &Path, name: &str) -> std::io::Result<()> {
        let lands = dir.join("edits").join("landblocks");
        if lands.is_dir() {
            std::fs::remove_dir_all(&lands)?;
        }
        std::fs::create_dir_all(&lands)?;
        let quoted = |s: &str| toml::Value::String(s.to_owned()).to_string();
        std::fs::write(
            dir.join("pack.toml"),
            format!(
                "name = {}\nformat_version = 1\nversion = \"0.1.0\"\ndescription = {}\n",
                quoted(name),
                quoted(&format!(
                    "A stamp of the land: {} by {} vertices, {} statics, {} spawns.",
                    self.w + 1,
                    self.h + 1,
                    self.statics.len(),
                    self.spawns.len()
                ))
            ),
        )?;
        let mut stamp = format!(
            "# How the stamp is put down: its size in vertex steps, its land's spacing and steps\n\
             # a landblock, and its spawns (a static's height in its landblock files, and a\n\
             # spawn's here, is meters above the ground).\nsize = [{}, {}]\nspacing = {}\nsteps = {}\n",
            self.w, self.h, self.spacing, self.steps
        );
        for sp in &self.spawns {
            let weenie = match &sp.weenie {
                Weenie::Class(c) => c.to_string(),
                Weenie::Symbol(s) => quoted(s),
            };
            let _ = write!(
                stamp,
                "\n[[spawn]]\nweenie = {weenie}\nat = [{:.3}, {:.3}]\nabove = {:.3}\nheading = {:.2}\n",
                sp.at[0], sp.at[1], sp.above, sp.heading
            );
        }
        std::fs::write(dir.join(HEAD), stamp)?;
        // Placed at the world's corner: a landblock file for each it reaches.
        let mut files: BTreeMap<u16, String> = BTreeMap::new();
        let steps = self.steps.max(1);
        for v in &self.vertices {
            let (Ok(bx), Ok(by)) = (u16::try_from(v.dx / steps), u16::try_from(v.dy / steps))
            else {
                continue;
            };
            let text = files.entry((bx << 8) | by).or_default();
            let _ = write!(
                text,
                "[[vertex]]\nat = [{}, {}]\nheight = {}\nterrain = {}\nscene = {}\nroad = {}\n\n",
                v.dx % steps,
                v.dy % steps,
                v.height,
                v.terrain,
                v.scene,
                v.road
            );
        }
        for (i, st) in self.statics.iter().enumerate() {
            let Some((lb, x, y)) = local(st.at[0], st.at[1]) else {
                continue;
            };
            let z = if st.above.abs() < ON_GROUND {
                "\"ground\"".to_owned()
            } else {
                format!("{:.3}", st.above)
            };
            let q = st.rotation;
            let _ = write!(
                files.entry(lb).or_default(),
                "[[static]]\nname = \"stamp-{}\"\nmodel = 0x{:08X}\nat = [{x:.3}, {y:.3}, {z}]\nrotation = [{}, {}, {}, {}]\n\n",
                i + 1,
                st.model.raw(),
                q.w,
                q.x,
                q.y,
                q.z
            );
        }
        for (lb, text) in files {
            std::fs::write(
                lands.join(format!("{lb:04X}.toml")),
                text.trim_end().to_owned() + "\n",
            )?;
        }
        Ok(())
    }

    /// The stamp kept in folder `dir` ([`Self::write`]).
    ///
    /// # Errors
    /// A file missing or not as a stamp writes it, saying which.
    pub fn read(dir: &Path) -> Result<Self, String> {
        let table = |path: &Path| -> Result<toml::Table, String> {
            let text =
                std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
            text.parse().map_err(|e| format!("{}: {e}", path.display()))
        };
        let num = |v: Option<&toml::Value>| {
            #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
            v.and_then(|v| v.as_float().or_else(|| v.as_integer().map(|i| i as f64)))
                .map(|f| f as f32)
        };
        let int = |v: Option<&toml::Value>| v.and_then(toml::Value::as_integer);
        let head = table(&dir.join(HEAD))?;
        let size: Vec<u32> = head
            .get("size")
            .and_then(toml::Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_integer())
                    .filter_map(|i| u32::try_from(i).ok())
                    .collect()
            })
            .unwrap_or_default();
        let [w, h] = size[..] else {
            return Err("stamp.toml: size = [w, h], in vertex steps".into());
        };
        let spacing =
            num(head.get("spacing")).ok_or("stamp.toml: spacing, meters between vertices")?;
        let steps = int(head.get("steps"))
            .and_then(|i| u32::try_from(i).ok())
            .filter(|s| *s > 0)
            .ok_or("stamp.toml: steps, vertex steps a landblock")?;
        let mut spawns = Vec::new();
        for sp in head
            .get("spawn")
            .and_then(toml::Value::as_array)
            .into_iter()
            .flatten()
        {
            let weenie = match sp.get("weenie") {
                Some(toml::Value::Integer(c)) => {
                    Weenie::Class(u32::try_from(*c).map_err(|e| e.to_string())?)
                }
                Some(toml::Value::String(s)) => Weenie::Symbol(s.clone()),
                _ => return Err("stamp.toml: a spawn's weenie is a class or a symbol".into()),
            };
            let at: Vec<f32> = sp
                .get("at")
                .and_then(toml::Value::as_array)
                .map(|a| a.iter().filter_map(|v| num(Some(v))).collect())
                .unwrap_or_default();
            let [x, y] = at[..] else {
                return Err("stamp.toml: a spawn's at = [x, y]".into());
            };
            spawns.push(StampSpawn {
                weenie,
                at: [x, y],
                above: num(sp.get("above")).unwrap_or(0.0),
                heading: num(sp.get("heading")).unwrap_or(0.0),
            });
        }
        let mut vertices = Vec::new();
        let mut statics = Vec::new();
        let lands = dir.join("edits").join("landblocks");
        let mut files: Vec<_> = std::fs::read_dir(&lands)
            .map_err(|e| format!("{}: {e}", lands.display()))?
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "toml"))
            .collect();
        files.sort();
        for path in files {
            let lb = path
                .file_stem()
                .and_then(|s| s.to_str())
                .and_then(|s| u16::from_str_radix(s, 16).ok())
                .ok_or_else(|| format!("{}: not a landblock's file", path.display()))?;
            let (bx, by) = (u32::from(lb >> 8), u32::from(lb & 0xFF));
            let t = table(&path)?;
            for v in t
                .get("vertex")
                .and_then(toml::Value::as_array)
                .into_iter()
                .flatten()
            {
                let at: Vec<u32> = v
                    .get("at")
                    .and_then(toml::Value::as_array)
                    .map(|a| {
                        a.iter()
                            .filter_map(|v| v.as_integer())
                            .filter_map(|i| u32::try_from(i).ok())
                            .collect()
                    })
                    .unwrap_or_default();
                let [x, y] = at[..] else {
                    return Err(format!("{}: a vertex's at = [x, y]", path.display()));
                };
                let field = |k: &str| {
                    int(v.get(k))
                        .and_then(|i| u16::try_from(i).ok())
                        .unwrap_or(0)
                };
                vertices.push(StampVertex {
                    dx: bx * steps + x,
                    dy: by * steps + y,
                    height: u8::try_from(field("height")).unwrap_or(u8::MAX),
                    terrain: field("terrain"),
                    scene: field("scene"),
                    road: field("road"),
                });
            }
            for st in t
                .get("static")
                .and_then(toml::Value::as_array)
                .into_iter()
                .flatten()
            {
                let model = int(st.get("model"))
                    .and_then(|i| u32::try_from(i).ok())
                    .ok_or_else(|| format!("{}: a static's model", path.display()))?;
                let at = st
                    .get("at")
                    .and_then(toml::Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                let (Some(x), Some(y)) = (num(at.first()), num(at.get(1))) else {
                    return Err(format!("{}: a static's at = [x, y, z]", path.display()));
                };
                let above = num(at.get(2)).unwrap_or(0.0);
                let r: Vec<f32> = st
                    .get("rotation")
                    .and_then(toml::Value::as_array)
                    .map(|a| a.iter().filter_map(|v| num(Some(v))).collect())
                    .unwrap_or_default();
                let rotation = match r[..] {
                    [w, x, y, z] => Quat::new(w, x, y, z),
                    _ => Quat::from_heading(num(st.get("heading")).unwrap_or(0.0)),
                };
                #[allow(clippy::cast_precision_loss)] // 0..255 landblocks
                let o = (bx as f32 * 192.0, by as f32 * 192.0);
                statics.push(StampStatic {
                    model: DataId(model),
                    at: [o.0 + x, o.1 + y],
                    above,
                    rotation,
                });
            }
        }
        Ok(Self {
            w,
            h,
            spacing,
            steps,
            vertices,
            statics,
            spawns,
        })
    }
}
