//! Resolve a trial from the same portal table the hunter can use.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use dereth_navigation::{EdgeSource, PortalStore};
use dereth_world_places::{text::land_cell, Spot};

pub(super) struct Dungeon {
    pub name: String,
    pub target: String,
    pub block: u32,
    pub hunter: String,
    pub bot: String,
}

impl Dungeon {
    pub fn resolve(port: u16, query: &str, outside: bool) -> Result<Self, String> {
        // Keep the original start deep in the tunnels for repeatable comparisons.
        if matches!(query, "mite-tunnels" | "mite-hole") {
            return Ok(Self {
                name: "Mite Tunnels".into(),
                target: "Mite Tunnels".into(),
                block: 0x01A4,
                hunter: if outside {
                    "0xBDAF0100 [180 143 86.805]"
                } else {
                    "0x01A40100 [20 -60 -36]"
                }
                .into(),
                bot: "0xBDAF0100 [179 142 86.805]".into(),
            });
        }
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .proxy(None)
            .max_redirects(0)
            .timeout_global(Some(Duration::from_secs(15)))
            .build()
            .into();
        // The command prompt is ready before the portal table finishes building.
        let url = format!("http://127.0.0.1:{port}/portals");
        let start = Instant::now();
        let mut response = loop {
            match agent.get(&url).call() {
                Err(ureq::Error::StatusCode(503)) if start.elapsed() < Duration::from_secs(90) => {
                    std::thread::sleep(Duration::from_millis(250));
                }
                result => {
                    break result
                        .map_err(|e| format!("waiting for the trial world's portals: {e}"))?
                }
            }
        };
        let table = response
            .body_mut()
            .with_config()
            .limit(16 * 1024 * 1024)
            .read_to_string()
            .map_err(|e| format!("could not read the trial world's portals: {e}"))?;
        let portals = PortalStore::from_text(&table).map_err(|e| e.to_string())?;
        Self::choose(&portals, query, outside)
    }

    fn choose(portals: &PortalStore, query: &str, outside: bool) -> Result<Self, String> {
        let cell = query
            .strip_prefix("0x")
            .or_else(|| query.strip_prefix("0X"))
            .map(|s| u32::from_str_radix(s, 16).map_err(|_| "expected a hexadecimal landing cell"))
            .transpose()?;
        let want = destination(query);
        let mut found = BTreeMap::new();
        for portal in portals.portals() {
            if portal.source != EdgeSource::Published || portal.retired.is_some() {
                continue;
            }
            let Some(to) = portal.to else { continue };
            let name = destination(&portal.name);
            let landing = to.cell.0;
            if landing & 0xffff < 0x100
                || !cell.map_or_else(|| name.eq_ignore_ascii_case(want), |id| id == landing)
            {
                continue;
            }
            let p = portal.from.frame.origin;
            let entrance = Spot::at(portal.from.cell.0, [p.x, p.y, p.z]);
            let q = to.frame.origin;
            let arrival = Spot::at(landing, [q.x, q.y, q.z]);
            if !entrance
                .origin
                .into_iter()
                .chain(arrival.origin)
                .all(f32::is_finite)
            {
                continue;
            }
            // Prefer an entrance on open ground over an internal shortcut.
            let entry = found.entry(landing).or_insert((name, entrance, arrival));
            if entry.1.indoors() && !entrance.indoors() {
                *entry = (name, entrance, arrival);
            }
        }
        if found.len() > 1 {
            let ids = found
                .keys()
                .map(|id| format!("0x{id:08X}"))
                .collect::<Vec<_>>();
            return Err(format!(
                "several dungeons named {query}. Use --dungeon with a landing cell from {}",
                ids.join(", ")
            ));
        }
        let (name, entrance, arrival) = found
            .into_values()
            .next()
            .ok_or_else(|| format!("no published dungeon landing for {query}"))?;
        // Only the known cave mouth has a tested offset in an interior cell.
        if outside && entrance.indoors() && entrance.cell != 0xBDAF_0100 {
            return Err(format!(
                "no outdoor approach for {name}. Omit --mortal and --buffbot to start inside."
            ));
        }
        // Never put arbitrary input or world text into a list of chat commands.
        let target = if cell.is_none()
            && !name.is_empty()
            && name
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || " '-.".contains(ch))
        {
            name.to_owned()
        } else {
            format!("0x{:08X}", arrival.cell)
        };
        println!(
            "{} leads from 0x{:08X} to 0x{:08X}.",
            name, entrance.cell, arrival.cell
        );
        Ok(Self {
            name: name.into(),
            target,
            block: arrival.cell >> 16,
            hunter: location(if outside {
                approach(entrance, 0.0)
            } else {
                arrival
            }),
            bot: location(approach(entrance, 1.0)),
        })
    }
}

