//! CLI argument parsing tests.

use std::path::PathBuf;
use yaro::cli::{parse_args, validate_project_name, Command};

#[test]
fn parse_create_project() {
    let cmd = parse_args("yaro", ["create", "project", "my_app"]).unwrap();
    assert_eq!(
        cmd,
        Command::Create {
            name: "my_app".into()
        }
    );
}

#[test]
fn parse_run_default() {
    assert_eq!(
        parse_args("yaro", ["run"]).unwrap(),
        Command::Run {
            root: PathBuf::from(".")
        }
    );
}

#[test]
fn bare_yaro_shows_summary() {
    assert_eq!(
        parse_args("yaro", Vec::<&str>::new()).unwrap(),
        Command::Summary
    );
    assert_eq!(
        parse_args("/usr/local/bin/yaro", Vec::<&str>::new()).unwrap(),
        Command::Summary
    );
}

#[test]
fn bare_production_binary_runs_cwd() {
    assert_eq!(
        parse_args("./my_project", Vec::<&str>::new()).unwrap(),
        Command::Run {
            root: PathBuf::from(".")
        }
    );
}

#[test]
fn parse_build() {
    assert_eq!(
        parse_args("yaro", ["build", "examples/demo"]).unwrap(),
        Command::Build {
            root: PathBuf::from("examples/demo")
        }
    );
}

#[test]
fn reject_bad_create() {
    assert!(parse_args("yaro", ["create"]).is_err());
    assert!(parse_args("yaro", ["create", "project"]).is_err());
    assert!(validate_project_name("../x").is_err());
    assert!(validate_project_name("has space").is_err());
}
