//! A Lua engine built from its layers' files alone: the Luau engine running the bindings every game
//! shares (`base.lua`), Dereth's layer over them (`dereth.lua`) and the libraries for UtilityBelt's
//! scripts (`ubscript/`), each read from `core/plugin-lua/src` as the test runs rather than built
//! into the engine, passes every Lua case of the Core and UI profiles. A copy of the shared
//! bindings changed in one line changes what a case prints, so what ran is what was read.

use dereth_plugin_lua::{Bindings, LuauEngine};
use dereth_testkit::behaviours::note_asserted;
use dereth_testkit::conformance::{case, cases, run_on, workspace_root, Verdict};

dereth_testkit::scenarios! {
    scenario_the_lua_layers_read_from_their_files_run_alone_and_pass_the_core_and_ui_cases => the_lua_layers_read_from_their_files_run_alone_and_pass_the_core_and_ui_cases ["plugins.host.the-lua-layers-read-from-their-files-run-alone-and-pass-the-core-and-ui-cases"],
}

/// The host's libraries written in Lua, by the name `require` gives each, and the file that holds
/// it (under `core/plugin-lua/src`).
const LIBRARIES: &[(&str, &str)] = &[
    ("dereth.ubscript", "ubscript/base.lua"),
    ("dereth.ubscript.enums", "ubscript/enums.lua"),
    ("dereth.ubscript.actions", "ubscript/actions.lua"),
    ("dereth.ubscript.world", "ubscript/world.lua"),
    ("dereth.ubscript.views", "ubscript/views.lua"),
    ("dereth.ubscript.modules", "ubscript/modules.lua"),
];

/// The Lua engine's `<file>`, read from `core/plugin-lua/src`, kept for the length of the run.
fn layer(file: &str) -> &'static str {
    let path = workspace_root().join("core/plugin-lua/src").join(file);
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    Box::leak(text.into_boxed_str())
}

/// An engine running the layers as read, its shared bindings `base`.
fn engine_from_files(base: &'static str) -> LuauEngine {
    let libraries: Vec<(&'static str, &'static str)> = LIBRARIES
        .iter()
        .map(|(name, file)| (*name, layer(file)))
        .collect();
    LuauEngine::from_layers(
        base,
        Bindings {
            name: "dereth",
            layer: layer("dereth.lua"),
            libraries: Box::leak(libraries.into_boxed_slice()),
        },
    )
}

fn the_lua_layers_read_from_their_files_run_alone_and_pass_the_core_and_ui_cases() {
    let engine = engine_from_files(layer("base.lua"));
    let mut ran = 0;
    let mut failed = Vec::new();
    for profile in ["core", "ui"] {
        // A compiled case's plugin runs on the WebAssembly engine, not the Lua one.
        for case in cases(profile)
            .into_iter()
            .filter(|c| !c.dir.join("plugin.wasm").exists())
        {
            ran += 1;
            let run = run_on(&case, Some(Box::new(engine)));
            if !run.passed() {
                failed.push(format!("{}: {:?}", run.case, run.verdict));
            }
        }
    }
    assert!(failed.is_empty(), "{}", failed.join("\n"));
    assert!(ran > 60, "only {ran} Lua cases in Core and UI");

    // The engine runs the text it was given: the shared bindings with every printed line marked
    // print the mark.
    let marked = layer("base.lua").replacen(
        "hostcall(\"console.print\", table.concat(",
        "hostcall(\"console.print\", \"marked \" .. table.concat(",
        1,
    );
    assert_ne!(marked, layer("base.lua"), "the line to mark is there");
    let run = run_on(
        &case("core", "timers"),
        Some(Box::new(engine_from_files(Box::leak(
            marked.into_boxed_str(),
        )))),
    );
    let Verdict::Fail(diffs) = &run.verdict else {
        panic!("a marked copy of the shared bindings ran as the engine's own: {run:?}");
    };
    assert!(
        diffs.iter().any(|d| d.contains("marked ")),
        "{}",
        diffs.join("\n")
    );
    note_asserted(
        "plugins.host.the-lua-layers-read-from-their-files-run-alone-and-pass-the-core-and-ui-cases",
    );
}
