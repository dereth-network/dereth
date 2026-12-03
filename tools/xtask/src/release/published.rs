//! The releases players got. A tagged release whose draft was never published brought players
//! nothing, so a release counts from its product's newest *published* release, never a draft or a
//! pre-release: its highlights fold in every section of the product's `CHANGES.md` after that one
//! ([`super::notes::fold`]), its commit list starts at that release's tag, and `preflight` and
//! `ship` release a product whose last tag was never published even when nothing changed since.
//!
//! `cargo xtask release`, `release-notes`, `preflight` and `ship` ask GitHub's REST API for the
//! list of releases ([`GitHubReleases`]), reading only: with no token, unless `DERETH_PUBLISH_TOKEN`
//! or `GITHUB_TOKEN` is set. When GitHub can't be asked they refuse rather than guess, unless
//! `--since <tag>` names the release to count from.
//!
//! Empyrean's and Yalain's upgrade declarations count from it too
//! ([`crate::package::declaration::counting`]), in `cargo xtask release` and in `cargo xtask
//! package`, which writes them into `release.json`; there, when GitHub can't be asked, they count
//! from the newest release tag and say so.
//!
//! `cargo xtask stale-drafts <tag>` is what each release workflow runs once it has made the draft
//! of `<tag>`: it prints the product's older drafts ([`stale_drafts`]), which the workflow deletes.
//! Their tags stay.

use std::cmp::Ordering;
use std::path::PathBuf;

use serde_json::Value;

use crate::package::version::{self, Product};
use crate::publish::github::{GitHub, Https, Token};

/// One release as GitHub lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    pub id: u64,
    pub tag: String,
    pub draft: bool,
    pub prerelease: bool,
}

impl Listed {
    /// Whether players got it: published, and not a pre-release.
    pub fn published_final(&self) -> bool {
        !self.draft && !self.prerelease
    }
}

/// Where the list of the repository's releases comes from: GitHub, or a fake in the tests.
pub trait Releases {
    /// Every release the repository lists to this reader. Drafts are listed only to a token that
    /// can push; a published release, to anyone.
    ///
    /// # Errors
    /// When GitHub could not be asked, or did not answer with the list.
    fn list(&mut self) -> Result<Vec<Listed>, String>;
}

/// GitHub's REST API, read only, asked once: the list is kept for the commands that read it again
/// (`ship` cuts several releases from one).
#[derive(Debug)]
pub struct GitHubReleases {
    repo: String,
    cached: Option<Vec<Listed>>,
}

impl GitHubReleases {
    /// The releases of `repo` (`<owner>/<name>`).
    pub fn new(repo: &str) -> Self {
        Self {
            repo: repo.to_owned(),
            cached: None,
        }
    }

    /// The releases of the repository the environment variable `var` names as the release files'
    /// source (`https://github.com/<owner>/<name>`), else of the public repository.
    ///
    /// # Errors
    /// When `var` names something other than a GitHub repository.
    pub fn from_source_env(var: &str) -> Result<Self, String> {
        let url = std::env::var(var)
            .ok()
            .filter(|u| !u.trim().is_empty())
            .unwrap_or_else(|| crate::package::DEFAULT_SOURCE_URL.to_owned());
        Self::from_url(&url).map_err(|_| format!("{var} is {url}, not a GitHub repository"))
    }

    /// The releases of the repository at `url` (`https://github.com/<owner>/<name>`).
    ///
    /// # Errors
    /// When `url` is not a GitHub repository's.
    pub fn from_url(url: &str) -> Result<Self, String> {
        let repo = url
            .trim()
            .trim_end_matches('/')
            .strip_prefix("https://github.com/")
            .filter(|r| r.split('/').count() == 2)
            .ok_or_else(|| format!("{url} is not a GitHub repository"))?;
        Ok(Self::new(repo))
    }
}

/// The releases of the repository at `url` as [`GitHubReleases`] reads them, or, when `url` is not
/// a GitHub repository's, a list that can't be read and says why.
pub fn at_url(url: &str) -> Box<dyn Releases> {
    match GitHubReleases::from_url(url) {
        Ok(r) => Box::new(r),
        Err(e) => Box::new(Fixed(Err(e))),
    }
}

