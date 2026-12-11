<!--
SPDX-FileCopyrightText: 2026 aerynOS Developers
SPDX-License-Identifier: MPL-2.0
-->

# RFC: Events instead of shell output in the moss library

## Why

The moss library prints to the terminal. It draws progress bars, calls `println!` and
prints column listings in many places. This causes three problems:

- boulder uses the moss library, but it cannot control how moss output looks.
- Progress also goes through `tracing` as an informal format (`event_type = "progress_*"`).
  Scripts depend on that format, but it has no schema.
- Library users get text, and nothing typed to work with.

This proposal changes the library to report events instead. An event is plain data that
says what the library did. The caller decides how to show events: as progress bars, as
JSON, or not at all. `tracing` then goes back to diagnostics only.

## Overview

The library does its work in tasks. A task is a unit of work with a start and an end,
such as fetching one package. A task can run under another task. For example, a
`FetchPackage` task runs under the `FetchPackages` task that fetches the whole set.

For each change to a task, the library sends an event. The event says which task it is
about and what happened: the task started, made progress, found a fact, completed, or
aborted. Each task has an id, and its first event names the task it runs under. A
consumer that needs the tree of tasks builds it from those two facts.

The library sends events to a publisher. The caller creates the publisher and gives it
subscribers. A subscriber receives every event. The moss CLI has three subscribers:

```
moss lib ── events ──▶ Publisher ─┬─▶ Human   (progress bars and messages)
                                  ├─▶ Json    (one line per event)
                                  └─▶ Timing  (a tree of tasks with durations)
```

Library code starts tasks through handles. A handle is the running task. It sends the
task's events, and it only lets library code start the children that the task allows.

## The event type

Every event is a task update. The `Task` enum has one variant per kind of task. Each
variant holds an `Update`, which says what happened to the task.

```rust
pub enum Event {
    Task { id: Id, task: Task },
}

pub enum Task {
    FetchPackages(Update<fetch::PackagesInfo>),
    FetchPackage(Update<fetch::PackageInfo, fetch::PackageOutput>),
    // ...one variant per kind of task
}

pub enum Update<I, O = (), D = ()> {
    Started { parent: Option<Id>, info: I },
    Progress { current: u64, total: Option<u64>, unit: Unit },
    Detail(D),
    Completed(O),
    Aborted,
}
```

The three type parameters tie each update to its kind of task:

- `I` (info) describes the task. The task sends it once, when it starts.
- `O` (output) is what the task produced. The task sends it once, when it completes.
- `D` (detail) is a fact that the task found while it ran, such as a skipped package.

Because of these parameters, a `FetchPackage` task can only complete with a
`PackageOutput`. The compiler rejects any other output.

`parent` is only on `Started`, because a task cannot change its parent while it runs.

Each `Progress` update carries the full position. A consumer can therefore drop updates
without losing its place.

## Sending events

Library code starts a root task from the publisher, and a child task from the handle of
its parent:

```rust
let fetch = client.events.fetch_packages(fetch::PackagesInfo { count });
let total = fetch.start_progress(Some(count), Unit::Items);

let nano = fetch.fetch_package(fetch::PackageInfo { name });
let bytes = nano.start_progress(size, Unit::Bytes);
// bytes.set(n) while downloading...
nano.complete(fetch::PackageOutput { path });

total.increment(1);
fetch.complete(());
```

Each kind of task has an alias for its handle type, named after the task, and `task`
re-exports these aliases:

```rust
pub type FetchPackages<'p> = Handle<'p, fetch::PackagesInfo>;
pub type FetchPackage<'p> = Handle<'p, fetch::PackageInfo, fetch::PackageOutput>;
```

Each kind of task has methods for the children it can start. These methods are plain
methods on the handle type for that task. No trait is involved:

```rust
impl FetchPackages<'_> {
    pub(crate) fn fetch_package(&self, info: fetch::PackageInfo) -> FetchPackage<'_> {
        self.child(Task::FetchPackage, info)
    }
}
```

