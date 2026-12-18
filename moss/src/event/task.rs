// SPDX-FileCopyrightText: 2026 aerynOS Developers
// SPDX-License-Identifier: MPL-2.0

//! Tasks: units of work with a start and an end
//!
//! Each update about a task carries the task's [`Id`], and its first update,
//! [`Update::Started`], names the task it runs under. Consumers that need the
//! tree of tasks build it from those.
//!
//! Library code reports a task through its [`Handle`].

use std::{
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, Instant},
};

use super::{Event, Publisher};

pub use self::blit::Blit;
pub use self::extract::{ExtractPackage, ExtractPackages};
pub use self::fetch::{FetchPackage, FetchPackages};
pub use self::index::{HashPackage, IndexPackage, IndexPackages, WriteIndex};

pub mod blit;
pub mod extract;
pub mod fetch;
pub mod index;

/// A kind of task, and the update about it
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Task {
    FetchPackages(Update<fetch::PackagesInfo>),
    FetchPackage(Update<fetch::PackageInfo, fetch::PackageOutput>),
    IndexPackages(Update<index::PackagesInfo, index::PackagesOutput>),
    IndexPackage(Update<index::PackageInfo>),
    HashPackage(Update<index::HashInfo>),
    WriteIndex(Update<index::WriteInfo>),
    ExtractPackages(Update<extract::PackagesInfo, (), extract::PackagesDetail>),
    ExtractPackage(Update<extract::PackageInfo>),
    Blit(Update<blit::Info, blit::Output>),
}

/// A single update about a task
///
/// A task always sends [`Update::Started`] first and either [`Update::Completed`]
/// or [`Update::Aborted`] last.
///
/// - `I` describes the task, and is sent once when it starts
/// - `O` is what the task produced, sent once when it completes
/// - `D` is a fact the task found or decided while it ran
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Update<I, O = (), D = ()> {
    /// The task started, under `parent` if it has one
    Started { parent: Option<Id>, info: I },
    /// How far along the task is
    ///
    /// Each update carries the full position, so a consumer can drop updates.
    Progress {
        current: u64,
        total: Option<u64>,
        unit: Unit,
    },
    /// A fact the task found or decided while it ran
    Detail(D),
    /// The task finished successfully
    Completed(O),
    /// The task stopped before it finished, such as from an error
    Aborted,
}

/// Identifies a task, unique across the whole process
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Id(u64);

impl From<Id> for u64 {
    fn from(id: Id) -> Self {
        id.0
    }
}

/// What an [`Update::Progress`] counts
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unit {
    Items,
    Bytes,
}

/// A running task
///
/// Each kind of task has an alias for its handle type, such as [`Blit`], so code
/// can name it without spelling out its info, output and detail types.
///
/// Library code starts a root task from a [`Publisher`], and a child task from its
/// parent's handle. Each kind of task has its own methods for the children it may
/// start, so a task can't be started in the wrong place.
///
/// A child borrows its parent, so the parent can't finish first. Dropping a handle
/// without completing it sends [`Update::Aborted`], so a task left early by `?` is
/// still finished for subscribers.
#[must_use]
pub struct Handle<'p, I, O = (), D = ()> {
    id: Id,
    publisher: &'p Publisher,
    wrap: fn(Update<I, O, D>) -> Task,
    finished: bool,
}

impl<'p, I, O, D> Handle<'p, I, O, D> {
    /// Start a task with no parent
    fn root(publisher: &'p Publisher, wrap: fn(Update<I, O, D>) -> Task, info: I) -> Self {
        Self::start(publisher, None, wrap, info)
    }

    fn start(publisher: &'p Publisher, parent: Option<Id>, wrap: fn(Update<I, O, D>) -> Task, info: I) -> Self {
        static NEXT_ID: AtomicU64 = AtomicU64::new(0);

        let handle = Self {
            id: Id(NEXT_ID.fetch_add(1, Ordering::Relaxed)),
            publisher,
            wrap,
            finished: false,
        };
        handle.send(Update::Started { parent, info });
        handle
    }