/// [`at_url`] for the repository the environment variable `var` names as the release files'
/// source, else the public repository.
pub fn at_source(var: &str) -> Box<dyn Releases> {
    match GitHubReleases::from_source_env(var) {
        Ok(r) => Box::new(r),
        Err(e) => Box::new(Fixed(Err(e))),
    }
}

impl Releases for GitHubReleases {
    fn list(&mut self) -> Result<Vec<Listed>, String> {
        if let Some(list) = &self.cached {
            return Ok(list.clone());
        }
        let mut https = match Token::from_env() {
            Some((token, _)) => Https::new(token),
            None => Https::anonymous(),
        };
        // Made unable to write: nothing here changes a release.
        let mut gh = GitHub::new(&mut https, &self.repo, false);
        let list: Vec<Listed> = gh
            .releases()
            .map_err(|e| {
                format!(
                    "GitHub's list of {}'s releases could not be read: {e}",
                    self.repo
                )
            })?
            .into_iter()
            .map(|r| Listed {
                id: r.id,
                tag: r.tag_name,
                draft: r.draft,
                prerelease: r.prerelease,
            })
            .collect();
        self.cached = Some(list.clone());
        Ok(list)
    }
}

/// A list read once, kept as it is: what the tests hand the commands, and what `stale-drafts` reads
/// from the file the workflow wrote.
#[derive(Debug, Clone)]
pub struct Fixed(pub Result<Vec<Listed>, String>);

impl Releases for Fixed {
    fn list(&mut self) -> Result<Vec<Listed>, String> {
        self.0.clone()
    }
}

/// The releases in `text`: what the API answers for the list, one page or several written one
/// after another (as `gh api --paginate` writes them), or the releases one by one.
///
/// # Errors
/// When `text` is not that.
pub fn parse_list(text: &str) -> Result<Vec<Listed>, String> {
    let mut out = Vec::new();
    let one = |v: &Value| -> Result<Listed, String> {
        Ok(Listed {
            id: v["id"].as_u64().ok_or("a release without an id")?,
            tag: v["tag_name"]
                .as_str()
                .ok_or("a release without a tag_name")?
                .to_owned(),
            draft: v["draft"].as_bool().ok_or("a release without `draft`")?,
            prerelease: v["prerelease"]
                .as_bool()
                .ok_or("a release without `prerelease`")?,
        })
    };
    for value in serde_json::Deserializer::from_str(text).into_iter::<Value>() {
        let value = value.map_err(|e| format!("the list of releases does not read: {e}"))?;
        match value.as_array() {
            Some(page) => {
                for v in page {
                    out.push(one(v)?);
                }
            }
            None => out.push(one(&value)?),
        }
    }
    Ok(out)
}

/// The identifiers of a pre-release suffix, as semantic versioning orders them: numbers by value,
/// below words, which go by their bytes.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Ident {
    Number(u64),
    Word(String),
}

/// A release version's order: its numbers, then no suffix above any suffix, then the suffix.
fn order_key(v: &str) -> Option<([u64; 3], Option<Vec<Ident>>)> {
    let core = version::parse_release_version(v).ok()?;
    let pre = v.split_once('-').map(|(_, pre)| {
        pre.split('.')
            .map(|id| match id.parse::<u64>() {
                Ok(n) if id.bytes().all(|b| b.is_ascii_digit()) => Ident::Number(n),
                _ => Ident::Word(id.to_owned()),
            })
            .collect()
    });
    Some((core, pre))
}

/// How two release versions order, as semantic versioning orders them (`0.5.0-rc.1` < `0.5.0` <
/// `0.5.1`); `None` when either is not a release version.
pub fn compare(a: &str, b: &str) -> Option<Ordering> {
    let (a, b) = (order_key(a)?, order_key(b)?);
    Some(a.0.cmp(&b.0).then_with(|| match (&a.1, &b.1) {
        (None, None) => Ordering::Equal,
        (None, Some(_)) => Ordering::Greater,
        (Some(_), None) => Ordering::Less,
        (Some(x), Some(y)) => x.cmp(y),
    }))
}

/// Whether release version `a` is older than `b`.
pub fn older(a: &str, b: &str) -> bool {
    compare(a, b) == Some(Ordering::Less)
}

/// The version `tag` names when it is one of the release tags that start `prefix`.
pub fn version_of<'a>(tag: &'a str, prefix: &str) -> Option<&'a str> {
    let v = tag.strip_prefix(prefix)?;
    version::parse_release_version(v).ok().map(|_| v)
}

