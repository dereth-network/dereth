//! A maintainer's GitHub token, for trying a draft before it is published.
//!
//! With a token in [`TOKEN_VAR`] when the launcher starts, every GitHub release it reads (its own
//! update, the programs it fetches, a world's releases, art packs) is read with the token, and it
//! takes the newest of every release the token sees, drafts and pre-releases included
//! ([`Channel::Drafts`]). A draft's files have no download address on its page, so then every file
//! of a release is downloaded through the releases API's address for it. Unset, nothing changes.
//!
//! The token goes to GitHub's API alone, over HTTPS: the launcher's requests are made through
//! [`Access::get`], which adds it to a request of the API ([`Access::is_api`]) and to nothing else,
//! and only on an agent that drops it on a redirect (GitHub sends a file's download to its storage
//! host), which is ureq's default. It is never printed, logged, written or shown: [`Token`]'s
//! `Debug` hides it, and the page is told only that drafts are on. No program the launcher starts
//! is given it but the launcher itself: its restart after it updates, and a hosted world's
//! supervisor ([`crate::spawn`]).

use std::sync::OnceLock;

use dereth_launch::releases::Channel;
use ureq::config::RedirectAuthHeaders;
use ureq::http::Uri;
use ureq::typestate::WithoutBody;
use ureq::RequestBuilder;

/// The environment variable a maintainer's GitHub token is read from.
pub const TOKEN_VAR: &str = "DERETH_GITHUB_TOKEN";

/// GitHub's API, the one place the token is sent.
pub const API: &str = "https://api.github.com";

/// A GitHub token. It is sent in the `Authorization` header of a request of the API and nowhere
/// else; `Debug` does not show it.
pub struct Token(String);

impl std::fmt::Debug for Token {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Token(hidden)")
    }
}

/// How the launcher reaches GitHub: with a token or without, and where its API is.
#[derive(Debug)]
pub struct Access {
    token: Option<Token>,
    /// The API's scheme, host and port: GitHub's, but for a test's own server.
    api: (String, String, u16),
}

/// The scheme, host and port of `uri`, the port the scheme's own when it names none; `None` for
/// an address with a user in it, or none of those.
fn origin(uri: &Uri) -> Option<(String, String, u16)> {
    let authority = uri.authority()?;
    if authority.as_str().contains('@') {
        return None;
    }
    let scheme = uri.scheme_str()?.to_ascii_lowercase();
    let port = authority.port_u16().or(match scheme.as_str() {
        "https" => Some(443),
        "http" => Some(80),
        _ => None,
    })?;
    Some((scheme, authority.host().to_ascii_lowercase(), port))
}

impl Access {
    /// Access with `token` (none when it is empty) to the API at `api`.
    ///
    /// # Panics
    /// When `api` is not an address.
    #[must_use]
    pub fn new(token: Option<String>, api: &str) -> Self {
        let api = api
            .parse::<Uri>()
            .ok()
            .as_ref()
            .and_then(origin)
            .expect("the API's address");
        Self {
            token: token
                .map(|t| t.trim().to_owned())
                .filter(|t| !t.is_empty())
                .map(Token),
            api,
        }
    }

    /// The access this launcher has: GitHub's API, with the token [`TOKEN_VAR`] held when it
    /// started, if any.
    #[must_use]
    pub fn from_env() -> Self {
        Self::new(std::env::var(TOKEN_VAR).ok(), API)
    }

    /// Whether drafts are on: there is a token.
    #[must_use]
    pub fn drafts(&self) -> bool {
        self.token.is_some()
    }

    /// The releases this launcher takes: with a token, every one ([`Channel::Drafts`]).
    #[must_use]
    pub fn channel(&self) -> Channel {
        if self.drafts() {
            Channel::Drafts
        } else {
            Channel::Published
        }
    }

    /// Whether `url` is the API's: its scheme, host and port, and no user in it.
    #[must_use]
    pub fn is_api(&self, url: &str) -> bool {
        url.parse::<Uri>()
            .ok()
            .as_ref()
            .and_then(origin)
            .is_some_and(|o| o == self.api)
    }

    /// The headers a request of `url` adds for the token: its `Authorization`, and for a release
    /// file the API's bytes of it rather than its description. None but for a request of the API
    /// with a token.
    #[must_use]
    pub fn headers(&self, url: &str) -> Vec<(&'static str, String)> {
        let Some(token) = self.token.as_ref().filter(|_| self.is_api(url)) else {
            return Vec::new();
        };
        let mut headers = vec![("Authorization", format!("Bearer {}", token.0))];
        if is_release_file(url) {
            headers.push(("Accept", "application/octet-stream".to_owned()));
        }
        headers
    }

    /// A GET of `url` on `agent`, with the token when `url` is the API's ([`Self::headers`]) and
    /// `agent` drops it on any redirect.
    #[must_use]
    pub fn get(&self, agent: &ureq::Agent, url: &str) -> RequestBuilder<WithoutBody> {
        let mut request = agent.get(url);
        if matches!(
            agent.config().redirect_auth_headers(),
            RedirectAuthHeaders::Never
        ) {
            for (name, value) in self.headers(url) {
                request = request.header(name, value);
            }
        }
        request
    }
}

/// Whether `url` is the releases API's address of a release file:
/// `.../repos/<owner>/<repo>/releases/assets/<id>`.
fn is_release_file(url: &str) -> bool {
    let path = url
        .parse::<Uri>()
        .ok()
        .map(|u| u.path().to_owned())
        .unwrap_or_default();
    let parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
    matches!(
        parts.as_slice(),
        ["repos", _, _, "releases", "assets", id] if id.bytes().all(|b| b.is_ascii_digit())
    )
}

/// This launcher's access to GitHub, read once, when it is first asked.
pub fn access() -> &'static Access {
    static ACCESS: OnceLock<Access> = OnceLock::new();
    ACCESS.get_or_init(Access::from_env)
}

/// The releases this launcher takes ([`Access::channel`]).
pub fn channel() -> Channel {
    access().channel()
}

#[cfg(test)]
mod tests;
