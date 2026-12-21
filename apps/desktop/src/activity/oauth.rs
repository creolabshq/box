use super::{Server, http};
use rune_base64::URL_SAFE_NO_PAD;
use rune_http::Request;
use rune_json::{json, to_vec};
use rune_url::form;
use std::net::TcpListener;

pub struct Approval {
    pub url: String,
    listener: TcpListener,
    state: String,
    verifier: String,
    redirect: String,
    client: String,
    token: String,
    revoke: String,
    server: Server,
}

fn random() -> Option<String> {
    let mut bytes = [0; 32];
    rune_rand::fill_os_random(&mut bytes).ok()?;
    Some(URL_SAFE_NO_PAD.encode(bytes))
}

fn form_data(pairs: &[(&str, &str)]) -> String {
    form::Serializer::new(String::new())
        .extend_pairs(pairs)
        .finish()
}

impl Server {
    pub(super) fn endpoint(&self, value: &str) -> Option<String> {
        let path = value.strip_prefix(&self.0)?.strip_prefix('/')?;
        if path.is_empty()
            || path.starts_with('/')
            || !path
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"/_-".contains(&b))
        {
            return None;
        }
        Some(value.to_owned())
    }

    pub fn prepare(self, name: &str) -> Option<Approval> {
        let origin = &self.0;
        let resource = self.address();
        let metadata = http::json(Request::get(format!(
            "{origin}/.well-known/oauth-protected-resource/mcp"
        )))?;
        if metadata["resource"].as_str()? != resource
            || metadata["authorization_servers"][0].as_str()? != origin
        {
            return None;
        }
        let issuer = http::json(Request::get(format!(
            "{origin}/.well-known/oauth-authorization-server"
        )))?;
        if issuer["issuer"].as_str()? != origin
            || !issuer["code_challenge_methods_supported"]
                .as_array()?
                .iter()
                .any(|value| value.as_str() == Some("S256"))
        {
            return None;
        }
        let authorize = self.endpoint(issuer["authorization_endpoint"].as_str()?)?;
        let register = self.endpoint(issuer["registration_endpoint"].as_str()?)?;
        let token = self.endpoint(issuer["token_endpoint"].as_str()?)?;
        let revoke = self.endpoint(issuer["revocation_endpoint"].as_str()?)?;

        let listener = TcpListener::bind("127.0.0.1:0").ok()?;
        let redirect = format!("http://{}/callback", listener.local_addr().ok()?);
        let registration = json!({
            "client_name": name,
            "redirect_uris": [&redirect],
            "token_endpoint_auth_method": "none",
            "grant_types": ["authorization_code"],
            "response_types": ["code"]
        });
        let result = http::json(
            Request::post(register)
                .header("Content-Type", "application/json")
                .body(to_vec(&registration).ok()?),
        )?;
        let client = result["client_id"].as_str()?.to_owned();
        if client.is_empty()
            || client.len() > 10240
            || result["redirect_uris"][0].as_str()? != redirect
        {
            return None;
        }
        let state = random()?;
        let verifier = random()?;
        let challenge = URL_SAFE_NO_PAD.encode(rune_sha::sha256(verifier.as_bytes()));
        let query = form_data(&[
            ("response_type", "code"),
            ("client_id", &client),
            ("redirect_uri", &redirect),
            ("resource", &resource),
            ("state", &state),
            ("code_challenge", &challenge),
            ("code_challenge_method", "S256"),
        ]);
        Some(Approval {
            url: format!("{authorize}?{query}"),
            listener,
            state,
            verifier,
            redirect,
            client,
            token,
            revoke,
            server: self,
        })
    }
}

pub enum Decision {
    Approved(Box<Exchange>),
    Denied,
}

pub struct Exchange {
    server: Server,
    token: String,
    revoke: String,
    body: String,
}

