// SPDX-FileCopyrightText: 2026 aerynOS Developers
// SPDX-License-Identifier: MPL-2.0

//! Writing a filesystem tree to disk

use std::time::Duration;

use super::{Handle, Publisher, Task};

/// Writing a tree of `total` entries, with progress counting entries
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Info {
    pub total: u64,
}

/// How many entries were written, and how long it took
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Output {
    pub entries: u64,
    pub elapsed: Duration,
}

pub type Blit<'p> = Handle<'p, Info, Output>;

impl Publisher {
    pub(crate) fn blit(&self, info: Info) -> Blit<'_> {
        Handle::root(self, Task::Blit, info)
    }
}
