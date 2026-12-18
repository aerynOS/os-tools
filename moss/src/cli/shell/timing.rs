// SPDX-FileCopyrightText: 2026 aerynOS Developers
// SPDX-License-Identifier: MPL-2.0

use std::{
    collections::HashMap,
    sync::Mutex,
    time::{Duration, Instant},
};

use moss::{
    Event,
    event::{
        self, Task,
        task::{Id, Update},
    },
};
use tui::Styled;

/// Records how long each task took, to report as a tree once the command finishes
#[derive(Default)]
pub struct Timing {
    tasks: Mutex<Tasks>,
}

#[derive(Default)]
struct Tasks {
    nodes: Vec<Node>,
    index: HashMap<Id, usize>,
}

struct Node {
    id: Id,
    parent: Option<Id>,
    name: &'static str,
    label: String,
    started: Instant,
    finished: Option<(Instant, End)>,
}

#[derive(Clone, Copy)]
enum End {
    Completed,
    Aborted,
}

impl event::Subscriber for Timing {
    fn event(&self, event: &Event) {
        let Event::Task { id, task } = event;
        let id = *id;

        match task {
            Task::FetchPackages(update) => self.task(id, update, "fetch_packages", |i| format!("{} packages", i.count)),
            Task::FetchPackage(update) => self.task(id, update, "fetch_package", |i| i.name.to_string()),
            Task::IndexPackages(update) => self.task(id, update, "index_packages", |i| format!("{} files", i.count)),
            Task::IndexPackage(update) => self.task(id, update, "index_package", |i| i.path.display().to_string()),
            Task::HashPackage(update) => self.task(id, update, "hash_package", |i| format!("{} bytes", i.size)),
            Task::WriteIndex(update) => self.task(id, update, "write_index", |i| i.path.display().to_string()),
            Task::ExtractPackages(update) => {
                self.task(id, update, "extract_packages", |i| format!("{} packages", i.count));
            }
            Task::ExtractPackage(update) => self.task(id, update, "extract_package", |i| i.path.display().to_string()),
            Task::Blit(update) => self.task(id, update, "blit", |i| format!("{} entries", i.total)),
        }
    }
}

impl Timing {
    fn task<I, O, D>(&self, id: Id, update: &Update<I, O, D>, name: &'static str, label: impl FnOnce(&I) -> String) {
        let now = Instant::now();
        let mut tasks = self.tasks.lock().unwrap();

        match update {
            Update::Started { parent, info } => {
                let index = tasks.nodes.len();
                tasks.nodes.push(Node {
                    id,
                    parent: *parent,
                    name,
                    label: label(info),
                    started: now,
                    finished: None,
                });
                tasks.index.insert(id, index);
            }
            Update::Completed(_) => tasks.finish(id, now, End::Completed),
            Update::Aborted => tasks.finish(id, now, End::Aborted),
            Update::Progress { .. } | Update::Detail(_) => {}
        }
    }

    /// Print the task tree with durations to stderr, so it never mixes with stdout
    pub fn report(&self) {
        let tasks = self.tasks.lock().unwrap();

        let mut lines = vec![];
        for (index, node) in tasks.nodes.iter().enumerate() {
            if node.parent.is_none() {
                tasks.lines(index, "", "", &mut lines);
            }
        }

        let width = lines
            .iter()
            .map(|(text, _)| text.chars().count())
            .max()
            .unwrap_or_default();
        let timing_width = lines.iter().map(|(_, timing)| timing.len()).max().unwrap_or_default();

        eprintln!("\n{}", "Timing".bold());
        for (text, timing) in lines {
            let padding = width - text.chars().count();
            eprintln!(
                "{text}{}  {}",
                " ".repeat(padding),
                format!("{timing:>timing_width$}").dim()
            );
        }
    }
}

impl Tasks {
    fn finish(&mut self, id: Id, now: Instant, end: End) {
        if let Some(&index) = self.index.get(&id) {
            self.nodes[index].finished = Some((now, end));
        }
    }

    fn lines(&self, index: usize, prefix: &str, child_prefix: &str, lines: &mut Vec<(String, String)>) {
        let node = &self.nodes[index];

        let timing = match node.finished {
            Some((finished, End::Completed)) => format_duration(finished - node.started),
            Some((finished, End::Aborted)) => format!("{} (aborted)", format_duration(finished - node.started)),
            None => "(unfinished)".to_owned(),
        };
        lines.push((format!("{prefix}{} {}", node.name, node.label), timing));

        let children = self
            .nodes
            .iter()
            .enumerate()
            .filter(|(_, child)| child.parent == Some(node.id))
            .map(|(i, _)| i)
            .collect::<Vec<_>>();

        for (position, child) in children.iter().enumerate() {
            let last = position == children.len() - 1;
            let (branch, continuation) = if last { ("└─ ", "   ") } else { ("├─ ", "│  ") };
            self.lines(
                *child,
                &format!("{child_prefix}{branch}"),
                &format!("{child_prefix}{continuation}"),
                lines,
            );
        }
    }
}

fn format_duration(duration: Duration) -> String {
    if duration < Duration::from_secs(1) {
        format!("{:.1}ms", duration.as_secs_f64() * 1_000.0)
    } else {
        format!("{:.2}s", duration.as_secs_f64())
    }
}
