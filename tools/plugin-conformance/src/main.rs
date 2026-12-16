//! `dereth-plugin-conformance`: runs the conformance cases on a host's fixture in a process of its
//! own, lists the cases, or checks a report ([`dereth_plugin_conformance::cli`]).

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    std::process::exit(dereth_plugin_conformance::cli::main(&args));
}
