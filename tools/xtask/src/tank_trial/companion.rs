//! Orders sent to the trial hunter by the independent support client.
use std::fmt::Write;
use std::fs;
use std::path::Path;

use serde_json::Value;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Suit {
    Basic,
    Full,
}

impl Suit {
    fn spells(self) -> &'static [u32] {
        match self {
            Self::Basic => &[1, 1355, 1379],
            // Level VI attributes, regeneration, three defenses,
            // armor and resistance to seven damage types.
            Self::Full => &[
                1337, 1360, 1384, 1408, 1432, 1456, 164, 188, 211, 244, 255, 273, 1317, 514, 1029,
                1041, 1077, 1096, 1120, 1144,
            ],
        }
    }

    pub(super) fn prepare(self, place: &str) -> String {
        // A long hunt can need hundreds of casts. Keep the stationary
        // companion supplied while the hunter still spends its own stock.
        let mut prep = String::from("@safecomps on;@ci 2472;@ci 15268;@ci 20631 200;");
        prep.push_str(match self {
            Self::Basic => "@ci 691 100;",
            Self::Full => "@ci 15270;@ci 690 100;",
        });
        for spell in self.spells() {
            write!(prep, "@addspell {spell};").unwrap();
        }
        // A post by an entrance can stand among the entrance's guards, and the bot does not
        // fight: they are cleared once, and come back slower than a trial runs.
        format!("{prep}@teleloc {place} 1 0 0 0;@smite all")
    }

    pub(super) fn list(self) -> String {
        self.spells()
            .iter()
            .map(u32::to_string)
            .collect::<Vec<_>>()
            .join(", ")
    }

    // The smaller case supplies a known minimum. In the long case
    // Tank has to learn the entire set without any hints or tells.
    pub(super) fn settings(self) -> &'static str {
        match self {
            Self::Basic => "/tank set BuffbotMinimum 3;/tank set BuffbotQuietSeconds 5;",
            Self::Full => "/tank set BuffbotQuietSeconds 5;",
        }
    }

    fn expected(self, request: u64) -> usize {
        let total = self.spells().len();
        match request {
            2 => total / 2,
            3 => total - total / 2,
            _ => total,
        }
    }

    pub(super) fn check(self, dir: &Path, last: &Value) -> Result<(), String> {
        let receipts = dir.join("bot/client/settings/plugin-data/network.dereth.trial-silent");
        let arrivals = dir.join("client/settings/plugin-data/network.dereth.trial-refresh");
        let visits = last["buff_visits"].as_u64().unwrap_or_default();
        let total = self.spells().len();
        if visits < 2 || last["bot_buffs"] != total as u64 * visits {
            return Err(format!(
                "expected {total} applied buffs on each visit, including the retry"
            ));
        }
        // A later renewal requires its own evidence even when
        // several requests were made in a single long session.
        for n in 1..=visits + 1 {
            let expected = self.expected(n);
            let receipt = fs::read_to_string(receipts.join(format!("order-{n}.txt")));
            if receipt.as_deref().ok().and_then(|v| v.parse().ok()) != Some(expected) {
                return Err(format!(
                    "expected {expected} casts on request {n}, got {receipt:?}"
                ));
            }
        }
        if receipts.join(format!("order-{}.txt", visits + 2)).exists() {
            return Err("the companion received an extra request".into());
        }
        let mut n = 1;
        loop {
            let path = arrivals.join(format!("arrival-{n}.txt"));
            if n > visits && !path.exists() {
                break;
            }
            let seen = fs::read_to_string(path);
            if seen.as_deref().ok() != Some("complete") {
                return Err(format!(
                    "expected all {total} buffs at dungeon entry {n}, got {seen:?}"
                ));
            }
            n += 1;
        }
        println!(
            "All {total} spells were active on {} dungeon entries.",
            n - 1
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_interrupted_visit_must_deliver_two_disjoint_halves_before_normal_renewals_resume() {
        for (suit, orders) in [(Suit::Basic, [3, 1, 2, 3]), (Suit::Full, [20, 10, 10, 20])] {
            assert_eq!([1, 2, 3, 4].map(|n| suit.expected(n)), orders);
            let ids = suit
                .spells()
                .iter()
                .collect::<std::collections::BTreeSet<_>>();
            assert_eq!(ids.len(), orders[0]);
            let prep = suit.prepare("here");
            assert!(prep.contains("@safecomps on;"));
            for id in ids {
                assert!(prep.contains(&format!("@addspell {id};")));
            }
        }
        assert!(!Suit::Full.settings().contains("Minimum"));
    }
}
