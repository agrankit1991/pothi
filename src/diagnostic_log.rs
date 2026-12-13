// SPDX-License-Identifier: MIT OR Apache-2.0

//! Pothi's diagnostic log (D41): what Pothi and libcosmic did and what went
//! wrong, kept so the cause of a problem can be found after the fact.
//!
//! Records go to the terminal and to `pothi.log` in Pothi's state folder,
//! so a session started from the app launcher leaves a record too. The
//! `POTHI_LOG` environment variable chooses which records are kept, in
//! `tracing-subscriber`'s filter syntax (`POTHI_LOG=debug`,
//! `POTHI_LOG=warn,libcosmic::widget::dnd_destination=trace`); without it,
//! warnings and errors are kept. Records from crates that use the `log`
//! facade, libcosmic among them, are bridged in. Pothi never logs note
//! contents.

use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use tracing::Subscriber;
use tracing::level_filters::LevelFilter;
use tracing::subscriber::SetGlobalDefaultError;
use tracing_log::{AsLog as _, LogTracer};
use tracing_subscriber::EnvFilter;
use tracing_subscriber::fmt::{self, MakeWriter};
use tracing_subscriber::layer::SubscriberExt;

/// The environment variable that chooses which records are kept.
pub(crate) const FILTER_VARIABLE: &str = "POTHI_LOG";

/// The records kept when [`FILTER_VARIABLE`] is unset, empty or refused.
const DEFAULT_FILTER: &str = "warn";

/// The log file's name in its folder.
const FILE_NAME: &str = "pothi.log";

/// The name the log file is kept under once it passes its cap.
const PREVIOUS_FILE_NAME: &str = "pothi.log.1";

/// The size at which the log file starts over: room for a long trace of
/// one problem, while the two files together never pass 8 MiB.
pub(crate) const FILE_CAP: u64 = 4 * 1024 * 1024;

/// The folder the log file lives in: `pothi` in the user's state folder
/// (`$XDG_STATE_HOME`, by default `~/.local/state`), or in the local data
/// folder on platforms that have no state folder. `None` when the platform
/// has neither.
pub(crate) fn folder() -> Option<PathBuf> {
    dirs::state_dir()
        .or_else(dirs::data_local_dir)
        .map(|base| base.join("pothi"))
}

/// Starts the log for the whole process, as early in `main` as can be, so
/// everything after it is recorded: records the filter keeps go to
/// `terminal` (standard error in the app) and the log file in `folder`;
/// records from crates using the `log` facade are bridged in; problems met
/// while setting up are logged, and so is every panic, before the panic
/// takes its usual course. `setting` is the value of [`FILTER_VARIABLE`].
///
/// # Errors
///
/// When a log was started for the process already.
pub(crate) fn start<W>(
    setting: Option<&str>,
    folder: Option<&Path>,
    terminal: W,
) -> Result<(), SetGlobalDefaultError>
where
    W: for<'a> MakeWriter<'a> + Send + Sync + 'static,
{
    let (subscriber, problems) = Setup::new(setting, folder).into_subscriber(terminal);
    tracing::subscriber::set_global_default(subscriber)?;
    // Bridged up to the most detailed level the filter keeps, so `log`
    // records it would drop cost nothing. A logger already in place, which
    // only tests have, keeps its place.
    let _ = LogTracer::builder()
        .with_max_level(LevelFilter::current().as_log())
        .init();
    for problem in problems {
        tracing::warn!(target: "pothi::diagnostic_log", "{problem}");
    }
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic| {
        tracing::error!(target: "pothi::panic", "{panic}");
        previous(panic);
    }));
    tracing::info!(target: "pothi", version = env!("CARGO_PKG_VERSION"), "Pothi started");
    Ok(())
}

/// How the log starts: the filter, the file, and the problems met while
/// setting them up, which are logged once the log runs.
struct Setup {
    filter: EnvFilter,
    file: Option<Arc<LogFile>>,
    problems: Vec<String>,
}

