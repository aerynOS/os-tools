// SPDX-FileCopyrightText: 2026 aerynOS Developers
// SPDX-License-Identifier: MPL-2.0

//! Fetching packages from repositories

use std::path::PathBuf;

use super::{Handle, Publisher, Task};
use crate::package;

/// Fetching a set of packages, with progress counting packages
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackagesInfo {
    pub count: u64,
}

/// Fetching a single package, with progress counting bytes downloaded
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackageInfo {
    pub name: package::Name,
}

/// Where a fetched package was written to
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackageOutput {
    pub path: PathBuf,
}

pub type FetchPackages<'p> = Handle<'p, PackagesInfo>;
pub type FetchPackage<'p> = Handle<'p, PackageInfo, PackageOutput>;

impl Publisher {
    pub(crate) fn fetch_packages(&self, info: PackagesInfo) -> FetchPackages<'_> {
        Handle::root(self, Task::FetchPackages, info)
    }
}

impl FetchPackages<'_> {
    pub(crate) fn fetch_package(&self, info: PackageInfo) -> FetchPackage<'_> {
        self.child(Task::FetchPackage, info)
    }
}
