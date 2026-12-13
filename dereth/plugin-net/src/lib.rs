//! Plugins' HTTPS for the desktop client and the retail client's host: off the frame's thread, to
//! public addresses only, straight, with no redirect followed; and the bus between a player's
//! clients on this machine, over loopback datagrams.
//!
//! Each request runs on a thread of its own, off the frame's ([`ThreadNet`]); only to addresses on
//! the public internet, straight, with no proxy ([`PublicOnly`]); no redirect followed, 30 seconds
//! at most, and an answer's body under the plugin host's cap ([`fetch`]). What a plugin may ask
//! for (https only, to its manifest's domains, with its permission, a few at a time) is the plugin
//! host's to check before a request gets here.
//!
//! The bus (`peers.local`, [`peers`]) lists each client's loopback port in a folder the clients
//! share.
//!
//! **Depends on** the plugin host (`dereth-plugin-host`) for its requests, answers and cap, and
//! its messages between clients; the plugin API (`dereth-plugin-api`) for a message's JSON.
//! **Used by** the desktop client (`dereth-client`) and the retail client's host
//! (`dereth-plugin-host-retail`).
//!
//! **Must never** reach an address on this machine or a private network with a plugin's request,
//! go through a proxy, or follow a redirect; nor send the bus's messages anywhere but this
//! machine's loopback address; nor be built for the browser, which makes a plugin's requests and
//! its bus its own way.

use dereth_plugin_host::{HttpRequest, HttpResponse, PluginNet};

pub mod peers;

/// HTTPS off the frame's thread: each request on a thread of its own, its answer collected at a
/// later frame.
#[derive(Debug)]
pub struct ThreadNet {
    user_agent: &'static str,
    tx: std::sync::mpsc::Sender<(i64, Result<HttpResponse, String>)>,
    rx: std::sync::mpsc::Receiver<(i64, Result<HttpResponse, String>)>,
}

impl ThreadNet {
    /// Transfers whose requests carry `user_agent`.
    #[must_use]
    pub fn new(user_agent: &'static str) -> Self {
        let (tx, rx) = std::sync::mpsc::channel();
        Self { user_agent, tx, rx }
    }
}

/// The system's resolver, keeping only the addresses on the public internet: a plugin's request
/// never reaches this machine or a private network, whatever its host name resolves to, and the
/// connection is made to the address checked.
#[derive(Debug, Default)]
pub struct PublicOnly(ureq::unversioned::resolver::DefaultResolver);

impl ureq::unversioned::resolver::Resolver for PublicOnly {
    fn resolve(
        &self,
        uri: &ureq::http::Uri,
        config: &ureq::config::Config,
        timeout: ureq::unversioned::transport::NextTimeout,
    ) -> Result<ureq::unversioned::resolver::ResolvedSocketAddrs, ureq::Error> {
        let all = self.0.resolve(uri, config, timeout)?;
        let mut out = self.empty();
        for a in all
            .iter()
            .filter(|a| dereth_plugin_host::net::is_public_address(a.ip()))
        {
            out.push(*a);
        }
        if out.is_empty() {
            return Err(ureq::Error::Io(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                "the host resolves only to addresses of this machine or a private network",
            )));
        }
        Ok(out)
    }
}

/// The client that makes a request, carrying `user_agent`: a plugin's (`public_only`) reaches only
/// addresses on the public internet, straight, with no proxy.
#[must_use]
pub fn agent(user_agent: &str, public_only: bool) -> ureq::Agent {
    let mut config = ureq::Agent::config_builder()
        .user_agent(user_agent)
        .timeout_global(Some(std::time::Duration::from_secs(30)))
        .http_status_as_error(false)
        .max_redirects(0);
    if public_only {
        // Straight to the address checked: a proxy would resolve the host itself.
        config = config.proxy(None);
    }
    let config = config.build();
    if public_only {
        ureq::Agent::with_parts(
            config,
            ureq::unversioned::transport::DefaultConnector::default(),
            PublicOnly::default(),
        )
    } else {
        config.into()
    }
}

/// One request, made now, carrying `user_agent`; a plugin's (`public_only`) reaches only addresses
/// on the public internet.
///
/// # Errors
/// The request was not made or its answer did not arrive: why.
pub fn fetch(r: &HttpRequest, user_agent: &str, public_only: bool) -> Result<HttpResponse, String> {
    let agent = agent(user_agent, public_only);
    let result = match (r.method.as_str(), &r.body) {
        ("GET", _) => {
            let mut q = agent.get(&r.url);
            for (k, v) in &r.headers {
                q = q.header(k, v);
            }
            q.call()
        }
        ("DELETE", _) => {
            let mut q = agent.delete(&r.url);
            for (k, v) in &r.headers {
                q = q.header(k, v);
            }
            q.call()
        }
        (m, body) => {
            let mut q = if m == "PUT" {
                agent.put(&r.url)
            } else {
                agent.post(&r.url)
            };
            for (k, v) in &r.headers {
                q = q.header(k, v);
            }
            q.send(body.clone().unwrap_or_default())
        }
    };
    let mut resp = result.map_err(|e| e.to_string())?;
    let content_type = resp
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned);
    let body = resp
        .body_mut()
        .with_config()
        // The reader refuses a body as long as its limit: one more lets exactly the cap through.
        .limit(dereth_plugin_host::net::MAX_BODY as u64 + 1)
        .read_to_vec()
        .map_err(|e| e.to_string())?;
    Ok(HttpResponse {
        status: resp.status().as_u16(),
        content_type,
        body,
    })
}

impl PluginNet for ThreadNet {
    fn start(&mut self, id: i64, request: HttpRequest) {
        let tx = self.tx.clone();
        let user_agent = self.user_agent;
        let spawned = std::thread::Builder::new()
            .name("plugin-https".into())
            .spawn(move || {
                let _ = tx.send((id, fetch(&request, user_agent, true)));
            });
        if let Err(e) = spawned {
            let _ = self.tx.send((id, Err(e.to_string())));
        }
    }

    fn poll(&mut self) -> Vec<(i64, Result<HttpResponse, String>)> {
        self.rx.try_iter().collect()
    }
}
