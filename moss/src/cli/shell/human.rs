// SPDX-FileCopyrightText: 2026 aerynOS Developers
// SPDX-License-Identifier: MPL-2.0

use std::{collections::HashMap, fmt, path::Path, sync::Mutex, time::Duration};

use moss::{
    Event,
    event::{
        self, Task,
        task::{Id, Update, blit, extract, fetch, index},
    },
};
use tui::{MultiProgress, ProgressBar, ProgressStyle, Styled};

/// Renders events as progress bars and messages
#[derive(Default)]
pub struct Human {
    multi_progress: MultiProgress,
    bars: Mutex<HashMap<Id, Bar>>,
}

#[derive(Clone)]
struct Bar {
    progress_bar: ProgressBar,
    label: String,
}

impl event::Subscriber for Human {
    fn event(&self, event: &Event) {
        let Event::Task { id, task } = event;
        let id = *id;

        match task {
            Task::FetchPackages(update) => self.fetch_packages(id, update),
            Task::FetchPackage(update) => self.fetch_package(id, update),
            Task::IndexPackages(update) => self.index_packages(id, update),
            Task::IndexPackage(update) => self.index_package(id, update),
            Task::HashPackage(update) => self.hash_package(id, update),
            Task::WriteIndex(update) => self.write_index(update),
            Task::ExtractPackages(update) => self.extract_packages(update),
            Task::ExtractPackage(update) => self.extract_package(update),
            Task::Blit(update) => self.blit(id, update),
        }
    }
}

impl Human {
    fn fetch_packages(&self, id: Id, update: &Update<fetch::PackagesInfo>) {
        match update {
            Update::Started { info, .. } => {
                let progress_bar = self.multi_progress.add(
                    ProgressBar::new(info.count).with_style(
                        ProgressStyle::with_template("\n|{bar:20.cyan/blue}| {pos}/{len}")
                            .unwrap()
                            .progress_chars("■≡=- "),
                    ),
                );
                progress_bar.tick();

                self.insert(id, progress_bar, String::new());
            }
            update => self.rest(id, update),
        }
    }

    fn fetch_package(&self, id: Id, update: &Update<fetch::PackageInfo, fetch::PackageOutput>) {
        match update {
            Update::Started { parent, info } => {
                let progress_bar = ProgressBar::new(0)
                    .with_message(format!("{} {}", "Downloading".blue(), info.name.as_str().bold()))
                    .with_style(
                        ProgressStyle::with_template(
                            " {spinner} |{percent:>3}%| {wide_msg} {binary_bytes_per_sec:>.dim} ",
                        )
                        .unwrap()
                        .tick_chars("--=≡■≡=--"),
                    );
                let progress_bar = self.add_under(*parent, progress_bar);
                progress_bar.enable_steady_tick(Duration::from_millis(150));

                self.insert(id, progress_bar, info.name.to_string());
            }
            Update::Completed(output) => {
                let Some(bar) = self.remove(id) else {
                    return;
                };

                bar.progress_bar.finish();
                self.multi_progress.remove(&bar.progress_bar);
                self.println(format_args!(
                    "{} {} {}",
                    "Fetched".green(),
                    bar.label.as_str().bold(),
                    relative_to_cwd(&output.path).display()
                ));
            }
            update => self.rest(id, update),
        }
    }

    fn index_packages(&self, id: Id, update: &Update<index::PackagesInfo, index::PackagesOutput>) {
        match update {
            Update::Started { info, .. } => {
                self.println(format_args!("Indexing {} files\n", info.count));

                let progress_bar = self.multi_progress.add(
                    ProgressBar::new(info.count).with_style(
                        ProgressStyle::with_template("\n|{bar:20.cyan/blue}| {pos}/{len}")
                            .unwrap()
                            .progress_chars("■≡=- "),
                    ),
                );
                progress_bar.tick();

                self.insert(id, progress_bar, String::new());
            }
            Update::Completed(output) => {
                if let Some(bar) = self.remove(id) {
                    bar.progress_bar.finish_and_clear();
                    self.multi_progress.remove(&bar.progress_bar);
                }

                self.println(format_args!("\nIndex file written to {:?}", output.path.display()));
            }
            update => self.rest(id, update),
        }
    }

    fn index_package(&self, id: Id, update: &Update<index::PackageInfo>) {
        match update {
            Update::Started { parent, info } => {
                let progress_bar = self.add_under(*parent, ProgressBar::new_spinner());
                progress_bar.enable_steady_tick(Duration::from_millis(150));

                self.insert(id, progress_bar, info.path.display().to_string());
            }
            Update::Completed(()) => {
                let Some(bar) = self.remove(id) else {
                    return;
                };

                bar.progress_bar.finish();
                self.multi_progress.remove(&bar.progress_bar);
                self.println(format_args!("{} {}", "Indexed".green(), bar.label.as_str().bold()));
            }
            update => self.rest(id, update),
        }
    }

