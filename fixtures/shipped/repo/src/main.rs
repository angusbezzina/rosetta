//! `burnish`: lint a changelog, or serve the dashboard with `burnish dash`.
mod dash;
mod lint;

use clap::Parser;

#[derive(Parser)]
enum Cmd {
    /// Check CHANGELOG.md against the release rules.
    Lint { path: String },
    /// Serve the dashboard on localhost.
    Dash,
}

fn main() {
    match Cmd::parse() {
        Cmd::Lint { path } => lint::run(&path),
        Cmd::Dash => dash::serve(),
    }
}
