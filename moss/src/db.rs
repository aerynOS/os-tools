// SPDX-FileCopyrightText: 2023 aerynOS Developers
// SPDX-License-Identifier: MPL-2.0

use std::{
    fmt,
    sync::{Arc, Mutex},
};

use rusqlite::OpenFlags;
use thiserror::Error;

use self::migrations::Migrations;
use crate::installation::Mutability;

pub mod layout;
pub mod meta;
mod migrations;
pub mod state;

#[derive(Clone)]
struct Connection(Arc<Mutex<rusqlite::Connection>>);

impl Connection {
    fn new(connection: rusqlite::Connection) -> Self {
        Self(Arc::new(Mutex::new(connection)))
    }

    fn exec<T>(&self, f: impl FnOnce(&rusqlite::Connection) -> T) -> T {
        let _guard = self.0.lock().expect("mutex guard");
        f(&_guard)
    }

    fn exec_mut<T>(&self, f: impl FnOnce(&mut rusqlite::Connection) -> T) -> T {
        let mut _guard = self.0.lock().expect("mutex guard");
        f(&mut _guard)
    }
}

impl fmt::Debug for Connection {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Connection").finish()
    }
}

/// Opens a database with the provided [`Mutability`].
///
/// If `read-write`, the database will be created if it doesn't
/// exist and `migrations` will be run.
///
/// If `read-only`, the database will only open if it already
/// exists in read-only mode. No migrations will be run.
fn open_with_mutability(url: &str, mutability: Mutability, migrations: &Migrations) -> Result<Connection, Error> {
    let (flags, migrate) = match mutability {
        Mutability::ReadOnly => (
            // no mutex & open uri are `default` flags we need to add back in
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX | OpenFlags::SQLITE_OPEN_URI,
            false,
        ),
        Mutability::ReadWrite => (OpenFlags::default(), true),
    };

    let mut conn = rusqlite::Connection::open_with_flags(url, flags)?;
    conn.pragma_update(None, "foreign_keys", "ON")?;
    rusqlite::vtab::array::load_module(&conn)?;

    if migrate {
        migrations.migrate(&mut conn, migrations.latest())?;
    }

    Ok(Connection::new(conn))
}

#[derive(Debug, Error)]
pub enum Error {
    #[error("invalid {0}: {1}")]
    Decode(&'static str, String),
    #[error(transparent)]
    Dbms(#[from] rusqlite::Error),
}

impl Error {
    pub fn row_not_found(&self) -> bool {
        matches!(self, Self::Dbms(rusqlite::Error::QueryReturnedNoRows))
    }
}
