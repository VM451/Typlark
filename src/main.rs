//! Typlark: pin-aware `tinymist preview` launcher with one-per-file lifecycle.
mod config;
mod constants;
mod errors;
mod preview;
mod registry;
mod tinymist;

use clap::{Parser, Subcommand};
use std::path::PathBuf;

#[derive(Debug, Parser)]
#[command(
    name = "typlark",
    version,
    about = "Live Typst preview launcher for Zed"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// Start (or reuse) a live preview for a .typ file. Runs in the foreground.
    Preview {
        /// Typst file to preview.
        file: PathBuf,
        /// Do not open the browser; just print the URL.
        #[arg(long)]
        no_open: bool,
        /// Path to the tinymist binary (overrides config/PATH).
        #[arg(long)]
        tinymist_path: Option<String>,
    },
    /// Stop a running preview.
    Stop {
        /// Typst file whose preview should stop.
        file: Option<PathBuf>,
        /// Stop all previews started by this user.
        #[arg(long)]
        all: bool,
    },
    /// List running previews.
    List,
}

fn main() {
    let cli = Cli::parse();
    let code = match run(cli) {
        Ok(()) => 0,
        Err(e) => {
            if e.code().is_empty() {
                eprintln!("typlark: {e}");
            } else {
                eprintln!("typlark: [{}] {e}", e.code());
            }
            1
        }
    };
    std::process::exit(code);
}

fn run(cli: Cli) -> Result<(), errors::TyplarkError> {
    match cli.command {
        Commands::Preview {
            file,
            no_open,
            tinymist_path,
        } => {
            let file_cfg = config::load_file_config().map_err(errors::TyplarkError::Other)?;
            let cfg = file_cfg.preview;
            if !cfg.enabled {
                println!("Typlark preview is disabled (preview.enabled=false).");
                return Ok(());
            }
            if cfg.syntax_only {
                eprintln!(
                    "typlark: warning: syntax-only preview is not offered by `tinymist preview`; ignoring syntax_only."
                );
            }
            let tinymist =
                tinymist::resolve_tinymist(tinymist_path.as_deref(), &cfg.tinymist_path)?;
            preview::run_preview(&preview::PreviewRequest {
                file,
                tinymist,
                open_browser: cfg.open_browser && !no_open,
                partial_rendering: cfg.partial_rendering,
            })
        }
        Commands::Stop { file, all } => {
            let stopped = preview::stop_previews(file.as_deref(), all)
                .map_err(errors::TyplarkError::Other)?;
            if stopped.is_empty() {
                println!("No running previews matched.");
            } else {
                for s in stopped {
                    println!("Stopped {s}");
                }
            }
            Ok(())
        }
        Commands::List => {
            let live = registry::list_live();
            if live.is_empty() {
                println!("No running previews.");
            } else {
                for (_, entry) in live {
                    println!("{} (pid {}) {}", entry.file, entry.pid, entry.url);
                }
            }
            Ok(())
        }
    }
}
