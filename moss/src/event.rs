// SPDX-FileCopyrightText: 2026 aerynOS Developers
// SPDX-License-Identifier: MPL-2.0

//! Events moss reports instead of printing to the shell
//!
//! Events are sent to the [`Subscriber`]s of a [`Publisher`] that the caller
//! provides. The caller decides how to present them, such as progress bars, json
//! or nothing at all.
//!
//! Every event is plain data. Today every event is about a [`task`]: a unit of
//! work with a start and an end.

use std::sync::Arc;

pub use self::task::Task;

pub mod task;

/// Something moss reports
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// An update about a task
    Task { id: task::Id, task: Task },
}

/// Receives every [`Event`] moss reports
///
/// Events are delivered as they happen, on whichever thread reported them, including
/// from within async code. To avoid stalling moss, a subscriber must return quickly
/// and never block, must not call back into moss and must not panic.
///
/// Some operations, such as cloning into a container, need the process to be single
/// threaded. Any thread a subscriber starts must stop by the time the task it was
/// started for finishes, so slow work should be buffered and done once moss returns.
pub trait Subscriber: Send + Sync {
    fn event(&self, event: &Event);
}

/// Sends each [`Event`] to every subscriber, in order
///
/// Without subscribers, events are dropped.
#[derive(Clone, Default)]
pub struct Publisher {
    subscribers: Vec<Arc<dyn Subscriber>>,
}

impl Publisher {
    pub fn new(subscribers: impl IntoIterator<Item = Arc<dyn Subscriber>>) -> Self {
        Self {
            subscribers: subscribers.into_iter().collect(),
        }
    }

    fn publish(&self, event: Event) {
        for subscriber in &self.subscribers {
            subscriber.event(&event);
        }
    }
}