/// The newest of `versions` (release versions; anything else is passed over).
pub fn newest<'a>(versions: impl IntoIterator<Item = &'a str>) -> Option<&'a str> {
    versions
        .into_iter()
        .filter(|v| order_key(v).is_some())
        .max_by(|a, b| compare(a, b).unwrap_or(Ordering::Equal))
}

/// The version of the newest published final release among `list` whose tag starts `prefix`, older
/// than `below` when given: the release players got last.
pub fn last_published(list: &[Listed], prefix: &str, below: Option<&str>) -> Option<String> {
    newest(
        list.iter()
            .filter(|r| r.published_final())
            .filter_map(|r| version_of(&r.tag, prefix))
            .filter(|v| !version::is_prerelease(v))
            .filter(|v| below.is_none_or(|b| older(v, b))),
    )
    .map(str::to_owned)
}

/// The versions of `prefix`'s tags among `tags` that were never published: newer than `published`
/// (every one when `None`), and none of them published, oldest first.
pub fn never_published(
    tags: &[String],
    list: &[Listed],
    prefix: &str,
    published: Option<&str>,
) -> Vec<String> {
    let mut out: Vec<String> = tags
        .iter()
        .filter_map(|t| version_of(t, prefix))
        .filter(|v| published.is_none_or(|p| older(p, v)))
        .filter(|v| {
            !list
                .iter()
                .any(|r| !r.draft && version_of(&r.tag, prefix) == Some(*v))
        })
        .map(str::to_owned)
        .collect();
    out.sort_by(|a, b| compare(a, b).unwrap_or(Ordering::Equal));
    out.dedup();
    out
}

/// Where a release's notes count from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Base {
    /// The tag of the release they count from; `None` for the product's first release.
    pub tag: Option<String>,
    /// Its version: the sections of the product's `CHANGES.md` after it are this release's.
    pub version: Option<String>,
}

/// Where `prefix`'s release `version` (the next one when `None`) counts from: the tag `since`
/// names, when given; else the newest published final release older than it, as `releases` lists
/// them. `local_tags` are the product's tags here: when GitHub lists no published release of the
/// product but a final one is tagged here, the list is not believed (a repository with none of
/// the product's releases), and `--since` must name one.
///
/// # Errors
/// When `since` is not one of the product's tags, when GitHub can't be asked, or when it lists no
/// published release while tags say there were releases.
pub fn base(
    prefix: &str,
    since: Option<&str>,
    version: Option<&str>,
    local_tags: &[String],
    releases: &mut dyn Releases,
) -> Result<Base, String> {
    if let Some(tag) = since {
        let v = version_of(tag, prefix).ok_or_else(|| {
            format!(
                "--since takes one of the product's release tags ({prefix}<version>), not `{tag}`"
            )
        })?;
        return Ok(Base {
            tag: Some(tag.to_owned()),
            version: Some(v.to_owned()),
        });
    }
    let list = releases.list().map_err(|e| {
        format!(
            "{e}\nThe notes count from the last release players got, which only GitHub knows: \
             try again, or name that release's tag with --since <tag>"
        )
    })?;
    if let Some(v) = last_published(&list, prefix, version) {
        return Ok(Base {
            tag: Some(format!("{prefix}{v}")),
            version: Some(v),
        });
    }
    let tagged: Vec<&str> = local_tags
        .iter()
        .filter_map(|t| version_of(t, prefix))
        .filter(|v| !version::is_prerelease(v))
        .filter(|v| version.is_none_or(|b| older(v, b)))
        .collect();
    if let Some(v) = newest(tagged) {
        return Err(format!(
            "GitHub lists no published {prefix} release, but {prefix}{v} is tagged here: is it \
             the right repository? Name the release to count from with --since <tag>"
        ));
    }
    Ok(Base {
        tag: None,
        version: None,
    })
}

/// Every release tag prefix: each product's, the web client's and the network's two.
pub fn tag_prefixes() -> Vec<&'static str> {
    let mut out: Vec<&'static str> = Product::ALL
        .iter()
        .chain([&Product::Launcher])
        .map(|p| p.tag_prefix())
        .collect();
    out.push(crate::package::web::TAG_PREFIX);
    out.extend(
        [super::network::Part::Hub, super::network::Part::Ace]
            .iter()
            .map(|p| p.tag_prefix()),
    );
    out
}

