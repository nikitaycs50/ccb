//! ccb command-line definition (shared with xtask for man pages/completions).

pub mod args;

pub use args::Cli;

pub fn command() -> clap::Command {
    <Cli as clap::CommandFactory>::command()
}
