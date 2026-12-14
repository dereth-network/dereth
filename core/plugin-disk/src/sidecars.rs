//! Programs that connect as plugins, as a product's plugin host takes them: the attach point's
//! arrivals, and the host's own facts for each one's welcome.

use dereth_plugin_host::{HostConfig, Package};

/// The programs the player starts that connect as plugins: each arrives, and runs, as it proves
/// the token of the endpoint file. The endpoint file is removed with it.
#[derive(Debug)]
pub struct Sidecars(pub dereth_plugin_process::AttachPoint);

impl dereth_plugin_host::PluginArrivals for Sidecars {
    fn arrived(&mut self) -> Vec<Result<Package, String>> {
        let mut out = Vec::new();
        while let Some(a) = self.0.poll_now() {
            let failed = a.is_err();
            out.push(a);
            if failed {
                break;
            }
        }
        out
    }
}

/// What a host under `config` says of itself in each welcome.
#[must_use]
pub fn host_facts(config: &HostConfig) -> dereth_plugin_process::HostFacts {
    dereth_plugin_process::HostFacts {
        game: dereth_plugin_api::Game::Dereth.name().to_owned(),
        host_name: config.name.clone(),
        host_version: config.version.clone(),
        capabilities: config.backings(),
        unavailable: config.unavailable.iter().map(|s| (*s).to_owned()).collect(),
        facts: config.facts.iter().map(|s| (*s).to_owned()).collect(),
    }
}
