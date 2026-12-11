// SPDX-FileCopyrightText: 2026 aerynOS Developers
// SPDX-License-Identifier: MPL-2.0

//! Indexing a directory of packages into a repository index

use std::path::PathBuf;

use super::{Handle, Publisher, Task};

/// Indexing a directory of packages, with progress counting packages
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackagesInfo {
    pub count: u64,
}

/// Where the index file was written to
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackagesOutput {
    pub path: PathBuf,
}

/// Indexing a single package, at `path` relative to the index
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackageInfo {
    pub path: PathBuf,
}

/// Hashing a package file of `size` bytes, with progress counting bytes
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HashInfo {
    pub size: u64,
}

/// Writing the index file to `path`
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WriteInfo {
    pub path: PathBuf,
}

pub type IndexPackages<'p> = Handle<'p, PackagesInfo, PackagesOutput>;
pub type IndexPackage<'p> = Handle<'p, PackageInfo>;
pub type HashPackage<'p> = Handle<'p, HashInfo>;
pub type WriteIndex<'p> = Handle<'p, WriteInfo>;

impl Publisher {
    pub(crate) fn index_packages(&self, info: PackagesInfo) -> IndexPackages<'_> {
        Handle::root(self, Task::IndexPackages, info)
    }
}

impl IndexPackages<'_> {
    pub(crate) fn index_package(&self, info: PackageInfo) -> IndexPackage<'_> {
        self.child(Task::IndexPackage, info)
    }

    pub(crate) fn write_index(&self, info: WriteInfo) -> WriteIndex<'_> {
        self.child(Task::WriteIndex, info)
    }
}

impl IndexPackage<'_> {
    pub(crate) fn hash_package(&self, info: HashInfo) -> HashPackage<'_> {
        self.child(Task::HashPackage, info)
    }
}
