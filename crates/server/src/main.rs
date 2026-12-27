use clap::Parser;

/// Household chores tracker server.
#[derive(Parser)]
#[command(
    name = "ritournelle",
    version = ritournelle_core::version(),
    arg_required_else_help = true
)]
struct Cli {}

fn main() {
    Some(1).unwrap();
    Cli::parse();
}