    /// Hashing is shown on the bar of the package being indexed
    fn hash_package(&self, id: Id, update: &Update<index::HashInfo>) {
        match update {
            Update::Started { parent, info } => {
                let Some(bar) = parent.and_then(|parent| self.bar(parent)) else {
                    return;
                };

                bar.progress_bar.set_length(info.size);
                bar.progress_bar
                    .set_message(format!("{} {}", "Hashing".blue(), bar.label.as_str().bold()));
                bar.progress_bar.set_style(
                    ProgressStyle::with_template(" {spinner} |{percent:>3}%| {wide_msg} {binary_bytes_per_sec:>.dim} ")
                        .unwrap()
                        .tick_chars("--=≡■≡=--"),
                );

                self.insert(id, bar.progress_bar, bar.label);
            }
            Update::Progress { current, total, .. } => self.progress(id, *current, *total),
            Update::Completed(()) => {
                // The bar belongs to the parent, so restyle it rather than remove it
                let Some(bar) = self.remove(id) else {
                    return;
                };

                bar.progress_bar
                    .set_message(format!("{} {}", "Indexing".yellow(), bar.label.as_str().bold()));
                bar.progress_bar.set_style(
                    ProgressStyle::with_template(" {spinner} {wide_msg}")
                        .unwrap()
                        .tick_chars("--=≡■≡=--"),
                );
            }
            Update::Aborted => {
                self.remove(id);
            }
            Update::Detail(()) => {}
        }
    }

    /// Writing is shown on the bar of the whole index
    fn write_index(&self, update: &Update<index::WriteInfo>) {
        let Update::Started { parent, .. } = update else {
            return;
        };
        let Some(bar) = parent.and_then(|parent| self.bar(parent)) else {
            return;
        };

        bar.progress_bar.set_message("Writing index file");
        bar.progress_bar.set_style(
            ProgressStyle::with_template("\n {spinner} {wide_msg}")
                .unwrap()
                .tick_chars("--=≡■≡=--"),
        );
        bar.progress_bar.enable_steady_tick(Duration::from_millis(150));
    }

    fn extract_packages(&self, update: &Update<extract::PackagesInfo, (), extract::PackagesDetail>) {
        if let Update::Detail(extract::PackagesDetail::Skipped { path }) = update {
            self.println(format_args!("{path:?}: No layout records found, skipping."));
        }
    }

    fn extract_package(&self, update: &Update<extract::PackageInfo>) {
        if let Update::Started { info, .. } = update {
            self.println(format_args!("Extract: {:?} -> {:?}", info.path, info.root));
        }
    }

    fn blit(&self, id: Id, update: &Update<blit::Info, blit::Output>) {
        match update {
            Update::Started { info, .. } => {
                let progress_bar = self.multi_progress.add(
                    ProgressBar::new(info.total).with_style(
                        ProgressStyle::with_template("\n|{bar:20.red/blue}| {pos}/{len} {msg}")
                            .unwrap()
                            .progress_chars("■≡=- "),
                    ),
                );
                progress_bar.set_message("Blitting filesystem");
                progress_bar.enable_steady_tick(Duration::from_millis(150));
                progress_bar.tick();

                self.insert(id, progress_bar, String::new());
            }
            Update::Completed(output) => {
                if let Some(bar) = self.remove(id) {
                    bar.progress_bar.finish_and_clear();
                    self.multi_progress.remove(&bar.progress_bar);
                }

                let seconds = output.elapsed.as_secs_f32();
                self.println(format_args!(
                    "\n{} entries blitted in {} {}",
                    output.entries.to_string().bold(),
                    format!("{seconds:.2}s").bold(),
                    format!("({:.1}k / s)", output.entries as f32 / seconds / 1_000.0).dim()
                ));
            }
            update => self.rest(id, update),
        }
    }

    /// Show the updates that every task shows the same way
    fn rest<I, O, D>(&self, id: Id, update: &Update<I, O, D>) {
        match update {
            Update::Progress { current, total, .. } => self.progress(id, *current, *total),
            Update::Completed(_) | Update::Aborted => {
                self.remove(id);
            }
            Update::Started { .. } | Update::Detail(_) => {}
        }
    }

    fn progress(&self, id: Id, current: u64, total: Option<u64>) {
        if let Some(bar) = self.bar(id) {
            bar.progress_bar.set_length(total.unwrap_or_default());
            bar.progress_bar.set_position(current);
        }
    }

    /// Add a bar just above its parent's bar, or at the bottom if the parent has none
    fn add_under(&self, parent: Option<Id>, progress_bar: ProgressBar) -> ProgressBar {
        match parent.and_then(|parent| self.bar(parent)) {
            Some(parent) => self.multi_progress.insert_before(&parent.progress_bar, progress_bar),
            None => self.multi_progress.add(progress_bar),
        }
    }

    /// Print a line above the bars
    fn println(&self, line: fmt::Arguments<'_>) {
        self.multi_progress.suspend(|| println!("{line}"));
    }

    fn bar(&self, id: Id) -> Option<Bar> {
        self.bars.lock().unwrap().get(&id).cloned()
    }

    fn insert(&self, id: Id, progress_bar: ProgressBar, label: String) {
        self.bars.lock().unwrap().insert(id, Bar { progress_bar, label });
    }

    fn remove(&self, id: Id) -> Option<Bar> {
        self.bars.lock().unwrap().remove(&id)
    }
}

fn relative_to_cwd(path: &Path) -> &Path {
    if let Ok(cwd) = std::env::current_dir() {
        path.strip_prefix(cwd).ok().unwrap_or(path)
    } else {
        path
    }
}
