//! The requests a download makes, over HTTPS.

use std::io::Read as _;
use std::time::Duration;

use dereth_datfetch::files::{Answer, Net};

/// What this program calls itself where it asks.
const NAME: &str = "Lyceum";
/// The most an answer to a question has, in bytes.
const ANSWER: u64 = 1 << 20;

/// The way to the archive of captures.
#[derive(Debug)]
pub struct Https(ureq::Agent);

impl Default for Https {
    fn default() -> Self {
        let config = ureq::Agent::config_builder()
            .https_only(true)
            .http_status_as_error(false)
            .timeout_connect(Some(Duration::from_secs(20)))
            .timeout_recv_response(Some(Duration::from_secs(60)))
            .timeout_recv_body(Some(Duration::from_secs(120)))
            .build();
        Self(config.into())
    }
}

impl Net for Https {
    fn post(&self, url: &str, body: &str, hashcash: Option<&str>) -> Result<Answer, String> {
        let request = self.0.post(url).header("User-Agent", NAME);
        let mut request = request.header("Content-Type", "application/json");
        if let Some(answer) = hashcash {
            request = request.header("X-Hashcash", answer);
        }
        let mut answer = request.send(body).map_err(|e| words(&e))?;
        let asks = answer.headers().get("X-Hashcash");
        let asks = asks.filter(|_| hashcash.is_none());
        if let Some(asks) = asks.and_then(|v| v.to_str().ok()) {
            return Ok(Answer::Challenge(asks.to_owned()));
        }
        if answer.status() != 200 {
            return Err(format!(
                "the Internet Archive returned error {}",
                answer.status().as_u16()
            ));
        }
        let body = answer.body_mut().with_config().limit(ANSWER);
        body.read_to_string()
            .map(Answer::Body)
            .map_err(|e| words(&e))
    }

    fn get(&self, url: &str, piece: &mut dyn FnMut(&mut [u8]) -> bool) -> Result<u16, String> {
        let request = self.0.get(url).header("User-Agent", NAME);
        let mut answer = request.call().map_err(|e| words(&e))?;
        let status = answer.status().as_u16();
        if status != 200 {
            return Ok(status);
        }
        // How much it may be is known by who asked, who takes no more than that.
        let mut body = answer.body_mut().with_config().limit(u64::MAX).reader();
        let mut part = vec![0; 1 << 20];
        loop {
            let n = body.read(&mut part).map_err(|e| e.to_string())?;
            if n == 0 || !piece(&mut part[..n]) {
                return Ok(status);
            }
        }
    }
}

/// What went wrong, for a person to read.
fn words(e: &ureq::Error) -> String {
    match e {
        ureq::Error::HostNotFound | ureq::Error::ConnectionFailed | ureq::Error::Io(_) => {
            "can't connect to the Internet Archive".to_owned()
        }
        ureq::Error::Timeout(_) => "the Internet Archive isn't responding".to_owned(),
        other => other.to_string(),
    }
}
