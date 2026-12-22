use super::*;
use crate::activity::{Activity, Credentials, Launcher};
use rune::prefs::Prefs;
use rune_base64::URL_SAFE_NO_PAD;
use rune_json::{Value, json};
use rune_url::form;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, AtomicUsize, Ordering},
};
use std::{
    collections::HashMap,
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    thread,
};

type App = Runtime<BoxApp>;
const NOW: i64 = 1_797_847_320_000;
const BOX: (&str, &str) = ("Box", "com.joancaron.box");
const DEV: (&str, &str) = ("Box Dev", "com.joancaron.box.dev");

#[derive(Default)]
struct Vault {
    items: Mutex<HashMap<String, Vec<u8>>>,
    locked: AtomicBool,
    read_only: AtomicBool,
    needs_approval: AtomicBool,
    reads: AtomicUsize,
}

impl Credentials for Vault {
    fn read(&self, service: &str) -> Result<Option<Vec<u8>>, ()> {
        self.reads.fetch_add(1, Ordering::SeqCst);
        if self.locked.load(Ordering::SeqCst)
            || self.needs_approval.load(Ordering::SeqCst)
                && !security_framework::os::macos::keychain::SecKeychain::user_interaction_allowed()
                    .unwrap()
        {
            return Err(());
        }
        Ok(self.items.lock().unwrap().get(service).cloned())
    }

    fn write(&self, service: &str, value: Option<&[u8]>) -> Result<(), ()> {
        if self.locked.load(Ordering::SeqCst) || self.read_only.load(Ordering::SeqCst) {
            return Err(());
        }
        let mut items = self.items.lock().unwrap();
        if let Some(value) = value {
            items.insert(service.to_owned(), value.to_vec());
        } else {
            items.remove(service);
        }
        Ok(())
    }
}

const T3_CODE: &str = "com.t3tools.t3code";

struct Mac {
    handler: Mutex<Option<&'static str>>,
    checks: AtomicUsize,
    accepts: AtomicBool,
    launched: Mutex<Vec<String>>,
}

impl Default for Mac {
    fn default() -> Self {
        Self {
            handler: Mutex::new(Some(T3_CODE)),
            checks: AtomicUsize::new(0),
            accepts: AtomicBool::new(true),
            launched: Mutex::default(),
        }
    }
}

impl Mac {
    fn handle_with(&self, handler: Option<&'static str>) {
        *self.handler.lock().unwrap() = handler;
    }

    fn checks(&self) -> usize {
        self.checks.load(Ordering::SeqCst)
    }

    fn launched(&self) -> Vec<String> {
        self.launched.lock().unwrap().clone()
    }
}

impl Launcher for Mac {
    fn handler(&self) -> Option<String> {
        self.checks.fetch_add(1, Ordering::SeqCst);
        self.handler.lock().unwrap().map(str::to_owned)
    }

    fn open(&self, route: &str) -> bool {
        self.launched.lock().unwrap().push(route.to_owned());
        self.accepts.load(Ordering::SeqCst)
    }
}

fn desktop(edition: (&'static str, &'static str), vault: &Arc<Vault>) -> App {
    desktop_with_prefs(edition, vault, Prefs::memory())
}

fn desktop_with_prefs(
    edition: (&'static str, &'static str),
    vault: &Arc<Vault>,
    prefs: Prefs,
) -> App {
    desktop_on(&Arc::default(), edition, vault, prefs, NOW)
}

fn desktop_on(
    mac: &Arc<Mac>,
    edition: (&'static str, &'static str),
    vault: &Arc<Vault>,
    prefs: Prefs,
    at: i64,
) -> App {
    let app = crate::app();
    let handle = app.handle();
    let state = BoxApp {
        handle: Some(handle.clone()),
        activity: Activity::new(edition, vault.clone(), mac.clone(), prefs),
        ..BoxApp::default()
    };
    let mut app = app
        .with_state(state)
        .headless_runtime_with_on_ready((960., 640.), Env::default());
    app.set_wall_time(std::time::UNIX_EPOCH + Duration::from_millis(at as u64));
    handle.update(BoxApp::restore_connection);
    app.frame(0.);
    click(&mut app, "activity");
    wait(&mut app, |app| {
        app.find("t3")
            .or_else(|| app.find("retry"))
            .or_else(|| app.find("manage"))
            .or_else(|| app.find("paste-mcp"))
    });
    app
}

