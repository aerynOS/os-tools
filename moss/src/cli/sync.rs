// SPDX-FileCopyrightText: 2023 aerynOS Developers
// SPDX-License-Identifier: MPL-2.0

use std::path::PathBuf;

use clap::Parser;
use moss::{Installation, client::Client, environment, event, runtime};
use tracing::instrument;

pub use moss::client::Error;

use crate::cli::{Confirmation, Global};

#[derive(Debug, Parser)]
#[command(
    name = "sync",
    about = "Sync package selections with candidates from the highest priority repository"
)]
pub struct Command {
    /// Whether to update repositories before syncing.
    #[arg(short, long, help = "Update repositories before syncing")]
    update: bool,

    /// Path where to blit the sync to. When None, it is assumed to be the root.
    #[arg(
        value_name = "dir",
        long = "to",
        help = concat!(
            "Blit the sync to the provided directory instead of the root. ",
            "This operation won't be captured as a new state"
        )
    )]
    blit_target: Option<PathBuf>,

    /// Sync must be only simulated.
    #[arg(long, help = "Simulate the sync (dry-run)")]
    dry_run: bool,

    /// Path of the system-model.kdl to import.
    /// If provided, only the repositories and packages from the provided file
    /// will be used to create the new state.
    #[arg(
        value_name = "file",
        long,
        help = concat!(
            "Sync against the provided system-model.kdl. ",
            "Only the repositories and packages from the provided file ",
            "will be used to create the new state"
        ))]
    import: Option<PathBuf>,
}

impl Command {
    #[instrument(skip_all)]
    pub fn handle(self, global: Global, installation: Installation, events: &event::Publisher) -> Result<(), Error> {
        let mut client_builder = Client::builder(environment::NAME, installation).events(events.clone());

        if let Some(path) = self.import {
            client_builder = client_builder.system_model_path(path);
        }

        // Make ephemeral if a blit target was provided
        if let Some(blit_target) = self.blit_target {
            client_builder = client_builder.ephemeral(blit_target);
        }

        let mut client = client_builder.build()?;

        // Update repos if requested
        if self.update {
            runtime::block_on(client.refresh_repositories())?;
        }

        client.sync(global.confirm == Confirmation::DoNotAsk, self.dry_run)?;

        Ok(())
    }
}
