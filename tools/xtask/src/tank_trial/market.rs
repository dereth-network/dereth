//! Five merchants in Eastham or across Holtburg and Eastham. The character
//! starts with two swords matching one Sell rule and cash for one note.

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

pub(super) fn prepare(dir: &Path, route: Route) -> Result<String, String> {
    let profiles = dir.join("client/settings/plugin-data/network.dereth.tank/profiles");
    fs::create_dir_all(&profiles).map_err(|e| e.to_string())?;
    let profile = if route == Route::Loot {
        concat!(
            "UTL\r\n1\r\n2\r\n",
            "Melee weapons\r\n\r\n0;3;7\r\n3\r\n1\r\n",
            "Missile weapons\r\n\r\n0;3;7\r\n3\r\n9\r\n"
        )
        .to_owned()
    } else {
        let requirement = "^(Short|Long) Sword$\r\n1\r\n";
        format!(
            "UTL\r\n1\r\n1\r\nSword\r\n\r\n0;3;1\r\n{}\r\n{requirement}",
            requirement.len()
        )
    };
    fs::write(profiles.join("market.utl"), profile).map_err(|e| e.to_string())?;
    let equipment = if route.hunts() {
        "@ci 42662;@ci 27326;"
    } else {
        ""
    };
    Ok(format!(
        "@ci 352;@ci 351;{equipment}{}@teleloc 0xCE95002A [125 43 20.005] 1 0 0 0",
        "@ci 273 25000;".repeat(13)
    ))
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Route {
    Eastham,
    Towns,
    Hunt,
    Loot,
}

const SETUP: &str = concat!(
    "/tank set EnableCombat false;/tank set EnableBuffing false;",
    "/tank profile market.utl;"
);

const EASTHAM: &str = concat!(
    "/tank vendor keep Long Sword;",
    "/tank vendor notes Getram the Armorer;",
    "/tank buy 50 Prismatic Taper @ Belbeca the Archmage;",
    "/tank buy 10 Lead Scarab @ Belbeca the Archmage;/tank buy 450 Arrow @ Bowyer Bronwin;"
);

impl Route {
    pub(super) fn hunts(self) -> bool {
        matches!(self, Self::Hunt | Self::Loot)
    }

    /// Register the remote merchants before the trip. The test uses
    /// ordinary saved shop choices across logout and no admin travel
    /// after the shopper starts.
    pub(super) fn register(self) -> Option<String> {
        (self != Self::Eastham)
            .then(|| format!("{SETUP}{EASTHAM}@teleloc 0xA9B40016 [64 125 66.005] 1 0 0 0"))
    }

    pub(super) fn start(self) -> String {
        let (seller, healer, setup) = match self {
            Self::Eastham => (
                "Rundiscar the Weaponsmith",
                "Sodyla Thurmad the Healer",
                EASTHAM,
            ),
            Self::Towns | Self::Hunt | Self::Loot => (
                "Sedor Wystan the Blacksmith",
                "Thelnoth Cort the Healer",
                "",
            ),
        };
        let action = if self.hunts() {
            let loot = if self == Self::Loot {
                "/tank set EnableLooting true;/tank set SellNewLootOnly true;"
            } else {
                "/tank set EnableLooting false;"
            };
            format!(
                "/tank set CombatStyle 2h;/tank set EnableCombat true;{loot}\
                      /tank set FullRestockTrip true;/tank hunt Tusker Barracks"
            )
        } else {
            "/tank vendor".to_owned()
        };
        format!(
            "/tank monitor on;{SETUP}/tank vendor sell {seller};/tank vendor set {healer};\
             /tank buy 5 Stamina Tincture;{setup}/tank notes 250000 25000;{action}"
        )
    }

    fn origin(self) -> &'static str {
        match self {
            Self::Eastham => "0xCE95, 125, 43",
            Self::Towns => "0xA9B4, 64, 125",
            Self::Hunt | Self::Loot => "0x5A48",
        }
    }
}

