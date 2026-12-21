use super::{check, http, oauth::Grant};
use box_core::activity::{Link, Machine, MainThread, PullState, Status, Wait};
use rune::prefs::Prefs;
use rune_json::{Value, json, to_vec};
use rune_sha::{hex_lower, hmac_sha256};
use std::{
    collections::HashSet,
    fs,
    io::{self, ErrorKind, Write},
    os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
};

#[derive(Default)]
pub struct Saved {
    pub machines: Vec<(String, Machine)>,
    pub discard: HashSet<String>,
    pub cleanup_pending: bool,
    pub unreadable: HashSet<String>,
}

#[derive(Clone)]
pub struct Results {
    directory: Option<PathBuf>,
    edition: &'static str,
}

impl Results {
    pub fn new(prefs: &Prefs, edition: &'static str) -> Self {
        Self {
            directory: prefs
                .path()
                .map(|p| p.with_file_name(format!("{edition}.activity"))),
            edition,
        }
    }

    pub fn filename(&self, grant: &Grant, id: &str) -> String {
        let key = format!("{}\0{}\0{id}", self.edition, grant.server.0);
        hex_lower(&hmac_sha256(grant.token.as_bytes(), key.as_bytes()))
    }

    pub fn pending(&self) -> io::Result<HashSet<String>> {
        let Some(dir) = &self.directory else {
            return Ok(HashSet::new());
        };
        match fs::read_to_string(dir.with_extension("pending")) {
            Ok(names) => Ok(names.lines().map(str::to_owned).collect()),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(HashSet::new()),
            Err(error) => Err(error),
        }
    }

    pub fn clear(&self) -> io::Result<()> {
        if let Some(dir) = &self.directory {
            let mut failure = None;
            for entry in files(dir)? {
                if let Err(error) = erase(&entry.path()) {
                    failure = Some(error);
                }
            }
            if let Some(error) = failure {
                return Err(error);
            }
            missing_ok(fs::remove_file(dir.with_extension("pending")))?;
        }
        Ok(())
    }

    pub fn cleanup(&self, discard: &mut HashSet<String>) -> io::Result<()> {
        let Some(dir) = &self.directory else {
            discard.clear();
            return Ok(());
        };
        let path = dir.with_extension("pending");
        if discard.is_empty() {
            return erase(&path);
        }
        let record = |names: &HashSet<String>| {
            let list = names.iter().cloned().collect::<Vec<_>>().join("\n");
            replace(&path, list.as_bytes())
        };
        let count = discard.len();
        let recorded = record(discard);
        check_directory(dir)?;
        discard.retain(|name| erase(&dir.join(name)).is_err());
        if discard.is_empty() {
            erase(&path)
        } else if discard.len() < count {
            record(discard)
        } else {
            recorded
        }
    }

    pub fn save(&self, grant: &Grant, id: &str, machine: &Machine, at: i64) -> io::Result<()> {
        let Some(dir) = &self.directory else {
            return Ok(());
        };
        let threads = machine.threads(at).iter().map(encode).collect::<Vec<_>>();
        let record = json!({
            "machine":id, "name": &machine.name, "checked":at, "threads":threads,
            "grantExpires":grant.expires, "linkExpires":machine.link().expires()
        });
        let bytes = to_vec(&record).map_err(|_| ErrorKind::InvalidData)?;
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(dir)?;
        check_directory(dir)?;
        let path = dir.join(self.filename(grant, id));
        replace(&path, &bytes)
    }

    pub fn load(
        &self,
        grant: &Grant,
        now: i64,
        only: Option<&HashSet<String>>,
    ) -> io::Result<Saved> {
        let mut saved = Saved::default();
        let Some(dir) = &self.directory else {
            return Ok(saved);
        };
        let removed = self.pending()?;
        saved.cleanup_pending = !removed.is_empty();
        for entry in files(dir)? {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            if only.is_some_and(|names| !names.contains(&name)) {
                continue;
            }
            let kind = entry.file_type();
            if removed.contains(&name)
                || path.extension().is_some()
                || kind.as_ref().is_ok_and(|kind| !kind.is_file())
            {
                saved.discard.insert(name);
                continue;
            }
            let Ok(bytes) = kind.and_then(|_| fs::read(&path)) else {
                saved.unreadable.insert(name);
                continue;
            };
            if let Some(record) = http::decode(&bytes)
                && record["grantExpires"].as_u64() == Some(grant.expires)
                && let Some(id) = record["machine"]
                    .as_str()
                    .filter(|id| !id.trim().is_empty())
                && path == dir.join(self.filename(grant, id))
                && let Some(machine) = decode(&record, id, now)
            {
                saved.machines.push((id.to_owned(), machine));
            } else {
                saved.discard.insert(name);
            }
        }
        if saved
            .machines
            .iter()
            .filter(|(_, m)| m.link() == Link::Local)
            .count()
            > 1
        {
            saved.machines.retain(|(id, machine)| {
                if machine.link() != Link::Local {
                    return true;
                }
                saved.discard.insert(self.filename(grant, id));
                false
            });
        }
        Ok(saved)
    }
}

