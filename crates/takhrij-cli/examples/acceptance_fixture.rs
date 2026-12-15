//! Isolated development-only acceptance test runner (`06 §4`).
//!
//! Uses the EXACT same `takhrij-core` decision engine and CLI V2 argument/IO
//! parser (`v2_cmd.rs`) as the production `takhrij` binary, loaded strictly with
//! the synthetic dev-fixture question bundle (`bundle_kind = "dev_fixture"`).
//!
//! Production binaries NEVER embed this bundle, NEVER accept review-bypass
//! flags or environment variables, and automatically reject reports produced by
//! this example via `bundle_mismatch`.

#[path = "../src/v2_cmd.rs"]
mod v2_cmd;

use clap::{Parser, Subcommand};
use std::process::ExitCode;
use takhrij_core::TakhrijEngine;
use takhrij_core::questions::QuestionBundle;

const DEV_MANIFEST: &[u8] = include_bytes!("../tests/fixtures/dev-questions-bundle/manifest.json");
const DEV_BUNDLE: &[u8] = include_bytes!("../tests/fixtures/dev-questions-bundle/bundle.json");
const DEV_EDITIONS: &[u8] = include_bytes!("../tests/fixtures/dev-questions-bundle/editions.json");
const DEV_GRAPH: &[u8] = include_bytes!("../tests/fixtures/dev-questions-bundle/graph.json");

#[derive(Parser)]
#[command(
    name = "acceptance_fixture",
    about = "Development-only acceptance fixture runner for Takhrij V2 (synthetic dev reviews; NOT for production)"
)]
struct FixtureCli {
    #[command(subcommand)]
    command: FixtureCommands,
}

#[derive(Subcommand)]
enum FixtureCommands {
    /// Run a V2 request JSON file (or `-` for stdin) against the dev-fixture bundle
    AskV2 {
        #[arg(long, value_name = "PATH|-")]
        request: String,
    },
    /// Verify a V2 report JSON against a request JSON using the dev-fixture bundle
    VerifyAnswerV2 {
        #[arg(long, value_name = "PATH|-")]
        request: String,
        #[arg(long, value_name = "PATH|-")]
        file: String,
    },
}

fn main() -> ExitCode {
    let cli = FixtureCli::parse();
    let bundle = QuestionBundle::from_raw_files(DEV_MANIFEST, DEV_BUNDLE, DEV_EDITIONS, DEV_GRAPH)
        .expect("valid dev-fixture question bundle");
    assert_eq!(
        bundle.bundle_kind, "dev_fixture",
        "acceptance_fixture must load dev_fixture bundle"
    );
    let engine = TakhrijEngine::with_question_bundle(bundle);

    match cli.command {
        FixtureCommands::AskV2 { request } => v2_cmd::run_ask_v2(&engine, &request),
        FixtureCommands::VerifyAnswerV2 { request, file } => {
            v2_cmd::run_verify_answer_v2(&engine, &request, &file)
        }
    }
}