fn wait<T>(app: &mut App, mut read: impl FnMut(&mut App) -> Option<T>) -> T {
    let start = Instant::now();
    loop {
        app.frame(0.);
        if let Some(value) = read(app) {
            return value;
        }
        assert!(start.elapsed() < Duration::from_secs(5), "Timed out");
        thread::sleep(Duration::from_millis(5));
    }
}

struct T3 {
    listener: TcpListener,
    origin: String,
}

struct Request {
    stream: TcpStream,
    headers: String,
    body: String,
}

impl Request {
    fn respond(mut self, status: u16, headers: &str, body: Value) {
        let body = rune_json::to_string(&body).unwrap();
        write!(self.stream, "HTTP/1.1 {status} Test\r\n{headers}Content-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
    }
}

fn pairs(query: &str) -> HashMap<String, String> {
    form::parse(query.as_bytes()).into_owned().collect()
}

struct Call {
    request: Request,
    id: Value,
    arguments: Value,
}

impl Call {
    fn reply(self, content: Value) {
        let text = rune_json::to_string(&content).unwrap();
        self.request.respond(
            200,
            "",
            json!({
                "jsonrpc":"2.0", "id":self.id,
                "result":{"content":[{"type":"text","text":text}], "structuredContent":content, "isError":false}
            }),
        );
    }
}

const MAC: &str = "mac-7f3a";

impl T3 {
    fn call(&self, app: &mut App, token: &str, tool: &str) -> Call {
        let request = self.request(app, "post /mcp");
        for header in [
            format!("authorization: bearer {token}\r\n"),
            "accept: application/json, text/event-stream\r\n".into(),
            "mcp-method: tools/call\r\n".into(),
            format!("mcp-name: {tool}\r\n"),
        ] {
            assert!(request.headers.contains(&header), "{header}");
        }
        let body = rune_json::parse_owned(&request.body).unwrap();
        assert_eq!(body["method"].as_str(), Some("tools/call"));
        assert_eq!(body["params"]["name"].as_str(), Some(tool));
        Call {
            id: body["id"].clone(),
            arguments: body["params"]["arguments"].clone(),
            request,
        }
    }

    fn links(&self, app: &mut App, token: &str) {
        self.call(app, token, "t3_environment_links").reply(json!({
            "environmentId": MAC, "links": [], "notListed": "marker: link another machine"
        }));
    }

    fn check(&self, app: &mut App, token: &str, projects: Value, threads: Value) {
        self.links(app, token);
        let list = self.call(app, token, "t3_project_list");
        assert_eq!(list.arguments, json!({"cursor":0, "limit":50}));
        list.reply(json!({"projects": projects, "nextCursor": null}));
        let list = self.call(app, token, "t3_thread_list");
        assert_eq!(
            list.arguments,
            json!({"allProjects":true, "includeSubagents":false, "cursor":0, "limit":50})
        );
        let total = threads.len();
        list.reply(json!({
            "projectId": null, "currentThreadId": null, "threads": threads, "nextCursor": null, "total": total
        }));
    }

    fn new() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let origin = format!("http://{}", listener.local_addr().unwrap());
        Self { listener, origin }
    }

    fn address(&self) -> String {
        format!("{}/mcp", self.origin)
    }

    fn request(&self, app: &mut App, path: &str) -> Request {
        let (mut stream, _) = wait(app, |_| self.listener.accept().ok());
        stream.set_nonblocking(false).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        let mut bytes = Vec::new();
        let head = rune_http::read_head(&mut stream, &mut bytes, 16384).unwrap();
        let headers = String::from_utf8(head).unwrap().to_ascii_lowercase();
        assert_eq!(headers.lines().next().unwrap(), format!("{path} http/1.1"));
        let size = headers
            .lines()
            .find_map(|line| line.strip_prefix("content-length: "))
            .map_or(0, |s| s.parse().unwrap());
        let offset = bytes.len();
        bytes.resize(size, 0);
        stream.read_exact(&mut bytes[offset..]).unwrap();
        Request {
            stream,
            headers,
            body: String::from_utf8(bytes).unwrap(),
        }
    }

