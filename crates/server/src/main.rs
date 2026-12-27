mod health;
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
        Command::Serve { data, listen } => web::serve(listen.listen, Storage::open(&data.data)?),
        Command::Health { listen } => health::check(listen.listen),
    }
}
