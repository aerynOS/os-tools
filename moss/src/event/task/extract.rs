// SPDX-FileCopyrightText: 2026 aerynOS Developers
// SPDX-License-Identifier: MPL-2.0

//! Extracting package files into directories

use std::path::PathBuf;

use super::{Blit, Handle, Publisher, Task, blit};

/// Extracting a set of package files, with progress counting packages
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackagesInfo {
    pub count: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PackagesDetail {
    /// The package at `path` has no layout records, so there is nothing to extract
    Skipped { path: PathBuf },
}

/// Extracting the package file at `path` into `root`
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackageInfo {
    pub path: PathBuf,
    pub root: PathBuf,
}

pub type ExtractPackages<'p> = Handle<'p, PackagesInfo, (), PackagesDetail>;
pub type ExtractPackage<'p> = Handle<'p, PackageInfo>;

impl Publisher {
    pub(crate) fn extract_packages(&self, info: PackagesInfo) -> ExtractPackages<'_> {
        Handle::root(self, Task::ExtractPackages, info)
    }
}

impl ExtractPackages<'_> {
    pub(crate) fn extract_package(&self, info: PackageInfo) -> ExtractPackage<'_> {
        self.child(Task::ExtractPackage, info)
    }
}

impl ExtractPackage<'_> {
    pub(crate) fn blit(&self, info: blit::Info) -> Blit<'_> {
        self.child(Task::Blit, info)
    }
}