fn check_directory(dir: &Path) -> io::Result<()> {
    if dir.is_symlink() {
        return Err(ErrorKind::InvalidInput.into());
    }
    Ok(())
}

fn files(dir: &Path) -> io::Result<Vec<fs::DirEntry>> {
    check_directory(dir)?;
    let entries = match fs::read_dir(dir) {
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(vec![]),
        other => other?,
    };
    let mut files = Vec::new();
    for entry in entries {
        let entry = entry?;
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        let base = name.strip_suffix(".tmp").unwrap_or(name);
        if base.len() == 64 && base.bytes().all(|c| c.is_ascii_hexdigit()) {
            files.push(entry);
        }
    }
    Ok(files)
}

fn missing_ok(result: io::Result<()>) -> io::Result<()> {
    result.or_else(|error| match error.kind() {
        ErrorKind::NotFound => Ok(()),
        _ => Err(error),
    })
}

fn erase(path: &Path) -> io::Result<()> {
    missing_ok(fs::remove_file(path)).inspect_err(|_| {
        if let Ok(metadata) = path.symlink_metadata()
            && metadata.is_file()
            && metadata.nlink() == 1
            && let Ok(file) = fs::File::options().write(true).open(path)
            && let Ok(opened) = file.metadata()
            && opened.ino() == metadata.ino()
            && opened.dev() == metadata.dev()
            && opened.nlink() == 1
        {
            let _ = file.set_len(0);
        }
    })
}

fn replace(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let tmp = path.with_added_extension("tmp");
    missing_ok(fs::remove_file(&tmp))?;
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&tmp)?;
    file.write_all(bytes)
        .and_then(|_| fs::rename(&tmp, path))
        .inspect_err(|_| {
            let _ = fs::remove_file(tmp);
        })
}

fn encode(thread: &MainThread) -> Value {
    let status = match thread.status {
        Status::AwaitingResponse => "input",
        Status::InProgress => "running",
        Status::Waiting if thread.wait == Some(Wait::OtherAgent) => "blocked",
        Status::Waiting => "waiting",
        Status::Failed => "failed",
        Status::Interrupted => "interrupted",
        Status::Completed => "completed",
        Status::Cancelled => "cancelled",
        Status::RolledBack => "rolled_back",
        Status::Idle => "idle",
        Status::Unknown => "unknown",
    };
    let project = thread.project.as_ref();
    let icon = project
        .filter(|p| p.mark.is_some() || p.color.is_some())
        .map(|p| json!({"kind":"monogram", "text":p.mark.as_deref(), "color":p.color.as_deref()}));
    let group = thread
        .group
        .as_ref()
        .map(|g| json!({"id":&g.id, "name":&g.name}));
    let prs = thread
        .pull_requests
        .iter()
        .map(|pr| {
            let state = match pr.state {
                PullState::Open => "open",
                PullState::Merged => "merged",
                PullState::Closed => "closed",
                PullState::Unknown => "unknown",
            };
            json!({"number":pr.number, "state":state})
        })
        .collect::<Vec<_>>();
    json!({
        "id": &thread.id, "title": &thread.title, "project": project.map(|p| p.title.as_str()),
        "projectIcon": icon, "group":group, "provider":thread.provider,
        "pullRequests":prs, "subagents":thread.subagents,
        "status":status, "settled":thread.settled, "snoozedUntil": thread.snoozed_until,
        "updated":thread.updated
    })
}

fn optional_time(value: &Value) -> Option<Option<i64>> {
    if value.is_null() {
        Some(None)
    } else {
        value.as_i64().map(Some)
    }
}

fn decode(record: &Value, machine: &str, now: i64) -> Option<Machine> {
    let expires = optional_time(record.get("linkExpires")?)?;
    let checked = record["checked"].as_i64()?;
    if expires.is_some_and(|at| at <= now || at <= checked) || checked < 0 {
        return None;
    }
    let mut threads = Vec::new();
    for row in record["threads"].as_array()? {
        let signal = row["status"].as_str()?;
        let (status, wait) = Status::of(
            Some(signal == "input"),
            Some(signal == "blocked"),
            Some(signal),
        );
        let project = match row.get("project")? {
            Value::Null => None,
            value => Some(check::project(value.as_str()?, &row["projectIcon"])),
        };
        threads.push(MainThread {
            machine: machine.to_owned(),
            id: row["id"].as_str().filter(|id| !id.is_empty())?.to_owned(),
            title: row["title"].as_str()?.to_owned(),
            project,
            group: check::group(&row["group"]),
            provider: check::provider(&row["provider"]),
            pull_requests: check::pull_requests(row),
            subagents: row["subagents"].as_u64().unwrap_or_default() as usize,
            status,
            wait,
            settled: row["settled"].as_bool()?,
            snoozed_until: optional_time(row.get("snoozedUntil")?)?,
            updated: optional_time(row.get("updated")?)?,
        });
    }
    Some(Machine::restore(
        record["name"].as_str()?.into(),
        expires,
        checked,
        threads,
    ))
}