fn destination(name: &str) -> &str {
    let suffix = name.len().saturating_sub(" portal".len());
    if name
        .get(..10)
        .is_some_and(|s| s.eq_ignore_ascii_case("portal to "))
    {
        &name[10..]
    } else if name
        .get(suffix..)
        .is_some_and(|s| s.eq_ignore_ascii_case(" portal"))
    {
        &name[..suffix]
    } else {
        name
    }
}

// Stand clear of the portal and keep both characters in its landblock.
fn approach(portal: Spot, offset: f32) -> Spot {
    let [x, y, z] = portal.origin;
    let x = if x > 96.0 { x - offset } else { x + offset };
    let y = if y > 96.0 {
        y - 4.5 - offset
    } else {
        y + 4.5 + offset
    };
    let cell = if portal.indoors() {
        portal.cell
    } else {
        land_cell(portal.cell & 0xffff_0000, x, y)
    };
    Spot::at(cell, [x, y, z])
}

fn location(at: Spot) -> String {
    let [x, y, z] = at.origin;
    format!("0x{:08X} [{x} {y} {z}]", at.cell)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn world(entries: &[(&str, &str, &str)]) -> PortalStore {
        let mut text = String::from("dereth-navigation-store\t3\nworld\tConformance\n");
        for (name, from, to) in entries {
            text.push_str(&format!("portal\tpublished\t1\t{name}\t{from} 30 23 15\t{to} 3 -4 5\t0\t0\t0\t-\t-\t-\t-\t-\n"));
        }
        PortalStore::from_text(&text).expect("test portals")
    }

    #[test]
    fn the_trial_finds_the_outdoor_entrance_to_a_shared_landing_and_places_the_bot_beside_it() {
        let portals = world(&[
            ("Portal to Old Mine", "0x00010101", "0x00020101"),
            ("Old Mine Portal", "0x00030009", "0x00020101"),
            ("Old Mine", "0x00040101", "0x00030009"),
        ]);
        let place = Dungeon::choose(&portals, "old mine", true).unwrap();
        assert_eq!(place.target, "Old Mine");
        assert_eq!(place.block, 2);
        // The approach crosses a terrain cell boundary.
        assert_eq!(place.hunter, "0x0003000A [30 27.5 15]");
        assert_eq!(place.bot, "0x0003000A [31 28.5 15]");
        let inside = Dungeon::choose(&portals, "PORTAL TO OLD MINE", false).unwrap();
        assert_eq!(inside.hunter, "0x00020101 [3 -4 5]");
    }

    #[test]
    fn the_trial_lists_distinct_landing_cells_and_takes_the_exact_one_requested() {
        let portals = world(&[
            ("Hall", "0x00030009", "0x00020101"),
            ("Hall Portal", "0x00030009", "0x00040101"),
        ]);
        let error = Dungeon::choose(&portals, "hall", true).err().unwrap();
        assert!(error.contains("0x00020101, 0x00040101"), "{error}");
        let hall = Dungeon::choose(&portals, "0x00040101", true).unwrap();
        assert_eq!(hall.target, "0x00040101");
        assert_eq!(hall.block, 4);
    }

    #[test]
    fn the_trial_keeps_command_separators_and_invalid_coordinates_out_of_chat() {
        let mut portals = world(&[
            ("Hall;@heal", "0x00030009", "0x00040101"),
            ("Château", "0x00030100", "0x00070101"),
            ("Lake", "0x00030009", "0x00080101"),
        ]);
        let hall = Dungeon::choose(&portals, "Hall;@heal", true).unwrap();
        assert_eq!(hall.target, "0x00040101");
        assert!(Dungeon::choose(&portals, "Château", true).is_err());
        assert!(Dungeon::choose(&portals, "Château", false).is_ok());
        assert!(Dungeon::choose(&portals, "0x00040101;@heal", false).is_err());
        portals = PortalStore::from_text(&portals.to_text().replace("3.000 -4.000", "NaN -4.000"))
            .unwrap();
        assert!(Dungeon::choose(&portals, "Lake", false).is_err());
    }
}