impl Approval {
    pub fn wait(self, attempt: std::sync::Weak<()>) -> Option<Decision> {
        use std::{
            io::{ErrorKind, Write},
            thread,
            time::Duration,
        };

        self.listener.set_nonblocking(true).ok()?;
        while attempt.strong_count() > 0 {
            let (mut stream, _) = match self.listener.accept() {
                Ok(pair) => pair,
                Err(error) if error.kind() == ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(40));
                    continue;
                }
                Err(_) => return None,
            };
            let timeout = Some(Duration::from_secs(1));
            stream.set_nonblocking(false).ok()?;
            stream.set_read_timeout(timeout).ok()?;
            stream.set_write_timeout(timeout).ok()?;
            let reply = rune_http::read_head(&mut stream, &mut Vec::new(), 16384)
                .ok()
                .and_then(|bytes| self.callback(std::str::from_utf8(&bytes).ok()?));
            if attempt.strong_count() == 0 {
                return None;
            }
            let (status, body) = if reply.is_some() {
                ("200 OK", "Return to Box. You can close this tab.")
            } else {
                (
                    "400 Bad Request",
                    "This response does not match the pending request.",
                )
            };
            let _ = write!(
                stream,
                "HTTP/1.1 {status}\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nContent-Type: text/plain; charset=utf-8\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            );
            if reply.is_some() {
                return reply;
            }
        }
        None
    }

    fn callback(&self, head: &str) -> Option<Decision> {
        let mut lines = head.lines();
        let query = lines
            .next()?
            .strip_prefix("GET /callback?")?
            .strip_suffix(" HTTP/1.1")?;
        let mut hosts = lines.filter_map(|line| {
            let (key, value) = line.split_once(':')?;
            key.eq_ignore_ascii_case("host").then_some(value.trim())
        });
        if hosts.next()? != self.listener.local_addr().ok()?.to_string()
            || hosts.next().is_some()
            || query.contains('#')
        {
            return None;
        }
        let mut params = std::collections::HashMap::new();
        for (key, value) in form::parse(query.as_bytes()) {
            if params.insert(key, value).is_some() {
                return None;
            }
        }
        if params.get("state")? != &self.state || params.get("iss")? != &self.server.0 {
            return None;
        }
        match (params.get("code"), params.get("error")) {
            (None, Some(_)) => Some(Decision::Denied),
            (Some(code), None) if !code.is_empty() => {
                let body = form_data(&[
                    ("grant_type", "authorization_code"),
                    ("client_id", &self.client),
                    ("redirect_uri", &self.redirect),
                    ("resource", &self.server.address()),
                    ("code", code),
                    ("code_verifier", &self.verifier),
                ]);
                Some(Decision::Approved(Box::new(Exchange {
                    server: self.server.clone(),
                    token: self.token.clone(),
                    revoke: self.revoke.clone(),
                    body,
                })))
            }
            _ => None,
        }
    }
}

#[derive(Clone)]
pub struct Grant {
    pub server: Server,
    pub token: String,
    pub expires: u64,
    pub revoke: String,
}

fn post(endpoint: &str, body: String) -> Request {
    Request::post(endpoint)
        .header("Content-Type", "application/x-www-form-urlencoded")
        .body(body.into_bytes())
}

pub fn now() -> u64 {
    std::time::UNIX_EPOCH
        .elapsed()
        .unwrap_or_default()
        .as_secs()
}

pub fn expiry_ms(expires: u64) -> i64 {
    i64::try_from(expires.saturating_mul(1000)).unwrap_or(i64::MAX)
}

pub fn bearer(token: &str) -> bool {
    !token.is_empty() && token.bytes().all(|b| b.is_ascii_graphic())
}

pub enum Redemption {
    Saved(Grant),
    Unsaved { revoked: bool },
    Rejected,
    Unconfirmed,
}

impl Exchange {
    pub fn redeem(self, store: &super::Store) -> Redemption {
        let start = now();
        let Ok(response) = http::send(post(&self.token, self.body)) else {
            return Redemption::Unconfirmed;
        };
        let status = response.status();
        let Some(data) = http::body(response) else {
            return Redemption::Unconfirmed;
        };
        if !matches!(status, 200 | 201) {
            let error = data["error"].as_str().unwrap_or_default();
            return if matches!(status, 400 | 401)
                && !error.is_empty()
                && data.get("access_token").is_none()
            {
                Redemption::Rejected
            } else {
                Redemption::Unconfirmed
            };
        }
        let Some(token) = data["access_token"].as_str().filter(|token| bearer(token)) else {
            return Redemption::Unconfirmed;
        };
        let grant = Grant {
            server: self.server,
            token: token.to_owned(),
            expires: start + data["expires_in"].as_u64().unwrap_or(0).min(30 * 86400),
            revoke: self.revoke,
        };
        if !data["token_type"]
            .as_str()
            .is_some_and(|kind| kind.eq_ignore_ascii_case("bearer"))
            || grant.expires <= now()
        {
            return if grant.revoke() {
                Redemption::Rejected
            } else {
                Redemption::Unconfirmed
            };
        }
        if store.save(&grant).is_err() {
            return Redemption::Unsaved {
                revoked: grant.revoke(),
            };
        }
        Redemption::Saved(grant)
    }
}

impl Grant {
    pub fn revoke(self) -> bool {
        http::send(post(&self.revoke, form_data(&[("token", &self.token)])))
            .is_ok_and(|r| r.status() == 200)
    }

    pub fn expiry(&self) -> String {
        let (year, month, day) = rune_time::civil_from_days((self.expires / 86400) as i64);
        let hour = self.expires / 3600 % 24;
        let minute = self.expires / 60 % 60;
        format!("Access expires {year}-{month:02}-{day:02} at {hour:02}:{minute:02} UTC")
    }
}