impl Setup {
    /// Resolves `setting`, the value of [`FILTER_VARIABLE`], and opens the
    /// log file in `folder`. A refused setting falls back to warnings and
    /// errors; a file that can't be opened leaves the terminal only. Both
    /// are noted as problems.
    fn new(setting: Option<&str>, folder: Option<&Path>) -> Self {
        let mut problems = Vec::new();
        let filter = match setting.map(str::trim).filter(|text| !text.is_empty()) {
            None => EnvFilter::new(DEFAULT_FILTER),
            Some(text) => EnvFilter::try_new(text).unwrap_or_else(|error| {
                problems.push(format!(
                    "{FILTER_VARIABLE}={text:?} was refused ({error}); keeping warnings and errors"
                ));
                EnvFilter::new(DEFAULT_FILTER)
            }),
        };
        let file = match folder.map(|folder| LogFile::open(folder, FILE_CAP)) {
            Some(Ok(file)) => Some(Arc::new(file)),
            Some(Err(error)) => {
                problems.push(format!("the log file couldn't be opened: {error}"));
                None
            }
            None => {
                problems.push("this platform has no folder for the log file".to_owned());
                None
            }
        };
        Self {
            filter,
            file,
            problems,
        }
    }

    /// The subscriber that writes the records the filter keeps to
    /// `terminal` and to the log file, with the problems met while setting
    /// up, to be logged once the subscriber is installed.
    fn into_subscriber<W>(
        self,
        terminal: W,
    ) -> (impl Subscriber + Send + Sync + 'static, Vec<String>)
    where
        W: for<'a> MakeWriter<'a> + Send + Sync + 'static,
    {
        let to_file = self.file.map(|file| fmt::layer().with_writer(file));
        let subscriber = tracing_subscriber::registry()
            .with(self.filter)
            .with(fmt::layer().with_writer(terminal))
            .with(to_file);
        (subscriber, self.problems)
    }
}

/// The log file. Records are appended; once the file passes its cap it is
/// kept as `pothi.log.1`, replacing an older one, and a fresh `pothi.log`
/// starts, so the log never grows past twice the cap. Writes from any
/// thread are whole records, one at a time.
pub(crate) struct LogFile {
    folder: PathBuf,
    cap: u64,
    open: Mutex<OpenFile>,
}

/// The log file as open now, with its size.
struct OpenFile {
    file: File,
    size: u64,
}

impl LogFile {
    /// Opens the log file in `folder`, creating the folder as needed. On
    /// unix a created folder and file are readable by the user only, since
    /// records can name notes' paths.
    ///
    /// # Errors
    ///
    /// When the folder can't be created or the file can't be opened.
    pub(crate) fn open(folder: &Path, cap: u64) -> io::Result<Self> {
        let mut builder = DirBuilder::new();
        builder.recursive(true);
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
        builder.create(folder)?;
        Ok(Self {
            folder: folder.to_owned(),
            cap,
            open: Mutex::new(open_file(folder)?),
        })
    }

    /// Appends one record, starting the file over first when the record
    /// would take it past the cap.
    fn append(&self, record: &[u8]) -> io::Result<()> {
        // A panic while another thread held the lock leaves the file whole,
        // so logging carries on.
        let mut open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
        let length = u64::try_from(record.len()).unwrap_or(u64::MAX);
        if open.size > 0 && open.size.saturating_add(length) > self.cap {
            fs::rename(
                self.folder.join(FILE_NAME),
                self.folder.join(PREVIOUS_FILE_NAME),
            )?;
            *open = open_file(&self.folder)?;
        }
        open.file.write_all(record)?;
        open.size = open.size.saturating_add(length);
        Ok(())
    }
}

impl Write for &LogFile {
    fn write(&mut self, record: &[u8]) -> io::Result<usize> {
        self.append(record)?;
        Ok(record.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        // Each record goes straight to the file, with nothing held back.
        Ok(())
    }
}

/// Opens `pothi.log` in `folder` for appending, created readable by the
/// user only on unix.
fn open_file(folder: &Path) -> io::Result<OpenFile> {
    let mut options = OpenOptions::new();
    options.create(true).append(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let file = options.open(folder.join(FILE_NAME))?;
    let size = file.metadata()?.len();
    Ok(OpenFile { file, size })
}

#[cfg(test)]
mod tests;
