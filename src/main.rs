mod add;
mod alike;
mod chunking;
mod cli;
mod commands;
mod config;
mod edit;
mod error;
mod fields;
mod init;
mod instructions;
mod language;
mod lexical;
mod list;
mod refs;
mod scan;
mod search;
mod specs;
mod status;
mod supersede;
mod textio;
mod write;

use std::env;
use std::process::ExitCode;

fn main() -> ExitCode {
    ExitCode::from(cli::run(env::args_os().skip(1).collect()))
}
