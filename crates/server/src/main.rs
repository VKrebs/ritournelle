mod advice;
mod api;
mod backup;
mod copies;
#[cfg(test)]
mod devices;
mod first_start;
mod health;
mod log;
mod protection;
mod random;
mod sessions;
mod sign_in;
mod storage;
mod unread;
mod web;

use std::env;
use std::fs::File;
use std::io::{self, IsTerminal, Write};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, ensure};
use clap::{Args, Parser, Subcommand};

use storage::Storage;

/// Household chores tracker server.
#[derive(Parser)]
#[command(
    name = "ritournelle",
    version = ritournelle_core::version(),
    arg_required_else_help = true
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Serve the app until asked to stop.
    Serve {
        #[command(flatten)]
        data: Data,
        #[command(flatten)]
        listen: Listen,
        /// How much to log: error, warn, info, debug, trace or off. Parts of the
        /// program can be named too, as in `info,hyper=debug`.
        // A level never lets libraries say more than warnings, since they may
        // print what a request contains. Naming one of them lifts that: its
        // lines may then hold request content, which whoever set it asked for.
        #[arg(long, env = "RITOURNELLE_LOG", default_value = "info")]
        log: String,
        /// The address of the source of this program, which the app links to.
        /// Name yours if you offer a changed version, as the licence asks. By
        /// default, the project's own.
        #[arg(long, env = "RITOURNELLE_SOURCE")]
        source: Option<String>,
    },
    /// Succeed if the server answers and can read its data.
    Health {
        #[command(flatten)]
        listen: Listen,
    },
    /// Make a backup of the data, also while the server runs.
    ///
    /// The backup is protected with the passphrase in
    /// RITOURNELLE_BACKUP_PASSPHRASE, if that is set.
    Backup {
        #[command(flatten)]
        data: Data,
        /// The file to create, or - for standard output.
        file: PathBuf,
    },
    /// List the copies made before upgrades and restores, or delete some.
    Copies {
        #[command(flatten)]
        data: Data,
        #[command(subcommand)]
        action: Option<CopiesAction>,
    },
    /// Put the data of a backup in the data folder, with the server stopped.
    ///
    /// The passphrase of a protected backup is read from
    /// RITOURNELLE_BACKUP_PASSPHRASE.
    Restore {
        #[command(flatten)]
        data: Data,
        /// Replace the data that is there. A copy of it is saved first.
        #[arg(long)]
        replace: bool,
        /// The backup, or - for standard input.
        file: PathBuf,
    },
}

#[derive(Subcommand)]
enum CopiesAction {
    /// Delete copies by their names, or nothing when one name is wrong.
    Delete {
        #[arg(required = true, value_name = "NAME")]
        names: Vec<String>,
    },
}

#[derive(Args)]
struct Data {
    /// The folder that holds everything the server keeps.
    #[arg(long, env = "RITOURNELLE_DATA", default_value = "data", global = true)]
    data: PathBuf,
}

#[derive(Args)]
struct Listen {
    /// The address and port of the server.
    #[arg(long, env = "RITOURNELLE_LISTEN", default_value = "127.0.0.1:8080")]
    listen: SocketAddr,
}

fn main() -> Result<()> {
    match Cli::parse().command {
        Command::Serve {
            data,
            listen,
            log,
            source,
        } => {
            // Before the data is opened, which may log an upgrade.
            log::start(&log)?;
            let source = web::source(source)?;
            web::serve(listen.listen, Storage::open(&data.data)?, &source)
        }
        Command::Health { listen } => health::check(listen.listen),
        Command::Backup { data, file } => back_up(&data.data, &file),
        Command::Copies { data, action: None } => list_copies(&data.data),
        Command::Copies {
            data,
            action: Some(CopiesAction::Delete { names }),
        } => copies::delete(&data.data, &names),
        Command::Restore {
            data,
            replace,
            file,
        } => restore(&data.data, &file, replace),
    }
}

/// Stands for standard input or output in place of a file name.
const PIPE: &str = "-";

fn back_up(folder: &Path, file: &Path) -> Result<()> {
    let passphrase = passphrase()?;
    let passphrase = passphrase.as_deref();
    if file == Path::new(PIPE) {
        let mut output = io::stdout().lock();
        ensure!(
            !output.is_terminal(),
            "A backup cannot be shown in a terminal. Send it to a file, {}.",
            advice::back_up_to_a_pipe(advice::installation())
        );
        backup::create(folder, &mut output, passphrase)?;
    } else {
        backup::to_file(file, |output| backup::create(folder, output, passphrase))?;
    }
    eprintln!("The backup is complete. Keep a copy of it away from this machine.");
    if passphrase.is_none() {
        eprintln!(
            "It is not protected: anyone who gets it can read the data. Set {} to protect the \
             next one.",
            backup::PASSPHRASE
        );
    }
    Ok(())
}

fn restore(folder: &Path, file: &Path, replace: bool) -> Result<()> {
    let passphrase = passphrase()?;
    let passphrase = passphrase.as_deref();
    if file == Path::new(PIPE) {
        let mut input = io::stdin().lock();
        ensure!(
            !input.is_terminal(),
            "A backup cannot be typed into a terminal. Redirect it, {}.",
            advice::restore_from_a_pipe(advice::installation())
        );
        backup::restore(folder, &mut input, passphrase, replace)?;
    } else {
        let mut input = File::open(file).with_context(|| {
            format!(
                "Could not open {}. Check that it exists and can be read.",
                file.display()
            )
        })?;
        backup::restore(folder, &mut input, passphrase, replace)?;
    }
    eprintln!(
        "The data is restored. Whoever was signed in has to sign in again. Start the server with \
         `{}`.",
        advice::start(advice::installation())
    );
    Ok(())
}

/// The list goes to standard output, so that it can be processed, and what is
/// said about it to standard error.
fn list_copies(folder: &Path) -> Result<()> {
    let copies = copies::list(folder)?;
    let Some(width) = copies.iter().map(|copy| copy.name.len()).max() else {
        eprintln!("There are no safety copies.");
        return Ok(());
    };
    let mut output = io::stdout().lock();
    for copy in &copies {
        writeln!(
            output,
            "{:width$}  {:>9}  {}",
            copy.name,
            copies::readable(copy.size),
            copies::date(&copy.name).unwrap_or_default()
        )
        .context("Could not write the list.")?;
    }
    let installation = advice::installation();
    for copy in copies.iter().filter(|copy| copies::is_damaged(&copy.name)) {
        eprintln!(
            "{} is of damaged data. {}",
            copy.name,
            advice::keep_every_file(installation, &copy.files)
        );
    }
    eprintln!(
        "A passphrase does not protect these copies. To delete one, run `{} delete <NAME>`.",
        advice::copies(installation)
    );
    Ok(())
}

/// The passphrase of backups. Only from the environment: other users of a
/// machine can see the arguments of a command.
fn passphrase() -> Result<Option<String>> {
    let Some(value) = env::var_os(backup::PASSPHRASE) else {
        return Ok(None);
    };
    // The value itself is left out of the message.
    let value = value
        .into_string()
        .ok()
        .with_context(|| format!("{} is not valid text.", backup::PASSPHRASE))?;
    ensure!(
        !value.is_empty(),
        "{} is empty. Set it to a passphrase, or remove it to work without one.",
        backup::PASSPHRASE
    );
    Ok(Some(value))
}