    fn begin(&self, app: &mut App) {
        click(app, "activity");
        click(app, "t3");
        click(app, "paste-mcp");
        let request = app.take_clipboard_read_requests().pop().unwrap();
        app.complete_clipboard_read(request.id, ClipboardContent::new(self.address()));
        app.frame(0.);
        click(app, "continue");
    }

    fn approval(&self, app: &mut App, name: &str) -> HashMap<String, String> {
        self.begin(app);
        self.request(app, "get /.well-known/oauth-protected-resource/mcp")
            .respond(
                200,
                "",
                json!({
                    "resource": self.address(), "authorization_servers": [self.origin.as_str()]
                }),
            );
        let base = &self.origin;
        self.request(app, "get /.well-known/oauth-authorization-server")
            .respond(
                200,
                "",
                json!({
                    "issuer": base.as_str(),
                    "authorization_endpoint": format!("{base}/approve"),
                    "token_endpoint": format!("{base}/token"),
                    "registration_endpoint": format!("{base}/register"),
                    "revocation_endpoint": format!("{base}/revoke"),
                    "code_challenge_methods_supported": ["S256"],
                    "authorization_response_iss_parameter_supported": true
                }),
            );
        let register = self.request(app, "post /register");
        let body = rune_json::parse_owned(&register.body).unwrap();
        assert_eq!(body["client_name"].as_str(), Some(name));
        assert_eq!(body["token_endpoint_auth_method"].as_str(), Some("none"));
        let redirect = body["redirect_uris"][0].as_str().unwrap();
        assert!(redirect.starts_with("http://127.0.0.1:"));
        register.respond(
            201,
            "",
            json!({"client_id":"field-guide", "redirect_uris":[redirect]}),
        );
        let url = wait(app, |app| app.take_url_requests().pop());
        let (page, query) = url.split_once('?').unwrap();
        assert_eq!(page, format!("{base}/approve"));
        let params = pairs(query);
        assert_eq!(params["redirect_uri"], redirect);
        assert_eq!(params["resource"], self.address());
        assert_eq!(params["client_id"], "field-guide");
        assert_eq!(params["response_type"], "code");
        assert_eq!(params["code_challenge_method"], "S256");
        assert!(!params.contains_key("code_verifier"));
        assert!(params["state"].len() >= 32);
        params
    }
}

#[test]
fn approval_registers_a_public_client_and_leaves_base64_available() {
    let mut app = desktop(APP, &Arc::default());
    let t3 = T3::new();
    let params = t3.approval(&mut app, APP.0);
    click(&mut app, "tools");
    app.paste("hello");
    settle(&mut app);
    assert_eq!(app.state.result.text, "aGVsbG8=");
    click(&mut app, "activity");
    click(&mut app, "cancel");
    let query = format!("state={}&iss={}&code=late", params["state"], t3.origin);
    assert_ne!(callback(&params, &query), Some(200));
    app.frame(0.);
    assert!(t3.listener.accept().is_err());
    assert!(app.find_by_role("button", "Continue in T3 Code").is_ok());
}

fn callback(params: &HashMap<String, String>, query: &str) -> Option<u16> {
    let url = format!("{}?{query}", params["redirect_uri"]);
    let request = rune_http::Request::get(url).timeout(Duration::from_secs(2));
    rune_http::Client::with_config(
        rune_http::ClientConfig::new().proxy(rune_http::ProxyConfig::None),
    )
    .send(&request)
    .ok()
    .map(|reply| reply.status())
}

#[test]
fn callbacks_require_the_pending_state_and_issuer_and_an_unambiguous_decision() {
    let mut app = desktop(APP, &Arc::default());
    let t3 = T3::new();
    let params = t3.approval(&mut app, APP.0);
    let state = &params["state"];
    let issuer = &t3.origin;
    for query in [
        format!("state=other&iss={issuer}&code=fictional"),
        format!("state={state}&iss=https://cedar.example&code=fictional"),
        format!("state={state}&code=fictional"),
        format!("state={state}&state=other&iss={issuer}&code=fictional"),
        format!("state={state}&iss={issuer}&code=one&code=two"),
        format!("state={state}&iss={issuer}&error=access_denied&code=one"),
    ] {
        assert_eq!(callback(&params, &query), Some(400));
    }
    assert_eq!(
        callback(
            &params,
            &format!("state={state}&iss={issuer}&error=access_denied")
        ),
        Some(200)
    );
    wait(&mut app, |app| app.find("continue"));
    assert!(t3.listener.accept().is_err());
    assert!(
        app.find_by_role("text", "Access was denied in T3 Code.")
            .is_ok()
    );
}