A `FetchPackage` handle has no `fetch_package` method, so a task cannot start in the
wrong place. A task that can run in more than one place, such as `Blit`, gets one method
on each parent that can start it. For this to work, each kind of task must have its own
info type.

Handles also give these guarantees:

- A child borrows its parent. The parent therefore cannot complete before its children.
- If a handle is dropped before it completes, it sends `Aborted`. A task that `?` leaves
  early still ends for subscribers.
- `Progress` sends at most 10 updates a second. It always sends the update that reaches
  `total`.
- Handles and `Progress` are `Sync`, so rayon workers can start children and report
  progress.

`Progress` takes the handle type as its parameter, so `Progress<'_, task::Blit>` is the
progress of a blit.

Lower layers take a handle and do not need to know where they are in the tree. For
example, `blit_root` takes a `task::Blit` handle. Extraction starts that handle under each
package, and an install starts it as a root task.

## Subscribers

A subscriber implements one method:

```rust
pub trait Subscriber: Send + Sync {
    fn event(&self, event: &Event);
}
```

The library calls subscribers inline, on the thread that sent the event. A subscriber
must obey these rules:

- It must return quickly and never block. moss downloads on a single-thread runtime, so
  a slow subscriber stops the downloads.
- It must not start long-lived threads. Some operations, such as cloning into a
  container, need the process to have one thread. Any thread a subscriber starts must
  stop when its task finishes.
- It must not call back into moss, enter an async runtime, or panic.

Output that comes before or after a call, such as a listing or a result, comes from
return values, not events.

## The CLI

The CLI adds two global flags:

| Flag | Effect |
|---|---|
| `--format human` (default) | The same bars and messages as before |
| `--format json` | One JSON object per event, on stdout |
| `--timing` | A tree of tasks with durations, on stderr when the command finishes |

The JSON format belongs to the JSON subscriber, not to the library types. The library
event types do not derive `Serialize`. The JSON subscriber maps each event to its own
flat line:

```json
{"task":"fetch_package","id":2,"update":"started","parent":1,"info":{"name":"nano"}}
{"task":"fetch_package","id":2,"update":"progress","current":512,"total":1024,"unit":"bytes"}
{"task":"fetch_package","id":2,"update":"completed","output":{"path":"/tmp/nano.stone"}}
```

A change to a library type therefore does not change the JSON format. The mapping is an
exhaustive `match`, so a new kind of task does not compile until it has a JSON form.

The timing report looks like this:

```
Timing
extract_packages 2 packages                                    91.2ms
├─ extract_package repo/bash-completion-2.11-1-1-x86_64.stone  75.0ms
│  └─ blit 753 entries                                          8.2ms
└─ extract_package repo/pineapple-1-1-1-x86_64.stone            0.6ms
   └─ blit 5 entries                                            0.4ms
```

## Not in this proposal

The following work comes later:

- Notices. Some output is not a task, for example the repository format warning that
  `handle_outdated.rs` prints when the client opens. These become a second `Event`
  variant.
- Prompts. Confirmations move out of the library through a trait that the CLI provides.
- A `Shell` in the CLI. It holds format, verbosity and color, and it gates the CLI's own
  output, so that `--quiet` and `--verbose` apply to everything.
- A shared `moss_shell` crate. The human subscriber moves out of the moss binary so that
  boulder can use it. This needs the moss library and the binary to be separate crates
  first.

## Terms

| Term | Meaning |
|---|---|
| Task | A unit of work with a start and an end |
| Event | Plain data about a change to a task |
| Update | What happened to a task: started, progress, detail, completed, aborted |
| Info | Describes a task, sent when it starts |
| Output | What a task produced, sent when it completes |
| Detail | A fact a task found while it ran |
| Publisher | Sends each event to its subscribers |
| Subscriber | Receives every event and decides how to show it |
| Handle | A running task, used by library code to send its events and start its children |