/// Read the inventory independently of Tank's counters once the trip has ended.
pub(super) fn observer(dir: &Path, route: Route) -> Result<PathBuf, String> {
    let path = dir.join("market");
    fs::create_dir(&path).map_err(|e| e.to_string())?;
    fs::write(
        path.join("plugin.toml"),
        r#"id = "network.dereth.trial-market"
name = "Trial inventory"
version = "1.0.0"
api = "0.17"
entry = "main.lua"
contexts = ["world"]
[permissions]
"plugins.call" = "Checks the shopping trip and the patrol."
$DRINK
[capabilities]
required = ["status"]
"#
        .replace(
            "$DRINK",
            if route.hunts() {
                r#""act.interactive" = "Drinks a tincture in the disposable dungeon trial.""#
            } else {
                ""
            },
        ),
    )
    .map_err(|e| e.to_string())?;
    fs::write(
        path.join("main.lua"),
        include_str!("market.lua")
            .replace("$ORIGIN", route.origin())
            .replace("$HUNT", &route.hunts().to_string())
            .replace("$LOOT", &(route == Route::Loot).to_string()),
    )
    .map_err(|e| e.to_string())?;
    Ok(path)
}

pub(super) fn check(dir: &Path, last: &Value) -> Result<(), String> {
    let report = fs::read_to_string(
        dir.join("client/settings/plugin-data/network.dereth.trial-market/result.txt"),
    )
    .map_err(|e| format!("the town trip did not finish: {e}"))?;
    println!("After the market trip: {report}");
    if !verified(&report, last) {
        return Err("the town trip did not fill the order and return with the reserve".into());
    }
    Ok(())
}

fn verified(report: &str, last: &Value) -> bool {
    let expected = report
        .rsplit_once(", new weapons sold ")
        .map_or(Some(1), |(_, count)| count.parse::<u64>().ok());
    report.starts_with("ready:")
        && last["vendor_trips"] == 1
        && expected.is_some_and(|n| n > 0 && last["sold"] == n)
        && last["notes"] == 1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_loot_trip_requires_a_sale_for_each_missing_drop_and_no_extra_sales() {
        let mut last = serde_json::json!({"vendor_trips":1, "sold":1, "notes":1});
        assert!(verified("ready: supplies and spare", &last));
        assert!(!verified(
            "ready: supplies and spares, new weapons sold 0",
            &last
        ));
        let two = "ready: supplies and spares, new weapons sold 2";
        assert!(!verified(two, &last));
        last["sold"] = 2.into();
        assert!(verified(two, &last));
        assert!(!verified(
            "ready: supplies and spares, new weapons sold 1",
            &last
        ));
        assert!(!verified("missing spare, new weapons sold 2", &last));
    }

    #[test]
    fn two_town_trip_uses_saved_shops_and_no_admin_travel() {
        let setup = Route::Towns.register().unwrap();
        assert!(setup.contains("/tank vendor notes Getram the Armorer;"));
        assert!(setup.contains("/tank vendor keep Long Sword;"));
        assert!(setup.contains("Prismatic Taper @ Belbeca the Archmage;"));
        assert!(setup.contains("Arrow @ Bowyer Bronwin;"));
        assert!(!setup.split(';').any(|command| command == "/tank vendor"));
        let trip = Route::Towns.start();
        assert!(!trip.split(';').any(|command| command.starts_with('@')));
        assert!(trip.contains("/tank vendor sell Sedor Wystan the Blacksmith;"));
        assert!(trip.contains("/tank vendor set Thelnoth Cort the Healer;"));
        assert!(!trip.contains("Getram") && !trip.contains("Belbeca") && !trip.contains("Bronwin"));
        assert!(trip.ends_with("/tank vendor"));
        assert!(!trip.contains("/tank vendor keep"));
        let hunt = Route::Hunt.start();
        assert!(!hunt
            .split(';')
            .any(|command| command.starts_with('@') || command == "/tank vendor"));
        assert!(hunt.ends_with("/tank set FullRestockTrip true;/tank hunt Tusker Barracks"));
        let loot = Route::Loot.start();
        assert!(loot.contains("/tank set EnableLooting true;/tank set SellNewLootOnly true;"));
        assert!(loot.ends_with("/tank set FullRestockTrip true;/tank hunt Tusker Barracks"));
        assert!(Route::Eastham.register().is_none());
        assert!(Route::Eastham.start().contains(EASTHAM));
    }
}