#[test]
fn approval_times_out_and_ignores_a_late_callback() {
    let mut app = desktop(APP, &Arc::default());
    let t3 = T3::new();
    let params = t3.approval(&mut app, APP.0);
    app.frame(301.);
    let query = format!("state={}&iss={}&code=late", params["state"], t3.origin);
    assert_ne!(callback(&params, &query), Some(200));
    app.frame(0.);
    assert!(app.find("continue").is_some());
    assert!(t3.listener.accept().is_err());
}

impl T3 {
    fn exchange(&self, app: &mut App, name: &str) -> Request {
        let params = self.approval(app, name);
        let query = format!(
            "state={}&iss={}&code=fictional",
            params["state"], self.origin
        );
        assert_eq!(callback(&params, &query), Some(200));
        let token = self.request(app, "post /token");
        assert!(token.headers.contains("application/x-www-form-urlencoded"));
        let body = pairs(&token.body);
        assert_eq!(body["client_id"], params["client_id"]);
        assert_eq!(body["redirect_uri"], params["redirect_uri"]);
        assert_eq!(body["grant_type"], "authorization_code");
        assert_eq!(body["resource"], self.address());
        assert_eq!(body["code"], "fictional");
        assert_eq!(
            URL_SAFE_NO_PAD.encode(rune_sha::sha256(body["code_verifier"].as_bytes())),
            params["code_challenge"]
        );
        token
    }
}

fn issue(request: Request, token: &str) {
    let scope = if token == "box-grant" {
        "orchestration:read orchestration:operate"
    } else {
        "orchestration:read"
    };
    request.respond(
        200,
        "",
        json!({
            "access_token": token, "token_type":"Bearer", "expires_in":2592000,
            "scope":scope, "extra":"discard-marker"
        }),
    );
}

#[test]
fn approval_saves_only_this_editions_grant_and_reuses_it_on_relaunch() {
    let t3 = T3::new();
    let vault = Arc::new(Vault::default());
    for (edition, token) in [(DEV, "dev-grant"), (BOX, "box-grant")] {
        let mut app = desktop(edition, &vault);
        issue(t3.exchange(&mut app, edition.0), token);
        t3.check(&mut app, token, json!([]), json!([]));
        wait(&mut app, |app| app.find("manage"));
        click(&mut app, "manage");
        assert!(app.find_by_role("text", &t3.address()).is_ok());
        assert!(app.find_by_role("button", "Disconnect").is_ok());
        assert!(app.find("paste-mcp").is_none());
        let bytes = vault.read(edition.1).unwrap().unwrap();
        let data = String::from_utf8(bytes).unwrap();
        assert!(data.contains(token) && !data.contains("discard-marker"));
        let expiry = rune_json::parse_owned(&data).unwrap()["expires"]
            .as_u64()
            .unwrap();
        let (year, month, day) = rune_time::civil_from_days((expiry / 86400) as i64);
        let date = format!(
            "Access expires {year}-{month:02}-{day:02} at {:02}:{:02} UTC",
            expiry / 3600 % 24,
            expiry / 60 % 60
        );
        assert!(app.find_by_role("text", &date).is_ok());
    }
    let mut app = desktop(DEV, &vault);
    t3.check(&mut app, "dev-grant", json!([]), json!([]));
    assert!(app.find_by_role("button", "Manage connection").is_ok());
    assert!(app.take_url_requests().is_empty());
    click(&mut app, "manage");
    click(&mut app, "disconnect");
    let revoke = t3.request(&mut app, "post /revoke");
    assert_eq!(pairs(&revoke.body)["token"], "dev-grant");
    revoke.respond(200, "", json!({}));
    wait(&mut app, |app| app.find("t3"));
    assert!(vault.read(DEV.1).unwrap().is_none());
    assert!(vault.read(BOX.1).unwrap().is_some());
    assert!(desktop(DEV, &vault).find("t3").is_some());
}