    /// Start a task under this one
    fn child<I2, O2, D2>(&self, wrap: fn(Update<I2, O2, D2>) -> Task, info: I2) -> Handle<'_, I2, O2, D2> {
        Handle::start(self.publisher, Some(self.id), wrap, info)
    }

    /// Start reporting progress towards `total`, beginning at zero
    pub(crate) fn start_progress(&self, total: Option<u64>, unit: Unit) -> Progress<'_, Self> {
        let progress = Progress {
            handle: self,
            started: Instant::now(),
            sent: AtomicU64::new(NEVER_SENT),
            current: AtomicU64::new(0),
            total,
            unit,
        };
        progress.send(0);
        progress
    }

    /// Report a fact found or decided while the task runs
    pub(crate) fn report_detail(&self, detail: D) {
        self.send(Update::Detail(detail));
    }

    /// Report that the task finished successfully
    pub(crate) fn complete(mut self, output: O) {
        self.finished = true;
        self.send(Update::Completed(output));
    }

    fn send(&self, update: Update<I, O, D>) {
        self.publisher.publish(Event::Task {
            id: self.id,
            task: (self.wrap)(update),
        });
    }
}

mod sealed {
    use super::Unit;

    /// A handle that progress can be reported through
    ///
    /// Public only so it can bound [`Progress`](super::Progress). It sits in a
    /// private module, so nothing outside this crate can name or implement it.
    pub trait ReportProgress {
        fn report_progress(&self, current: u64, total: Option<u64>, unit: Unit);
    }
}

use self::sealed::ReportProgress;

impl<I, O, D> ReportProgress for Handle<'_, I, O, D> {
    fn report_progress(&self, current: u64, total: Option<u64>, unit: Unit) {
        self.send(Update::Progress { current, total, unit });
    }
}

impl<I, O, D> Drop for Handle<'_, I, O, D> {
    fn drop(&mut self) {
        if !self.finished {
            self.send(Update::Aborted);
        }
    }
}

/// Reports the progress of the task that `H` is the handle of
///
/// For example, `Progress<'_, Blit>` reports the progress of a blit.
///
/// Safe to share between threads, so parallel work can report progress together.
/// Updates are sent at most 10 times a second, except the one that reaches `total`.
pub struct Progress<'h, H> {
    handle: &'h H,
    started: Instant,
    /// When an update was last sent, in nanoseconds since `started`
    sent: AtomicU64,
    current: AtomicU64,
    total: Option<u64>,
    unit: Unit,
}

const NEVER_SENT: u64 = u64::MAX;
const MIN_INTERVAL: Duration = Duration::from_millis(100);

impl<H: ReportProgress> Progress<'_, H> {
    /// Set the current position
    pub(crate) fn set(&self, current: u64) {
        self.current.store(current, Ordering::Relaxed);
        self.send(current);
    }

    /// Move the position forward by `delta`
    pub(crate) fn increment(&self, delta: u64) {
        let current = self.current.fetch_add(delta, Ordering::Relaxed) + delta;
        self.send(current);
    }

    fn send(&self, current: u64) {
        let now = self.started.elapsed().as_nanos() as u64;
        let sent = self.sent.load(Ordering::Relaxed);
        let reached_total = self.total == Some(current);

        if !reached_total && sent != NEVER_SENT && now.saturating_sub(sent) < MIN_INTERVAL.as_nanos() as u64 {
            return;
        }
        // Another thread sent an update since we looked, so this one isn't needed
        if !reached_total
            && self
                .sent
                .compare_exchange(sent, now, Ordering::Relaxed, Ordering::Relaxed)
                .is_err()
        {
            return;
        }
        if reached_total {
            self.sent.store(now, Ordering::Relaxed);
        }

        self.handle.report_progress(current, self.total, self.unit);
    }
}
