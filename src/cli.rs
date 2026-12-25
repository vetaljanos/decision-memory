//! Command line, dispatch and the only place that prints.

use std::ffi::OsString;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use clap::error::ErrorKind;
use clap::{Parser, Subcommand};
use serde_json::{Map, Value};

use crate::commands::{self, Output};
use crate::config;
use crate::error::{Error, REFUSAL, Result};
use crate::search;
use crate::status::Kind;
use crate::{add, init, list, supersede};

const SCHEMA_VERSION: u32 = 1;

/// Keeps a project's decisions as Markdown records and finds them.
#[derive(Parser)]
#[command(
    name = "decision-memory",
    version,
    disable_help_subcommand = true,
    arg_required_else_help = false,
    args_override_self = true
)]
struct Cli {
    /// Config file; by default decision-memory.toml here or in a directory above
    #[arg(long, global = true, value_name = "FILE")]
    config: Option<PathBuf>,

    /// Print one JSON object
    #[arg(long, global = true)]
    json: bool,

    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Set up a project here, or bring its agent instructions up to date
    Init {
        /// Directory for the decisions, relative to this one [default: docs/decisions]
        #[arg(long)]
        dir: Option<OsString>,
        /// What the IDs start with, as D in D-008 [default: D]
        #[arg(long)]
        prefix: Option<String>,
        /// Language of the decisions; `add` then refuses the other one [default: not checked]
        #[arg(long, value_name = "en|ru")]
        language: Option<String>,
    },
    /// Print the next free decision ID
    NextId,
    /// Show one decision with its status and links
    Show {
        /// Decision ID, e.g. D-008
        id: String,
    },
    /// Find the decisions and spec sections that match a text best
    Search {
        /// Words to search for; text starting with `-` goes after `--`
        #[arg(required = true)]
        text: Vec<String>,
    },
    /// List all decisions with their status and summary
    List {
        /// Only the decisions with this status
        #[arg(long, value_parser = list::STATUSES)]
        status: Option<String>,
    },
    /// Record in both decisions that a new one replaces an old one
    Supersede {
        /// ID of the decision that replaces the other
        new: String,
        /// ID of the decision that is replaced
        old: String,
        /// Only a part of the old decision is replaced; its status stays
        #[arg(long)]
        partial: bool,
        /// Why, in one line; written below the link in the new decision
        #[arg(long, value_name = "TEXT")]
        reason: Option<String>,
    },
    /// Create a decision with the next free ID
    Add {
        title: String,
        /// The decision in one line
        #[arg(long, value_name = "TEXT")]
        summary: String,
        #[arg(long, default_value = "in-force", value_parser = ["in-force", "draft"])]
        status: String,
        /// File with the text below the header lines; `-` reads standard input
        #[arg(long, value_name = "FILE")]
        body: Option<PathBuf>,
    },
}

/// Runs the command line `args` (without the program name) and returns the exit code.
pub fn run(args: Vec<OsString>) -> u8 {
    let (mut json_mode, mut command) = scan_args(&args);
    let program = OsString::from("decision-memory");
    let result = match Cli::try_parse_from([program].into_iter().chain(args)) {
        Ok(cli) => {
            json_mode = cli.json;
            dispatch(&cli)
        }
        Err(error) if error.kind() == ErrorKind::DisplayHelp => {
            command = "help".to_owned();
            let text = error.render().to_string();
            Ok(Output {
                data: Map::from_iter([("help".to_owned(), text.as_str().into())]),
                text,
            })
        }
        Err(error) if error.kind() == ErrorKind::DisplayVersion => {
            command = "version".to_owned();
            Ok(Output {
                data: Map::from_iter([("version".to_owned(), env!("CARGO_PKG_VERSION").into())]),
                text: error.render().to_string(),
            })
        }
        Err(error) => {
            let text = error.render().to_string();
            let message = text.strip_prefix("error: ").unwrap_or(&text).trim_end();
            Err(Error::usage(message.to_owned()))
        }
    };
    emit(result, &command, json_mode)
}

fn dispatch(cli: &Cli) -> Result<Output> {
    let config = || config::load(cli.config.as_deref());
    match &cli.command {
        Command::Init {
            dir,
            prefix,
            language,
        } => {
            if cli.config.is_some() {
                let message = "init takes no --config: the other commands would not find \
                               such a config by themselves";
                return Err(Error::usage(message.to_owned()).with("argument", "config"));
            }
            let dir = dir.as_deref().map(Path::new);
            init::run(dir, prefix.as_deref(), language.as_deref())
        }
        Command::NextId => commands::next_id(&config()?),
        Command::Show { id } => commands::show(&config()?, id),
        Command::Search { text } => {
            let query = search::query(text)?;
            search::run(&config()?, &query)
        }
        Command::List { status } => list::run(&config()?, status.as_deref()),
        Command::Supersede {
            new,
            old,
            partial,
            reason,
        } => {
            let reason = reason.as_deref().map(|r| commands::one_line(r, "--reason"));
            let reason = reason.transpose()?;
            let kind = if *partial { Kind::Partial } else { Kind::Full };
            supersede::run(&config()?, new, old, kind, reason)
        }
        Command::Add {
            title,
            summary,
            status,
            body,
        } => {
            let title = commands::one_line(title, "TITLE")?;
            let summary = commands::one_line(summary, "--summary")?;
            add::run(&config()?, title, summary, status, body.as_deref())
        }
    }
}

/// Whether `--json` was given and the command word, also for a command line that does not parse.
fn scan_args(args: &[OsString]) -> (bool, String) {
    let mut json_mode = false;
    let mut command = None;
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        if arg == "--config" {
            args.next();
        } else if arg == "--json" {
            json_mode = true;
        } else if command.is_none() && !arg.as_encoded_bytes().starts_with(b"-") {
            command = Some(arg.to_string_lossy().into_owned());
        }
    }
    (json_mode, command.unwrap_or_default())
}

/// Prints the result: JSON or text on stdout, the error message always on stderr.
fn emit(result: Result<Output>, command: &str, json_mode: bool) -> u8 {
    let mut object = Map::new();
    object.insert("schema_version".to_owned(), SCHEMA_VERSION.into());
    object.insert("command".to_owned(), command.into());
    object.insert("ok".to_owned(), result.is_ok().into());
    let (exit_code, text, message) = match result {
        Ok(output) => {
            object.extend(output.data);
            (0, output.text, None)
        }
        Err(error) => {
            object.insert("error".to_owned(), error.to_json());
            (error.exit_code, String::new(), Some(error.message))
        }
    };
    let out = if json_mode {
        format!("{}\n", Value::Object(object))
    } else {
        text
    };
    let mut stdout = io::stdout().lock();
    let written = stdout
        .write_all(out.as_bytes())
        .and_then(|()| stdout.flush());
    // Nothing is left to report to when stderr itself fails.
    if let Some(message) = message {
        let _ = writeln!(io::stderr(), "error: {message}");
    }
    if let Err(error) = written {
        let _ = writeln!(io::stderr(), "error: cannot write the output: {error}");
        return REFUSAL;
    }
    exit_code
}
