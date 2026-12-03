//! Behaviour: none (tooling: a maintainer's GitHub token for trying drafts, against servers on this machine standing in for GitHub).

use std::io::{Read, Write};
use std::net::TcpListener;
use std::thread::JoinHandle;

use dereth_launch::components::{self, Product};
use dereth_launch::releases::{self, Channel};

use super::*;

const TOKEN: &str = "ghp_maintainers0token0for0drafts";

/// A server on this machine that answers `count` requests, each with what `answer` makes of its
/// head, and hands back every head it was sent. Its address is `127.0.0.1:<port>`.
fn serve(
    count: usize,
    answer: impl Fn(&str) -> String + Send + 'static,
) -> (String, JoinHandle<Vec<String>>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
    let address = listener.local_addr().expect("its address").to_string();
    let served = std::thread::spawn(move || {
        let mut heads = Vec::new();
        for _ in 0..count {
            let (mut stream, _) = listener.accept().expect("a request");
            let mut head = Vec::new();
            let mut buf = [0u8; 1024];
            while !head.windows(4).any(|w| w == b"\r\n\r\n") {
                match stream.read(&mut buf).expect("the request") {
                    0 => break,
                    n => head.extend_from_slice(&buf[..n]),
                }
            }
            let head = String::from_utf8_lossy(&head).into_owned();
            stream
                .write_all(answer(&head).as_bytes())
                .expect("the answer");
            heads.push(head);
        }
        heads
    });
    (address, served)
}

fn ok(body: &str) -> String {
    format!(
        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

fn redirect(to: &str) -> String {
    format!(
        "HTTP/1.1 302 Found\r\nLocation: {to}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
    )
}

/// The value of header `name` in a request's `head`, its name in any case.
fn header<'a>(head: &'a str, name: &str) -> Option<&'a str> {
    head.lines().find_map(|l| {
        let (n, v) = l.split_once(':')?;
        n.trim().eq_ignore_ascii_case(name).then(|| v.trim())
    })
}

/// An agent as the launcher makes them, that may also speak plain HTTP to this machine's servers.
fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(std::time::Duration::from_secs(60)))
        .build()
        .into()
}

fn read(request: ureq::RequestBuilder<WithoutBody>) -> Result<String, String> {
    let mut response = request.call().map_err(|e| e.to_string())?;
    response
        .body_mut()
        .read_to_string()
        .map_err(|e| e.to_string())
}

/// A release list as the releases API answers it: each release's tag, whether it is a draft and
/// a pre-release, and its one file with both its page's address and the API's.
fn list(releases: &[(&str, bool, bool)]) -> Vec<u8> {
    let all: Vec<serde_json::Value> = releases
        .iter()
        .enumerate()
        .map(|(i, (tag, draft, prerelease))| {
            let files: Vec<serde_json::Value> = ["SHA256SUMS", "latest.json"]
                .iter()
                .enumerate()
                .map(|(j, name)| {
                    serde_json::json!({
                        "name": name,
                        "browser_download_url": format!(
                            "https://github.com/dereth-network/dereth/releases/download/{tag}/{name}"
                        ),
                        "url": format!(
                            "https://api.github.com/repos/dereth-network/dereth/releases/assets/{}",
                            100 * i + j
                        ),
                    })
                })
                .collect();
            serde_json::json!({
                "tag_name": tag, "draft": draft, "prerelease": prerelease, "assets": files,
            })
        })
        .collect();
    serde_json::to_vec(&all).expect("json")
}

const RELEASES: &[(&str, bool, bool)] = &[
    ("empyrean-v0.5.1-rc.1", false, true),
    ("empyrean-v0.5.0", true, false),
    ("empyrean-v0.4.2", false, true),
    ("empyrean-v0.4.1", false, false),
    ("launcher-v0.6.0", true, false),
    ("launcher-v0.5.14", false, false),
];

#[test]
fn without_a_token_only_published_releases_are_read_and_nothing_is_added() {
    for unset in [None, Some(String::new()), Some("  ".to_owned())] {
        let access = Access::new(unset, API);
        assert!(!access.drafts());
        assert_eq!(access.channel(), Channel::Published);
        assert!(access
            .headers("https://api.github.com/repos/dereth-network/dereth/releases?per_page=100")
            .is_empty());
    }
    let json = list(RELEASES);
    let newest = components::newest_in(&json, Product::Empyrean, Channel::Published)
        .unwrap()
        .unwrap();
    assert_eq!(newest.version, "0.4.1");
    assert!(newest
        .asset("SHA256SUMS")
        .unwrap()
        .starts_with("https://github.com/"));
    let update = releases::newest_update_release_in(&json, "launcher-v", Channel::Published)
        .unwrap()
        .unwrap();
    assert_eq!(update.tag, "launcher-v0.5.14");
    assert!(update.manifest_url.starts_with("https://github.com/"));
}

#[test]
fn with_a_token_the_newest_draft_or_pre_release_is_taken_its_files_through_the_api() {
    let access = Access::new(Some(TOKEN.to_owned()), API);
    assert!(access.drafts());
    assert_eq!(access.channel(), Channel::Drafts);
    let json = list(RELEASES);
    let newest = components::newest_in(&json, Product::Empyrean, access.channel())
        .unwrap()
        .unwrap();
    assert_eq!(
        newest.version, "0.5.1-rc.1",
        "a pre-release newer than the draft"
    );
    let sums = newest.asset("SHA256SUMS").unwrap();
    assert_eq!(
        sums,
        "https://api.github.com/repos/dereth-network/dereth/releases/assets/0"
    );
    assert!(access.is_api(sums));
    // Without the candidate, the draft.
    let json = list(&RELEASES[1..]);
    assert_eq!(
        components::newest_in(&json, Product::Empyrean, Channel::Drafts)
            .unwrap()
            .unwrap()
            .version,
        "0.5.0"
    );
    let update = releases::newest_update_release_in(&json, "launcher-v", Channel::Drafts)
        .unwrap()
        .unwrap();
    assert_eq!(update.tag, "launcher-v0.6.0");
    assert!(access.is_api(&update.manifest_url));
    assert_eq!(update.files.len(), 2);
}

