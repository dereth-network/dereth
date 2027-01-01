//! How each month of a world says its data files are made: its `restore.toml`, or, for a month whose
//! files are a base pair as it is, that pair's iterations ([`lineage::pair_of`]).

use std::path::Path;

use dereth_dat::PairIterations;
use dereth_pack::lineage;
use dereth_pack::store::DiskStore;
use dereth_restore::image::Image;
use dereth_restore::recipe::{Recipe, Step, BUILD};
use serde_json::{json, Value};
use sha2::{Digest as _, Sha256};

/// What a month's files are made from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Makes {
    pub pair: PairIterations,
    /// How its files are made over the pair; nothing when they are the pair.
    pub recipe: Option<Recipe>,
    /// A name for just these files, the same on every computer: the digest of the recipe and what
    /// is made of one now ([`BUILD`]), or the pair's iterations where there is none.
    pub digest: String,
}

impl Makes {
    /// What the layer whose files are in the folder `dir` says of its month's files, in a world whose
    /// first month is that of the world file `base`.
    ///
    /// # Errors
    /// A layer that names no pair, and files that don't read.
    pub fn read(dir: &Path, base: &Path) -> Result<Self, String> {
        let path = dir.join("restore.toml");
        let recipe = match std::fs::read_to_string(&path) {
            Ok(text) => {
                let value: Value =
                    toml::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
                Some(Recipe::from_json(&value).map_err(|e| format!("restore.toml: {e}"))?)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(format!("{}: {e}", path.display())),
        };
        let pair = lineage::pair_of(&DiskStore, dir, base).map_err(|e| e.to_string())?;
        let pair = pair.ok_or("it's unknown which DAT files it used")?;
        let digest = match &recipe {
            Some(recipe) => format!("{}-{BUILD}", digest(recipe)),
            None => format!("{}-{}", pair.portal, pair.cell),
        };
        Ok(Self {
            pair,
            recipe,
            digest,
        })
    }
}

/// The digest of `recipe` as a world's release names it: of its JSON with no spaces and its keys in
/// order, under a line that says what it is.
fn digest(recipe: &Recipe) -> String {
    let files = recipe.files.iter().map(|(name, file)| {
        let steps: Vec<String> = file.steps.iter().map(step).collect();
        let base = file.base;
        format!(
            r#""{name}":{{"base":{base},"steps":[{}]}}"#,
            steps.join(",")
        )
    });
    let text = format!("{{{}}}", files.collect::<Vec<_>>().join(","));
    let mut hash = Sha256::new();
    hash.update("dereth-world-restore 1\n");
    hash.update(text);
    hash.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

/// `step` as JSON, its keys in order.
fn step(step: &Step) -> String {
    // Written by hand: in what order a JSON library keeps keys is for whoever builds it to say.
    let from = |what: &str, all: Value, from: &str| {
        let from = json!(from);
        if what < "from" {
            format!(r#"{{"{what}":{all},"from":{from}}}"#)
        } else {
            format!(r#"{{"from":{from},"{what}":{all}}}"#)
        }
    };
    match step {
        Step::Whole { capture, removes } => {
            format!(r#"{{"removes":{removes},"whole":{}}}"#, json!(capture))
        }
        Step::Partial(capture) => format!(r#"{{"partial":{}}}"#, json!(capture)),
        Step::Adds(capture) => format!(r#"{{"adds":{}}}"#, json!(capture)),
        Step::UpTo { iteration, held } => {
            format!(r#"{{"held":{},"up_to":{iteration}}}"#, json!(held))
        }
        Step::Records { ids, from: f } => from("records", json!(ids), f),
        Step::BaseRecords(ids) => format!(r#"{{"base_records":{}}}"#, json!(ids)),
        Step::Landblocks { blocks, from: f } => from("landblocks", json!(blocks), f),
        Step::Swaps { swaps, blocks } => {
            format!(r#"{{"blocks":{},"swaps":{}}}"#, json!(blocks), json!(swaps))
        }
        Step::RegionSwaps(swaps) => format!(r#"{{"swaps":{}}}"#, json!(swaps)),
        Step::TerrainPalettes { types, from: f } => from("terrain_palettes", json!(types), f),
        Step::TerrainTextures { types, from: f } => from("terrain_textures", json!(types), f),
        Step::AddSpells { ids, from: f } => from("add_spells", json!(ids), f),
        Step::TakeSpells { ids, from: f } => from("take_spells", json!(ids), f),
        Step::TakeSets { ids, from: f } => from("take_sets", json!(ids), f),
        Step::TakeTemplates { from: f } => from("take_templates", json!(true), f),
        Step::LayoutPicture {
            layout,
            picture,
            becomes,
        } => format!(r#"{{"becomes":{becomes},"layout":{layout},"picture":{picture}}}"#),
        Step::Image(Image {
            id,
            url,
            sha256,
            cut,
            or,
        }) => {
            let cut = cut.map_or_else(String::new, |c| format!(r#""cut":{},"#, json!(c)));
            let (sha256, url) = (json!(sha256), json!(url));
            format!(r#"{{{cut}"image":{id},"or":{or},"sha256":{sha256},"url":{url}}}"#)
        }
    }
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: how the editor reads a month's recipe)
    use dereth_dat::testing::ScratchDir;

    use super::*;

    const EVERY: &str = r#"
[portal]
base = 2112
steps = [
  { whole = "portal-1999-10-09" },
  { terrain_palettes = [0, 21], from = "portal-2002-01-03" },
  { terrain_textures = [0, 21], from = "portal-2002-01-03" },
  { take_spells = [47], from = "portal-2002-06-28" },
  { take_sets = [84], from = "portal-2012-03-01" },
  { take_templates = true, from = "portal-2002-01-03" },
  { image = 0x06006EBC, url = "https://a.example/b.jpg", sha256 = "IMAGE", cut = [80, 60, 640, 480], or = 0x0600610F },
  { image = 0x06006EBD, url = "https://a.example/c.jpg", sha256 = "IMAGE", or = 0x0600610F },
  { add_spells = [21], from = "portal-2006-01-01" },
  { swaps = [[0x120000A5, 0x12000223], [0x05000001, 0x05000002]] },
]

[cell]
base = 1593
steps = [
  { whole = "cell-1999-10-09", removes = true },
  { partial = "cell-1999-10-31" },
  { adds = "cell-2000-02-29" },
  { up_to = 52, held = ["cell-2005-08-17", "cell-1999-10-09"] },
  { records = [0x01001932], from = "cell-1999-10-31" },
  { base_records = [0xB54AFFFE] },
  { landblocks = [0x7200], from = "cell-2003-08-15" },
  { swaps = [[0x01002866, 0x01001777]], blocks = [0x905C] },
]

[local]
base = 994
steps = [
  { layout = 0x21000001, picture = 0x06006EBC, becomes = 0x0600610F },
]
"#;

    /// A layer's folder with [`EVERY`] step there is.
    fn every(name: &str) -> (ScratchDir, Makes) {
        let dir = ScratchDir::new(name).unwrap();
        let text = EVERY.replace("IMAGE", &"a7".repeat(32));
        std::fs::write(dir.path().join("restore.toml"), text).unwrap();
        let makes = Makes::read(dir.path(), &dir.path().join("world.toml")).unwrap();
        (dir, makes)
    }

    #[test]
    fn a_month_says_what_it_is_made_from() {
        let (_dir, makes) = every("dats-recipe");
        let pair = PairIterations {
            portal: 2112,
            cell: 1593,
            local: Some(994),
        };
        assert_eq!(makes.pair, pair);
        let captures = makes.recipe.as_ref().unwrap().captures();
        assert_eq!(
            captures.into_iter().collect::<Vec<_>>(),
            [
                "cell-1999-10-09",
                "cell-1999-10-31",
                "cell-2000-02-29",
                "cell-2003-08-15",
                "cell-2005-08-17",
                "portal-1999-10-09",
                "portal-2002-01-03",
                "portal-2002-06-28",
                "portal-2006-01-01",
                "portal-2012-03-01",
            ]
        );
    }

    #[test]
    fn a_recipes_digest_is_that_of_its_json_with_every_key_in_order() {
        let (_dir, makes) = every("dats-digest");
        let json = concat!(
            r#"{"cell":{"base":1593,"steps":[{"removes":true,"whole":"cell-1999-10-09"},"#,
            r#"{"partial":"cell-1999-10-31"},{"adds":"cell-2000-02-29"},"#,
            r#"{"held":["cell-2005-08-17","cell-1999-10-09"],"up_to":52},"#,
            r#"{"from":"cell-1999-10-31","records":[16783666]},{"base_records":[3041591294]},"#,
            r#"{"from":"cell-2003-08-15","landblocks":[29184]},"#,
            r#"{"blocks":[36956],"swaps":[[16787558,16783223]]}]},"#,
            r#""local":{"base":994,"steps":[{"becomes":100688143,"layout":553648129,"picture":100691644}]},"#,
            r#""portal":{"base":2112,"steps":[{"removes":false,"whole":"portal-1999-10-09"},"#,
            r#"{"from":"portal-2002-01-03","terrain_palettes":[0,21]},"#,
            r#"{"from":"portal-2002-01-03","terrain_textures":[0,21]},"#,
            r#"{"from":"portal-2002-06-28","take_spells":[47]},"#,
            r#"{"from":"portal-2012-03-01","take_sets":[84]},"#,
            r#"{"from":"portal-2002-01-03","take_templates":true},"#,
            r#"{"cut":[80,60,640,480],"image":100691644,"or":100688143,"sha256":"IMAGE","url":"https://a.example/b.jpg"},"#,
            r#"{"image":100691645,"or":100688143,"sha256":"IMAGE","url":"https://a.example/c.jpg"},"#,
            r#"{"add_spells":[21],"from":"portal-2006-01-01"},"#,
            r#"{"swaps":[[301990053,301990435],[83886081,83886082]]}]}}"#,
        );
        let json = json.replace("IMAGE", &"a7".repeat(32));
        let hash = Sha256::digest(format!("dereth-world-restore 1\n{json}"));
        let hash: String = hash.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(makes.digest, format!("{hash}-{BUILD}"));
        // What it is written from is what it was read from.
        let again = Recipe::from_json(&serde_json::from_str(&json).unwrap()).unwrap();
        assert_eq!(Some(again), makes.recipe);
    }

    #[test]
    fn what_a_later_versions_recipe_says_is_told_and_not_passed_over() {
        let dir = ScratchDir::new("dats-later").unwrap();
        let of = |text: String| {
            std::fs::write(dir.path().join("restore.toml"), text).unwrap();
            Makes::read(dir.path(), &dir.path().join("world.toml")).unwrap_err()
        };
        assert_eq!(
            of(EVERY.replace("adds =", "paints =")),
            "restore.toml: this version doesn't know step 3 of the cell file (paints)"
        );
        // Nor one of a kind it knows that says more.
        assert_eq!(
            of(EVERY.replace("removes = true", "removes = true, but = [1]")),
            "restore.toml: this version doesn't know step 1 of the cell file (but)"
        );
        assert_eq!(
            of(EVERY.replace("[local]", "[music]")),
            "restore.toml: this version doesn't know the data file music, only portal, cell, local"
        );
    }

    #[test]
    fn a_month_without_a_recipe_is_its_pair_as_it_is() {
        let dir = ScratchDir::new("dats-pair").unwrap();
        assert!(Makes::read(dir.path(), &dir.path().join("world.toml")).is_err());
        let patch = "id = \"x\"\nportal_iteration = 2072\ncell_iteration = 982\n";
        std::fs::write(dir.path().join("patch.toml"), patch).unwrap();
        let makes = Makes::read(dir.path(), &dir.path().join("world.toml")).unwrap();
        assert_eq!((makes.pair.portal, makes.pair.cell), (2072, 982));
        assert!(makes.recipe.is_none());
    }
}
