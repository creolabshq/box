use super::{
    http::{self, Reply},
    oauth::{self, Grant},
};
use box_core::activity::{Failure, Link, MainThread, Status, snooze, subagent};
use rune_json::{Value, json};
use rune_time::CivilDateTime;
use std::{
    collections::{HashMap, HashSet},
    sync::Weak,
};

pub enum Error {
    Failed(Failure),
    ServerUnavailable(Failure),
    Unauthorized,
}

pub struct Target {
    pub id: String,
    pub label: String,
    pub link: Link,
}

impl Target {
    pub fn local(id: &str) -> Self {
        Self {
            id: id.to_owned(),
            label: "This Mac".into(),
            link: Link::Local,
        }
    }
}

pub struct Discovery {
    pub local: Target,
    pub links: Links,
}

pub enum Links {
    Complete(Vec<Target>),
    Incomplete { expired: HashSet<String> },
}

pub fn discover(name: &str, grant: &Grant, attempt: &Weak<()>) -> Result<Discovery, Error> {
    if attempt.strong_count() == 0 || oauth::now() >= grant.expires {
        return Err(Error::Unauthorized);
    }
    match http::call(name, grant, 1, "t3_environment_links", json!({})) {
        Reply::Data(data) => {
            let id = machine_id(&data).ok_or(Error::Failed(Failure::Unavailable))?;
            Ok(Discovery {
                local: Target::local(id),
                links: links(&data, id),
            })
        }
        Reply::Unauthorized => Err(Error::Unauthorized),
        Reply::Failed | Reply::Unavailable | Reply::ServerUnavailable => {
            Err(Error::Failed(Failure::Unavailable))
        }
    }
}

fn machine_id(row: &Value) -> Option<&str> {
    row["environmentId"]
        .as_str()
        .filter(|s| !s.trim().is_empty())
}

fn links(data: &Value, local: &str) -> Links {
    let mut expired = HashSet::new();
    let Some(rows) = data["links"].as_array() else {
        return Links::Incomplete { expired };
    };
    let mut seen = HashSet::from([local]);
    let targets: Vec<_> = rows
        .iter()
        .filter_map(|row| {
            let id = machine_id(row)?;
            let status = row["status"].as_str();
            if !seen.insert(id) {
                if status != Some("expired") {
                    expired.remove(id);
                }
                return None;
            }
            let link = match status? {
                "reachable" => Link::Reachable(time(&row["expiresAt"])?),
                "unreachable" => Link::Unreachable(time(&row["expiresAt"])?),
                "expired" => {
                    expired.insert(id.to_owned());
                    Link::Expired
                }
                _ => return None,
            };
            Some(Target {
                id: id.to_owned(),
                label: row["label"].as_str()?.to_owned(),
                link,
            })
        })
        .collect();
    if targets.len() == rows.len() {
        Links::Complete(targets)
    } else {
        Links::Incomplete { expired }
    }
}

pub fn read(
    name: &str,
    grant: &Grant,
    machine: &str,
    remote: bool,
    attempt: &Weak<()>,
) -> Result<Vec<MainThread>, Error> {
    let mut id = 0;
    let mut call = |tool: &str, mut arguments: Value| {
        if attempt.strong_count() == 0 || oauth::now() >= grant.expires {
            return Err(Error::Unauthorized);
        }
        if remote {
            arguments["environmentId"] = machine.into();
        }
        id += 1;
        let failure = if id == 1 {
            Failure::Unavailable
        } else {
            Failure::Incomplete
        };
        match http::call(name, grant, id, tool, arguments) {
            Reply::Data(page) => Ok(page),
            Reply::Unauthorized => Err(Error::Unauthorized),
            Reply::Failed => Err(Error::Failed(failure)),
            Reply::Unavailable if remote => Err(Error::Failed(failure)),
            Reply::Unavailable | Reply::ServerUnavailable => Err(Error::ServerUnavailable(failure)),
        }
    };
    let mut projects = HashMap::new();
    pages(&mut call, "t3_project_list", json!({}), "projects", |row| {
        if let (Some(id), Some(title)) = (row["id"].as_str(), row["title"].as_str()) {
            projects.insert(id.to_owned(), title.to_owned());
        }
    })?;
    let mut threads = Vec::new();
    let everything = json!({"allProjects": true, "includeSubagents": false});
    pages(&mut call, "t3_thread_list", everything, "threads", |row| {
        threads.extend(main_thread(machine, row, &projects));
    })?;
    Ok(threads)
}

fn pages(
    call: &mut impl FnMut(&str, Value) -> Result<Value, Error>,
    tool: &str,
    mut arguments: Value,
    rows: &str,
    mut each: impl FnMut(&Value),
) -> Result<(), Error> {
    let mut cursor = 0;
    loop {
        arguments["cursor"] = cursor.into();
        arguments["limit"] = 50.into();
        let page = call(tool, arguments.clone())?;
        let next = page
            .get("nextCursor")
            .map(|next| (next.is_null(), next.as_u64()));
        let (Some(page), Some(next)) = (page[rows].as_array(), next) else {
            return Err(Error::Failed(Failure::Incomplete));
        };
        page.iter().for_each(&mut each);
        cursor = match next {
            (true, _) => return Ok(()),
            (false, Some(next)) if next > cursor => next,
            _ => return Err(Error::Failed(Failure::Incomplete)),
        };
    }
}

fn main_thread(
    machine: &str,
    row: &Value,
    projects: &HashMap<String, String>,
) -> Option<MainThread> {
    let id = row["threadId"].as_str().filter(|id| !id.is_empty())?;
    let delegated = row.get("delegatedFrom").is_some_and(|from| !from.is_null());
    let provider_run = row["readOnly"].as_bool() == Some(true);
    if subagent(
        row["relationshipToParent"].as_str(),
        delegated,
        provider_run,
    ) {
        return None;
    }
    let (status, wait) = Status::of(
        row["waitingForInput"].as_bool(),
        row["blockedOnThreadWait"].as_bool(),
        row["status"].as_str(),
    );
    Some(MainThread {
        machine: machine.to_owned(),
        id: id.to_owned(),
        title: row["title"].as_str().unwrap_or_default().to_owned(),
        project: row["projectId"]
            .as_str()
            .and_then(|project| projects.get(project))
            .cloned(),
        status,
        wait,
        settled: row["settled"].as_bool() == Some(true),
        snoozed_until: snooze(row["snoozed"].as_bool(), time(&row["snoozedUntil"])),
        updated: time(&row["updatedAt"]),
    })
}

fn time(value: &Value) -> Option<i64> {
    let nanos = CivilDateTime::parse_rfc3339(value.as_str()?)
        .ok()?
        .to_unix_nanos()
        .ok()?;
    i64::try_from(nanos.div_euclid(1_000_000)).ok()
}