/// The product prefix and version `tag` names: the longest of [`tag_prefixes`] it starts with
/// whose rest is a release version (`dereth-web-v0.5.1` is the web client's, never Dereth's).
pub fn product_of(tag: &str) -> Option<(&'static str, &str)> {
    tag_prefixes()
        .into_iter()
        .filter_map(|p| version_of(tag, p).map(|v| (p, v)))
        .max_by_key(|(p, _)| p.len())
}

/// The drafts the release workflow of `tag` deletes once it has made `tag`'s own: its product's
/// drafts (by the whole tag prefix) of versions older than `tag`'s, pre-releases among them,
/// oldest first. A published release, pre-release or not, is never one; nor is a draft of another
/// product, of `tag` itself or of a newer version.
///
/// # Errors
/// When `tag` is not a release tag of ours.
pub fn stale_drafts(list: &[Listed], tag: &str) -> Result<Vec<Listed>, String> {
    let (prefix, version) =
        product_of(tag).ok_or_else(|| format!("`{tag}` is not one of our release tags"))?;
    let mut out: Vec<Listed> = list
        .iter()
        .filter(|r| r.draft)
        .filter(|r| version_of(&r.tag, prefix).is_some_and(|v| older(v, version)))
        // A draft beside a published release of the same tag is left for a person to look at.
        .filter(|r| !list.iter().any(|o| !o.draft && o.tag == r.tag))
        .cloned()
        .collect();
    out.sort_by(|a, b| {
        let v = |r: &Listed| version_of(&r.tag, prefix).unwrap_or_default().to_owned();
        compare(&v(a), &v(b))
            .unwrap_or(Ordering::Equal)
            .then(a.id.cmp(&b.id))
    });
    Ok(out)
}

const USAGE: &str =
    "usage: cargo xtask stale-drafts <tag> [--releases <file>] [--repo <owner/name>]";

/// What `stale-drafts` was asked.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Request {
    tag: String,
    releases: Option<PathBuf>,
    repo: Option<String>,
}

fn parse(args: &[String]) -> Result<Request, String> {
    let mut tag = None;
    let mut releases = None;
    let mut repo = None;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut value = || it.next().cloned().ok_or_else(|| USAGE.to_owned());
        match a.as_str() {
            "--releases" => releases = Some(PathBuf::from(value()?)),
            "--repo" => repo = Some(value()?),
            t if !t.starts_with("--") && tag.is_none() => tag = Some(t.to_owned()),
            other => return Err(format!("unexpected argument `{other}`\n{USAGE}")),
        }
    }
    Ok(Request {
        tag: tag.ok_or_else(|| USAGE.to_owned())?,
        releases,
        repo,
    })
}

/// The list `stale-drafts` reads: the file given, else GitHub's (with the token, when one is set:
/// only a token that can push sees drafts).
fn listing(request: &Request) -> Result<Vec<Listed>, String> {
    match &request.releases {
        Some(file) => parse_list(
            &std::fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?,
        )
        .map_err(|e| format!("{}: {e}", file.display())),
        None => {
            let repo = match &request.repo {
                Some(r) => r.clone(),
                None => std::env::var("GITHUB_REPOSITORY")
                    .ok()
                    .filter(|r| !r.trim().is_empty())
                    .unwrap_or_else(|| {
                        crate::package::DEFAULT_SOURCE_URL
                            .trim_start_matches("https://github.com/")
                            .to_owned()
                    }),
            };
            GitHubReleases::new(&repo).list()
        }
    }
}

/// `cargo xtask stale-drafts <tag> [--releases <file>] [--repo <owner/name>]`: prints the id and the
/// tag of each draft the workflow of `<tag>` deletes, one a line, and nothing else on its standard
/// output. It changes nothing.
pub fn stale_drafts_command(args: &[String]) -> i32 {
    let request = match parse(args) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("{e}");
            return 2;
        }
    };
    let outcome = listing(&request).and_then(|list| stale_drafts(&list, &request.tag));
    match outcome {
        Ok(stale) => {
            if stale.is_empty() {
                eprintln!("{}: no older draft of its product", request.tag);
            }
            for r in stale {
                println!("{} {}", r.id, r.tag);
            }
            0
        }
        Err(e) => {
            eprintln!("stale-drafts: {e}");
            1
        }
    }
}

#[cfg(test)]
mod tests;
