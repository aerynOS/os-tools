// SPDX-FileCopyrightText: 2026 aerynOS Developers
// SPDX-License-Identifier: MPL-2.0

//! The json output format
//!
//! This format is what scripts and other tools rely on, so it's defined here rather
//! than derived from moss's event types. A change to those types doesn't change
//! this format until the mapping below is changed on purpose.

use std::io::{self, Write};

use moss::{
    Event,
    event::{
        self, Task,
        task::{Id, Unit, Update, extract},
    },
};
use serde::Serialize;
use serde_json::{Value, json};

/// Writes each event to stdout as one line of json
///
/// Each line is one update about one task:
///
/// ```json
/// {"task":"fetch_package","id":2,"update":"started","parent":1,"info":{"name":"nano"}}
/// {"task":"fetch_package","id":2,"update":"progress","current":512,"total":1024,"unit":"bytes"}
/// {"task":"fetch_package","id":2,"update":"completed","output":{"path":"/tmp/nano.stone"}}
/// ```
pub struct Json;

impl event::Subscriber for Json {
    fn event(&self, event: &Event) {
        match serde_json::to_string(&Line::from(event)) {
            Ok(line) => {
                let _ = writeln!(io::stdout().lock(), "{line}");
            }
            Err(error) => tracing::error!(%error, "Failed to write event as json"),
        }
    }
}

#[derive(Serialize)]
struct Line {
    task: &'static str,
    id: u64,
    #[serde(flatten)]
    update: LineUpdate,
}

#[derive(Serialize)]
#[serde(tag = "update", rename_all = "snake_case")]
enum LineUpdate {
    Started {
        parent: Option<u64>,
        info: Value,
    },
    Progress {
        current: u64,
        total: Option<u64>,
        unit: &'static str,
    },
    Detail {
        detail: Value,
    },
    Completed {
        output: Value,
    },
    Aborted,
}

impl From<&Event> for Line {
    fn from(event: &Event) -> Self {
        let Event::Task { id, task } = event;

        match task {
            Task::FetchPackages(update) => line(
                "fetch_packages",
                *id,
                update,
                |i| json!({ "count": i.count }),
                none,
                none,
            ),
            Task::FetchPackage(update) => line(
                "fetch_package",
                *id,
                update,
                |i| json!({ "name": i.name.as_str() }),
                |o| json!({ "path": o.path.to_string_lossy() }),
                none,
            ),
            Task::IndexPackages(update) => line(
                "index_packages",
                *id,
                update,
                |i| json!({ "count": i.count }),
                |o| json!({ "path": o.path.to_string_lossy() }),
                none,
            ),
            Task::IndexPackage(update) => line(
                "index_package",
                *id,
                update,
                |i| json!({ "path": i.path.to_string_lossy() }),
                none,
                none,
            ),
            Task::HashPackage(update) => line("hash_package", *id, update, |i| json!({ "size": i.size }), none, none),
            Task::WriteIndex(update) => line(
                "write_index",
                *id,
                update,
                |i| json!({ "path": i.path.to_string_lossy() }),
                none,
                none,
            ),
            Task::ExtractPackages(update) => line(
                "extract_packages",
                *id,
                update,
                |i| json!({ "count": i.count }),
                none,
                |d| match d {
                    extract::PackagesDetail::Skipped { path } => {
                        json!({ "kind": "skipped", "path": path.to_string_lossy() })
                    }
                },
            ),
            Task::ExtractPackage(update) => line(
                "extract_package",
                *id,
                update,
                |i| json!({ "path": i.path.to_string_lossy(), "root": i.root.to_string_lossy() }),
                none,
                none,
            ),
            Task::Blit(update) => line(
                "blit",
                *id,
                update,
                |i| json!({ "total": i.total }),
                |o| json!({ "entries": o.entries, "elapsed_secs": o.elapsed.as_secs_f64() }),
                none,
            ),
        }
    }
}

fn line<I, O, D>(
    task: &'static str,
    id: Id,
    update: &Update<I, O, D>,
    info: impl FnOnce(&I) -> Value,
    output: impl FnOnce(&O) -> Value,
    detail: impl FnOnce(&D) -> Value,
) -> Line {
    let update = match update {
        Update::Started { parent, info: i } => LineUpdate::Started {
            parent: parent.map(u64::from),
            info: info(i),
        },
        Update::Progress { current, total, unit } => LineUpdate::Progress {
            current: *current,
            total: *total,
            unit: match unit {
                Unit::Items => "items",
                Unit::Bytes => "bytes",
            },
        },
        Update::Detail(d) => LineUpdate::Detail { detail: detail(d) },
        Update::Completed(o) => LineUpdate::Completed { output: output(o) },
        Update::Aborted => LineUpdate::Aborted,
    };

    Line {
        task,
        id: id.into(),
        update,
    }
}

/// For a task with no info, output or detail of that kind
fn none<T>(_: &T) -> Value {
    Value::Null
}
