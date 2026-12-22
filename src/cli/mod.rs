//! Yaro command-line interface.

pub mod build;
pub mod create;

pub use build::build_project;
pub use create::{create_project, write_scaffold};

use crate::App;
use std::env;
use std::path::{Path, PathBuf};
use std::process;

#[derive(Debug, PartialEq, Eq)]
pub enum Command {
    Create { name: String },
    Run { root: PathBuf },
    Build { root: PathBuf },
    Version,
    Help,
    /// Bare `yaro` with no args — short intro, not a server start.
    Summary,
}

#[derive(Debug)]
pub struct Error {
    pub message: String,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.message)
    }
}

impl std::error::Error for Error {}

impl From<String> for Error {
    fn from(message: String) -> Self {
        Error { message }
    }
}

impl From<&str> for Error {
    fn from(message: &str) -> Self {
        Error {
            message: message.to_string(),
        }
    }
}

/// Parse CLI arguments.
///
/// Bare `yaro` (no args) shows a short summary. Production binaries from
/// `yaro build` (e.g. `./my_project` with no args) still run the server in `.`.
pub fn parse_args<I, S>(program: &str, args: I) -> Result<Command, Error>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let args: Vec<String> = args.into_iter().map(|s| s.as_ref().to_string()).collect();
    let basename = program_basename(program);

    if args.is_empty() {
        if basename == "yaro" {
            return Ok(Command::Summary);
        }
        // `./my_project` → run current directory
        return Ok(Command::Run {
            root: PathBuf::from("."),
        });
    }

    match args[0].as_str() {
        "create" => parse_create(&args[1..]),
        "run" => Ok(Command::Run {
            root: PathBuf::from(args.get(1).map(|s| s.as_str()).unwrap_or(".")),
        }),
        "build" => Ok(Command::Build {
            root: PathBuf::from(args.get(1).map(|s| s.as_str()).unwrap_or(".")),
        }),
        "version" | "--version" | "-V" => Ok(Command::Version),
        "help" | "--help" | "-h" => Ok(Command::Help),
        other => {
            // Allow `yaro ./path` as run shorthand when not a known command
            if other.starts_with('.') || other.starts_with('/') || Path::new(other).exists() {
                Ok(Command::Run {
                    root: PathBuf::from(other),
                })
            } else if basename != "yaro" {
                Err(format!("unknown argument `{}` (try `{} --help`)", other, basename).into())
            } else {
                Err(format!("unknown command `{}`", other).into())
            }
        }
    }
}

fn parse_create(args: &[String]) -> Result<Command, Error> {
    if args.len() < 2 || args[0] != "project" {
        return Err(
            "usage: yaro create project <name>\nexample: yaro create project my_project".into(),
        );
    }
    let name = &args[1];
    validate_project_name(name)?;
    Ok(Command::Create {
        name: name.clone(),
    })
}

pub fn validate_project_name(name: &str) -> Result<(), Error> {
    if name.is_empty() {
        return Err("project name must not be empty".into());
    }
    if name == "." || name == ".." {
        return Err("invalid project name".into());
    }
    if name.contains('/') || name.contains('\\') || name.contains('\0') {
        return Err("project name must not contain path separators".into());
    }
    let first = name.chars().next().unwrap();
    if !(first.is_ascii_alphanumeric() || first == '_') {
        return Err("project name must start with a letter, digit, or underscore".into());
    }
    if !name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        return Err(
            "project name may only contain letters, digits, `_`, and `-`".into(),
        );
    }
    Ok(())
}

fn program_basename(program: &str) -> String {
    Path::new(program)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(program)
        .to_string()
}

pub fn print_summary() {
    println!(
        "Yaro — full-stack web framework for Rust.\n\n\
         Need help?  yaro -h"
    );
}

pub fn print_help() {
    println!(
        "Yaro — full-stack web framework for Rust\n\n\
         Usage:\n\
           yaro create project <name>  Create a new project\n\
           yaro run [project_dir]      Start the development server\n\
           yaro build [project_dir]    Build a standalone deployable package\n\
           yaro version                Print version\n\
           yaro -h                     Show this help\n\n\
         Production package layout (after build):\n\
           build/<name>/\n\
             <name>          executable (run with ./<name>)\n\
             config.yml\n\
             urls.yml\n\
             view.yml\n\
             template/\n\
             public/\n\
             locale/         optional i18n YAML\n"
    );
}

pub fn run() {
    let mut argv = env::args();
    let program = argv.next().unwrap_or_else(|| "yaro".to_string());
    let rest: Vec<String> = argv.collect();

    let command = match parse_args(&program, &rest) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("yaro: {}", e);
            print_help();
            process::exit(1);
        }
    };

    if let Err(e) = execute(command) {
        eprintln!("yaro: {}", e);
        process::exit(1);
    }
}

fn execute(command: Command) -> Result<(), Box<dyn std::error::Error>> {
    match command {
        Command::Summary => print_summary(),
        Command::Help => print_help(),
        Command::Version => println!("yaro {}", env!("CARGO_PKG_VERSION")),
        Command::Create { name } => {
            let path = create_project(&name)?;
            println!("Created project at {}", path.display());
            println!("  cd {}", name);
            println!("  yaro run");
        }
        Command::Run { root } => {
            let app = App::load(&root)?;
            app.serve()?;
        }
        Command::Build { root } => {
            let out = build_project(&root)?;
            let name = out
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("app");
            println!("Build succeeded → build/{}", name);
        }
    }
    Ok(())
}