#[test]
fn the_token_is_added_for_githubs_api_over_https_alone() {
    let access = Access::new(Some(TOKEN.to_owned()), API);
    let bearer = format!("Bearer {TOKEN}");
    let list =
        access.headers("https://api.github.com/repos/dereth-network/dereth/releases?per_page=100");
    assert_eq!(list, [("Authorization", bearer.clone())]);
    let file =
        access.headers("https://API.github.com:443/repos/dereth-network/dereth/releases/assets/42");
    assert_eq!(
        file,
        [
            ("Authorization", bearer),
            ("Accept", "application/octet-stream".to_owned())
        ]
    );
    for elsewhere in [
        "http://api.github.com/repos/dereth-network/dereth/releases",
        "https://api.github.com:8443/repos/dereth-network/dereth/releases",
        "https://someone@api.github.com/repos/dereth-network/dereth/releases",
        "https://github.com/dereth-network/dereth/releases/download/dereth-v0.6.0/latest.json",
        "https://objects.githubusercontent.com/github-production-release-asset/1",
        "https://release-assets.githubusercontent.com/github-production-release-asset/1",
        "https://codeload.github.com/dereth-network/empyrean-world-newdereth/tar.gz/main",
        "https://api.github.com.example.test/repos/a/b/releases",
        "https://plugins.dereth.network/plugins.json",
        "not an address",
    ] {
        assert!(access.headers(elsewhere).is_empty(), "{elsewhere}");
    }
}

#[test]
fn the_token_reaches_the_api_and_no_redirect_carries_it_to_storage_or_back() {
    // GitHub's file storage, another host.
    let (storage, stored) = serve(1, |_| ok("the file's bytes"));
    // The API: a file sends the download on to storage; a list sends its next page on, to itself.
    let to = format!("http://{storage}/github-production-release-asset/42");
    let (api, asked) = serve(3, move |head| {
        if head.starts_with("GET /repos/o/r/releases/assets/42 ") {
            redirect(&to)
        } else if head.starts_with("GET /repos/o/r/releases?per_page=100 ") {
            redirect("/repos/o/r/releases?per_page=100&page=2")
        } else {
            ok("[]")
        }
    });
    let access = Access::new(Some(TOKEN.to_owned()), &format!("http://{api}"));
    let agent = agent();
    let file = read(access.get(
        &agent,
        &format!("http://{api}/repos/o/r/releases/assets/42"),
    ));
    assert_eq!(file.as_deref(), Ok("the file's bytes"));
    let page = read(access.get(
        &agent,
        &format!("http://{api}/repos/o/r/releases?per_page=100"),
    ));
    assert_eq!(page.as_deref(), Ok("[]"));
    let asked = asked.join().expect("the API");
    let stored = stored.join().expect("storage");
    let bearer = format!("Bearer {TOKEN}");
    assert_eq!(header(&asked[0], "authorization"), Some(bearer.as_str()));
    assert_eq!(
        header(&asked[0], "accept"),
        Some("application/octet-stream")
    );
    assert_eq!(
        header(&stored[0], "authorization"),
        None,
        "storage never gets it"
    );
    assert_eq!(header(&asked[1], "authorization"), Some(bearer.as_str()));
    assert_eq!(
        header(&asked[2], "authorization"),
        None,
        "nor a redirect back to the API itself"
    );

    // An agent that would keep it across a redirect is never given it.
    let (api, asked) = serve(1, |_| ok("[]"));
    let access = Access::new(Some(TOKEN.to_owned()), &format!("http://{api}"));
    let keeps: ureq::Agent = ureq::Agent::config_builder()
        .redirect_auth_headers(RedirectAuthHeaders::SameHost)
        .build()
        .into();
    read(access.get(&keeps, &format!("http://{api}/repos/o/r/releases"))).expect("read");
    assert_eq!(
        header(&asked.join().expect("the API")[0], "authorization"),
        None
    );
}

#[test]
fn nothing_said_or_shown_of_a_request_with_the_token_holds_it() {
    let (api, _) = serve(2, |head| {
        if head.starts_with("GET /refused ") {
            "HTTP/1.1 401 Unauthorized\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_owned()
        } else {
            redirect("http://127.0.0.1:1/nowhere")
        }
    });
    let access = Access::new(Some(TOKEN.to_owned()), &format!("http://{api}"));
    let agent = agent();
    let mut said = vec![format!("{access:?}"), format!("{:?}", access.token)];
    for path in ["refused", "moved"] {
        let url = format!("http://{api}/{path}");
        match access.get(&agent, &url).call() {
            Ok(_) => panic!("{path} answered"),
            Err(e) => {
                said.push(e.to_string());
                said.push(crate::components::plain(&e));
            }
        }
    }
    assert!(said.iter().all(|s| !s.contains(TOKEN)), "{said:#?}");
    assert!(said[0].contains("Token(hidden)"), "{}", said[0]);
}
