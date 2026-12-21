use super::{
    http::{self, Reply},
    oauth::{self, Grant},
};
use box_core::activity::{Failure, MainThread, Status, snooze, subagent};
use rune_json::{Value, json};
use rune_time::CivilDateTime;
use std::{collections::HashMap, sync::Weak};

pub enum Read {
    Complete(Vec<MainThread>),
    Failed(Failure),
    Unauthorized,
}

pub fn this_mac(name: &str, grant: &Grant, attempt: &Weak<()>) -> Read {
    let mut id = 0;
    let mut call = |tool: &str, arguments: Value| {
        if attempt.strong_count() == 0 || oauth::now() >= grant.expires {
            return Reply::Unauthorized;
        }
        id += 1;
        http::call(name, grant, id, tool, arguments)
    };
    let machine = match call("t3_environment_links", json!({})) {
        Reply::Data(links) => match links["environmentId"].as_str() {
            Some(machine) if !machine.is_empty() => machine.to_owned(),
            _ => return Read::Failed(Failure::Unavailable),
        },
        Reply::Unauthorized => return Read::Unauthorized,
        Reply::Failed => return Read::Failed(Failure::Unavailable),
    };
    let mut projects = HashMap::new();
    if let Err(read) = pages(&mut call, "t3_project_list", json!({}), "projects", |row| {
        if let (Some(id), Some(title)) = (row["id"].as_str(), row["title"].as_str()) {
            projects.insert(id.to_owned(), title.to_owned());
        }
    }) {
        return read;
    }
    let mut threads = Vec::new();
    let everything = json!({"allProjects": true, "includeSubagents": false});
    if let Err(read) = pages(&mut call, "t3_thread_list", everything, "threads", |row| {
        threads.extend(main_thread(&machine, row, &projects));
    }) {
        return read;
    }
    Read::Complete(threads)
}

fn pages(
    call: &mut impl FnMut(&str, Value) -> Reply,
    tool: &str,
    mut arguments: Value,
    rows: &str,
    mut each: impl FnMut(&Value),
) -> Result<(), Read> {
    let mut cursor = 0;
    loop {
        arguments["cursor"] = cursor.into();
        arguments["limit"] = 50.into();
        let page = match call(tool, arguments.clone()) {
            Reply::Data(page) => page,
            Reply::Unauthorized => return Err(Read::Unauthorized),
            Reply::Failed => return Err(Read::Failed(Failure::Incomplete)),
        };
        let next = page
            .get("nextCursor")
            .map(|next| (next.is_null(), next.as_u64()));
        let (Some(page), Some(next)) = (page[rows].as_array(), next) else {
            return Err(Read::Failed(Failure::Incomplete));
        };
        page.iter().for_each(&mut each);
        cursor = match next {
            (true, _) => return Ok(()),
            (false, Some(next)) if next > cursor => next,
            _ => return Err(Read::Failed(Failure::Incomplete)),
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