#[test]
fn relaunch_waits_for_explicit_keychain_approval_only_when_needed() {
    let t3 = T3::new();
    let vault = Arc::new(Vault::default());
    let mut app = desktop(DEV, &vault);
    issue(t3.exchange(&mut app, DEV.0), "dev-grant");
    t3.check(&mut app, "dev-grant", json!([]), json!([]));
    drop(app);

    vault.needs_approval.store(true, Ordering::SeqCst);
    let mut app = desktop(DEV, &vault);
    assert!(app.find_by_role("text", "Keychain access needed").is_ok());
    assert!(app.find("retry").is_some());
    assert!(t3.listener.accept().is_err());
    press(&mut app, Key::Enter);
    t3.check(&mut app, "dev-grant", json!([]), json!([]));
    assert!(app.find("manage").is_some());
    assert!(app.take_url_requests().is_empty());
    drop(app);
    vault.needs_approval.store(false, Ordering::SeqCst);
    let mut app = desktop(DEV, &vault);
    t3.check(&mut app, "dev-grant", json!([]), json!([]));
    assert!(app.find("manage").is_some());
}

#[test]
fn one_keychain_read_is_enough_to_clean_up_an_expired_grant_on_retry() {
    let t3 = T3::new();
    let vault = Arc::new(Vault::default());
    let record = json!({"server":t3.address(),"expires":1,"token":"old-grant"});
    vault
        .write(DEV.1, Some(&rune_json::to_vec(&record).unwrap()))
        .unwrap();
    vault.needs_approval.store(true, Ordering::SeqCst);
    let mut app = desktop(DEV, &vault);
    assert_eq!(vault.reads.load(Ordering::SeqCst), 1);
    click(&mut app, "retry");
    wait(&mut app, |app| {
        app.find("paste-mcp").or_else(|| app.find("retry"))
    });
    assert_eq!(vault.reads.load(Ordering::SeqCst), 2);
    assert!(app.find_by_role("text", "Reconnect").is_ok());
    assert!(t3.listener.accept().is_err());
}

