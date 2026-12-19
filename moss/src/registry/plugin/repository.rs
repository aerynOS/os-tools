// SPDX-FileCopyrightText: 2023 aerynOS Developers
// SPDX-License-Identifier: MPL-2.0

use tracing::warn;
use url::Url;

use crate::{
    Provider, db,
    package::{self, Package},
    repository,
};

#[derive(Debug)]
pub struct Repository {
    repository: repository::Cached,
}

impl Repository {
    pub fn new(repository: repository::Cached) -> Self {
        Self { repository }
    }

    /// Highest numerical priority "wins"
    pub fn priority(&self) -> u64 {
        self.repository.repository.priority.into()
    }

    pub fn package(&self, id: &package::Id) -> Option<Package> {
        let index_uri = self.repository.index_uri()?;

        let result = self.repository.db.get(id);

        match result {
            Ok(meta) => Some(package_with_base_uri(id.clone(), meta, &index_uri)),
            Err(error) if error.row_not_found() => None,
            Err(error) => {
                warn!(
                    repo = %self.active.id,
                    "failed to query repository packages: {error}"
                );
                None
            }
        }
    }

    fn query(&self, flags: package::Flags, filter: db::meta::Filter<'_>) -> Vec<Package> {
        if flags.available || flags == package::Flags::default() {
            let Some(index_uri) = self.active.index_uri() else {
                warn!(
                    repo = %self.active.id,
                    "missing resolved index uri when querying repository"
                );
                return vec![];
            };

            // TODO: Error handling
            let packages = match self.repository.db.query(filter) {
                Ok(packages) => packages,
                Err(error) if error.row_not_found() => vec![],
                Err(error) => {
                    warn!(
                        repo = %self.active.id,
                        "failed to query repository packages: {error}"
                    );
                    vec![]
                }
            };

            packages
                .into_iter()
                .map(|(id, meta)| package_with_base_uri(id, meta, &index_uri))
                .collect()
        } else {
            vec![]
        }
    }

    pub fn list(&self, flags: package::Flags) -> Vec<Package> {
        self.query(flags, db::meta::Filter::All)
    }

    pub fn query_keyword(&self, keyword: &str, flags: package::Flags) -> Vec<Package> {
        self.query(flags, db::meta::Filter::Keyword(keyword))
    }

    /// Query all packages that match the given provider identity
    pub fn query_provider(&self, provider: &Provider, flags: package::Flags) -> Vec<Package> {
        self.query(flags, db::meta::Filter::Provider(provider.clone()))
    }

    pub fn query_name(&self, package_name: &package::Name, flags: package::Flags) -> Vec<Package> {
        self.query(flags, db::meta::Filter::Name(package_name.clone()))
    }

    pub fn query_provider_id_only(&self, provider: &Provider, flags: package::Flags) -> Vec<package::Id> {
        if flags.available || flags == package::Flags::default() {
            // TODO: Error handling
            match self.repository.db.provider_packages(provider) {
                Ok(packages) => packages,
                Err(error) if error.row_not_found() => vec![],
                Err(error) => {
                    warn!(
                        repo = %self.active.id,
                        "failed to query repository packages: {error}"
                    );
                    vec![]
                }
            }
        } else {
            vec![]
        }
    }
}

fn package_with_base_uri(id: package::Id, meta: package::Meta, base_uri: &Url) -> Package {
    Package {
        id,
        meta: meta.with_base_uri(base_uri),
        flags: package::Flags::new().with_available(),
    }
}

impl PartialEq for Repository {
    fn eq(&self, other: &Self) -> bool {
        self.repository.id.eq(&other.repository.id)
    }
}

impl Eq for Repository {}
