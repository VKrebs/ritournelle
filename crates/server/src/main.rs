mod health;
mod log;
mod protection;
mod storage;
mod web;

use std::net::SocketAddr;
use std::path::PathBuf;

use anyhow::Result;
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
    },
    /// Succeed if the server answers and can read its data.
    Health {
        #[command(flatten)]
        listen: Listen,
    },
}

#[derive(Args)]
struct Data {
    /// The folder that holds everything the server keeps.
    #[arg(long, env = "RITOURNELLE_DATA", default_value = "data")]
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
        Command::Serve { data, listen, log } => {
            // Before the data is opened, which may log an upgrade.
            log::start(&log)?;
            web::serve(listen.listen, Storage::open(&data.data)?)
        }
        Command::Health { listen } => health::check(listen.listen),
    }
}