#[test]
fn keychain_errors_offer_retry_and_an_unsaved_grant_is_revoked() {
    let t3 = T3::new();
    let vault = Arc::new(Vault::default());
    let dir = std::env::temp_dir().join(format!("box-unsaved-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let launch = || desktop_with_prefs(DEV, &vault, Prefs::at(dir.join("prefs.json")));
    vault.locked.store(true, Ordering::SeqCst);
    let mut app = launch();
    assert!(app.find("t3").is_none());
    vault.locked.store(false, Ordering::SeqCst);
    click(&mut app, "retry");
    wait(&mut app, |app| app.find("t3"));
    let exchange = t3.exchange(&mut app, DEV.0);
    vault.locked.store(true, Ordering::SeqCst);
    issue(exchange, "unsaved");
    let revoke = t3.request(&mut app, "post /revoke");
    assert_eq!(pairs(&revoke.body)["token"], "unsaved");
    assert!(launch().find("revocation-warning").is_some());
    revoke.respond(200, "", json!({}));
    wait(&mut app, |app| app.find("retry"));
    assert!(vault.items.lock().unwrap().is_empty());
    assert!(app.find("manage").is_none());
    assert!(app.find("revocation-warning").is_none());
    assert!(launch().find("revocation-warning").is_none());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn an_outage_keeps_access_but_a_rejected_grant_requires_explicit_reconnection() {
    let t3 = T3::new();
    let vault = Arc::new(Vault::default());
    let mut app = desktop(DEV, &vault);
    issue(t3.exchange(&mut app, DEV.0), "dev-grant");
    t3.call(&mut app, "dev-grant", "t3_environment_links")
        .request
        .respond(503, "", json!({}));
    wait(&mut app, |app| app.find_by_role("text", "Unavailable").ok());
    assert!(app.find("manage").is_some());
    app.frame(31.);
    t3.call(&mut app, "dev-grant", "t3_environment_links")
        .request
        .respond(
            401,
            "WWW-Authenticate: Bearer error=\"invalid_token\"\r\n",
            json!({"error":"invalid_mcp_credential"}),
        );
    wait(&mut app, |app| app.find("paste-mcp"));
    assert!(app.find_by_role("text", "Reconnect").is_ok());
    let record = String::from_utf8(vault.read(DEV.1).unwrap().unwrap()).unwrap();
    assert!(!record.contains("dev-grant"));
    let mut app = desktop(DEV, &vault);
    assert!(app.find_by_role("text", &t3.address()).is_ok());
    click(&mut app, "paste-mcp");
    let request = app.take_clipboard_read_requests().pop().unwrap();
    let other = "https://cedar.example/mcp";
    app.complete_clipboard_read(request.id, ClipboardContent::new(other));
    app.frame(61.);
    assert!(app.find_by_role("text", other).is_ok());
    assert!(app.take_url_requests().is_empty());
    assert!(t3.listener.accept().is_err());
}

#[test]
fn expiry_while_a_request_is_in_flight_discards_the_grant_and_ignores_the_reply() {
    let t3 = T3::new();
    let vault = Arc::new(Vault::default());
    let mut app = desktop(DEV, &vault);
    t3.exchange(&mut app, DEV.0).respond(
        200,
        "",
        json!({
            "access_token":"dev-grant","token_type":"Bearer","expires_in":60
        }),
    );
    let late = t3.call(&mut app, "dev-grant", "t3_environment_links");
    app.frame(61.);
    wait(&mut app, |app| app.find("paste-mcp"));
    late.reply(json!({"environmentId": MAC, "links": [], "notListed": ""}));
    app.frame(60.);
    assert!(app.find_by_role("text", &t3.address()).is_ok());
    assert!(app.find("manage").is_none());
    assert!(desktop(DEV, &vault).find("paste-mcp").is_some());
    assert!(t3.listener.accept().is_err());
}

#[test]
fn disconnect_erases_local_access_before_revocation_and_warns_when_offline() {
    let t3 = T3::new();
    let vault = Arc::new(Vault::default());
    let dir = std::env::temp_dir().join(format!("box-offline-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("prefs.json");
    let mut app = desktop_with_prefs(DEV, &vault, Prefs::at(&path));
    issue(t3.exchange(&mut app, DEV.0), "dev-grant");
    let late = t3.call(&mut app, "dev-grant", "t3_environment_links");
    click(&mut app, "manage");
    click(&mut app, "disconnect");
    let revoke = t3.request(&mut app, "post /revoke");
    wait(&mut app, |app| app.find("t3"));
    assert!(vault.read(DEV.1).unwrap().is_none());
    late.request.respond(401, "", json!({}));
    click(&mut app, "t3");
    assert!(app.find_by_role("text", &t3.address()).is_err());
    click(&mut app, "paste-mcp");
    let paste = app.take_clipboard_read_requests().pop().unwrap();
    app.complete_clipboard_read(paste.id, ClipboardContent::new(t3.address()));
    app.frame(0.);
    click(&mut app, "continue");
    let discovery = t3.request(&mut app, "get /.well-known/oauth-protected-resource/mcp");
    click(&mut app, "cancel");
    drop(discovery);
    drop(revoke);
    wait(&mut app, |app| app.find("revocation-warning"));
    assert!(app.find_by_role("text", "An earlier approval may still be valid. On the T3 Code server you approved, revoke the matching Box Dev entry under Settings → Sharing & access.").is_ok());
    app.frame(61.);
    drop(app);
    let state = std::fs::read_to_string(&path).unwrap();
    assert!(!state.contains("dev-grant") && !state.contains(&t3.origin));
    let mut app = desktop_with_prefs(DEV, &vault, Prefs::at(&path));
    assert!(app.find("t3").is_some());
    assert!(app.find("revocation-warning").is_some());
    click(&mut app, "dismiss-revocation");
    assert!(app.find("revocation-warning").is_none());
    drop(app);
    let app = desktop_with_prefs(DEV, &vault, Prefs::at(&path));
    assert!(app.find("revocation-warning").is_none());
    assert!(t3.listener.accept().is_err());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_lost_token_response_warns_about_access_but_an_explicit_rejection_does_not() {
    let t3 = T3::new();
    let vault = Arc::new(Vault::default());
    let dir = std::env::temp_dir().join(format!("box-exchange-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("prefs.json");
    let launch = || desktop_with_prefs(BOX, &vault, Prefs::at(&path));
    let mut app = launch();
    let exchange = t3.exchange(&mut app, BOX.0);
    assert!(launch().find("revocation-warning").is_some());
    exchange.respond(400, "", json!({"error":"invalid_grant"}));
    wait(&mut app, |app| app.find("continue"));
    assert!(app.find("revocation-warning").is_none());
    assert!(launch().find("revocation-warning").is_none());

    let mut app = launch();
    std::fs::rename(&path, dir.join("saved")).unwrap();
    std::fs::create_dir(&path).unwrap();
    drop(t3.exchange(&mut app, BOX.0));
    wait(&mut app, |app| app.find("continue"));
    assert!(app.find("revocation-warning").is_some());
    assert!(app.find("retry-warning").is_some());
    std::fs::remove_dir(&path).unwrap();
    click(&mut app, "retry-warning");
    assert!(app.find("retry-warning").is_none());
    assert!(launch().find("revocation-warning").is_some());
    assert!(vault.items.lock().unwrap().is_empty());
    assert!(t3.listener.accept().is_err());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn an_unusable_grant_still_requires_a_revocation_warning_if_the_server_goes_offline() {
    let t3 = T3::new();
    let vault = Arc::new(Vault::default());
    let mut app = desktop(BOX, &vault);
    t3.exchange(&mut app, BOX.0).respond(
        200,
        "",
        json!({
            "access_token":"no-expiry", "token_type":"Bearer"
        }),
    );
    let revoke = t3.request(&mut app, "post /revoke");
    assert_eq!(pairs(&revoke.body)["token"], "no-expiry");
    drop(revoke);
    wait(&mut app, |app| app.find("continue"));
    assert!(app.find("revocation-warning").is_some());
    assert!(vault.items.lock().unwrap().is_empty());
}

#[test]
fn retry_finishes_pending_disconnect_before_allowing_another_grant() {
    let t3 = T3::new();
    let vault = Arc::new(Vault::default());
    let dir = std::env::temp_dir().join(format!("box-pending-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("prefs.json");
    let mut app = desktop_with_prefs(DEV, &vault, Prefs::at(&path));
    issue(t3.exchange(&mut app, DEV.0), "old-grant");
    t3.check(&mut app, "old-grant", json!([]), json!([]));
    std::fs::rename(&path, dir.join("before")).unwrap();
    std::fs::create_dir(&path).unwrap();
    vault.locked.store(true, Ordering::SeqCst);
    click(&mut app, "manage");
    click(&mut app, "disconnect");
    t3.request(&mut app, "post /revoke")
        .respond(200, "", json!({}));
    wait(&mut app, |app| app.find("retry"));
    assert!(app.find("cleanup-warning").is_some());
    std::fs::remove_dir(&path).unwrap();
    click(&mut app, "retry");
    wait(&mut app, |app| app.find("retry"));
    assert!(path.is_file());
    let saved = dir.join("saved");
    std::fs::rename(&path, &saved).unwrap();
    std::fs::create_dir(&path).unwrap();
    vault.locked.store(false, Ordering::SeqCst);
    click(&mut app, "retry");
    wait(&mut app, |app| app.find("retry"));
    assert!(vault.read(DEV.1).unwrap().is_none());
    std::fs::remove_dir(&path).unwrap();
    std::fs::rename(&saved, &path).unwrap();
    click(&mut app, "retry");
    wait(&mut app, |app| app.find("t3"));
    issue(t3.exchange(&mut app, DEV.0), "new-grant");
    t3.check(&mut app, "new-grant", json!([]), json!([]));
    drop(app);
    let mut app = desktop_with_prefs(DEV, &vault, Prefs::at(&path));
    t3.check(&mut app, "new-grant", json!([]), json!([]));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_disconnect_interrupted_by_keychain_lock_cannot_restore_the_grant_on_relaunch() {
    let t3 = T3::new();
    let vault = Arc::new(Vault::default());
    let dir = std::env::temp_dir().join(format!("box-disconnect-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("prefs.json");
    let mut app = desktop_with_prefs(DEV, &vault, Prefs::at(&path));
    issue(t3.exchange(&mut app, DEV.0), "dev-grant");
    t3.check(&mut app, "dev-grant", json!([]), json!([]));
    vault.locked.store(true, Ordering::SeqCst);
    click(&mut app, "manage");
    click(&mut app, "disconnect");
    let revoke = t3.request(&mut app, "post /revoke");
    wait(&mut app, |app| app.find("retry"));
    drop(app);
    drop(revoke);
    let state = std::fs::read_to_string(&path).unwrap();
    assert!(!state.contains("dev-grant") && !state.contains(&t3.origin));
    let app = desktop_with_prefs(DEV, &vault, Prefs::at(&path));
    assert!(app.find_by_role("text", "Finish removing access").is_ok());
    drop(app);
    vault.locked.store(false, Ordering::SeqCst);
    let app = desktop_with_prefs(DEV, &vault, Prefs::at(&path));
    assert!(app.find("t3").is_some());
    assert!(app.find("revocation-warning").is_some());
    assert!(vault.read(DEV.1).unwrap().is_none());
    assert!(t3.listener.accept().is_err());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn an_expired_grant_is_erased_before_the_first_request_on_startup() {
    let t3 = T3::new();
    let vault = Arc::new(Vault::default());
    for expires in [1, u64::MAX] {
        let record = json!({
            "server": t3.address(), "expires": expires, "token":"old-grant", "revoke": format!("{}/revoke", t3.origin)
        });
        vault
            .write(DEV.1, Some(&rune_json::to_vec(&record).unwrap()))
            .unwrap();
        let app = desktop(DEV, &vault);
        assert!(app.find_by_role("text", "Reconnect").is_ok());
        assert!(app.find_by_role("text", &t3.address()).is_ok());
        assert!(
            !String::from_utf8(vault.read(DEV.1).unwrap().unwrap())
                .unwrap()
                .contains("old-grant")
        );
        assert!(t3.listener.accept().is_err());
    }
}

#[test]
fn discovery_never_sends_registration_or_grant_data_to_another_server() {
    let t3 = T3::new();
    let other = T3::new();
    let vault = Arc::new(Vault::default());
    let mut app = desktop(DEV, &vault);
    app.set_viewport((460., 400.), 1.);
    app.frame(0.);
    app.focus_by_role("button", "T3 Code");
    press(&mut app, Key::Enter);
    command(&mut app, Key::Command('v'));
    let request = app.take_clipboard_read_requests().pop().unwrap();
    app.complete_clipboard_read(request.id, ClipboardContent::new(t3.address()));
    app.frame(0.);
    press(&mut app, Key::Tab);
    app.settle_all();
    let button = app.find_by_role("button", "Continue in T3 Code").unwrap();
    assert!(
        button.focused && button.rect[1] + button.rect[3] <= 400.,
        "{:?}",
        button.rect
    );
    press(&mut app, Key::Enter);
    t3.request(&mut app, "get /.well-known/oauth-protected-resource/mcp")
        .respond(
            200,
            "",
            json!({
                "resource": t3.address(), "authorization_servers":[t3.origin.as_str()]
            }),
        );
    let base = &t3.origin;
    t3.request(&mut app, "get /.well-known/oauth-authorization-server").respond(200, "", json!({
        "issuer": base.as_str(), "authorization_endpoint": format!("{base}/approve"),
        "token_endpoint": format!("{base}/token"), "registration_endpoint": format!("{}/register", other.origin),
        "revocation_endpoint": format!("{base}/revoke"), "code_challenge_methods_supported":["S256"]
    }));
    wait(&mut app, |app| app.find("paste-mcp"));
    assert!(other.listener.accept().is_err());
    assert!(app.take_url_requests().is_empty());
    assert!(vault.items.lock().unwrap().is_empty());
    click(&mut app, "tools");
    app.paste("hello");
    settle(&mut app);
    assert_eq!(app.state.result.text, "aGVsbG8=");
}

mod board;
