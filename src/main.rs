mod bundle;
mod engine;
mod error;
mod invent;
mod local;
mod privacy;
mod recipe;
mod reduce;
mod runner;
mod table;
#[cfg(test)]
mod tests;
mod ui;

use clap::{Args, CommandFactory, Parser, Subcommand, error::ErrorKind};
use error::{Blocked, Result};
use recipe::Recipe;
use runner::{CANCELLED, Limits};
use std::{
    env,
    io::{self, IsTerminal},
    path::PathBuf,
    process::ExitCode,
    sync::{atomic::Ordering, mpsc},
    thread,
    time::Duration,
};

#[derive(Parser)]
#[command(
    name = "fake-repro",
    version,
    about = "Fake Repro  /  Turn a CSV failure into a small, invented example.",
    after_help = "Start here\n  fake-repro demo\n  fake-repro init trial\n  fake-repro run trial/customers.csv -r trial/repro.toml\n\nPreview is the default. Add --out FOLDER to review and save.\nOnly run checks you trust. They have your user permissions."
)]
struct Cli {
    #[command(subcommand)]
    action: Action,
}

#[derive(Subcommand)]
enum Action {
    /// Try a trailing-space import bug using synthetic data
    Demo {
        #[arg(long, default_value_t = 64, help = "Sample size from 2 to 1,000,000")]
        rows: usize,
        #[command(flatten)]
        options: Options,
    },
    /// Create a starter recipe, check and sample CSV
    Init {
        #[arg(default_value = "repro")]
        folder: PathBuf,
    },
    /// Reduce, replace and verify local CSVs with one trusted check
    Run {
        #[arg(required=true, num_args=1.., help="CSV files in slot order")]
        csv: Vec<PathBuf>,
        #[arg(short, long, default_value = "repro.toml", help = "Test settings")]
        recipe: PathBuf,
        #[command(flatten)]
        options: Options,
    },
}

#[derive(Args)]
struct Options {
    #[arg(
        long,
        default_value_t = 10.0,
        help_heading = "Test limits",
        help = "Seconds per process"
    )]
    timeout: f64,
    #[arg(
        long,
        value_parser = clap::value_parser!(u32).range(1..),
        help_heading = "Test limits",
        help = "Wall-clock seconds for reduction and replay, checked at process boundaries"
    )]
    total_timeout: Option<u32>,
    #[arg(
        long,
        value_parser = clap::value_parser!(u32).range(1..),
        help_heading = "Test limits",
        help = "Maximum combined size of proposed files in bytes"
    )]
    max_review_bytes: Option<u32>,
    #[arg(
        long,
        default_value_t = 2,
        help_heading = "Test limits",
        help = "Checks per accepted result, from 2 to 100"
    )]
    repeat: u32,
    #[arg(
        long,
        default_value_t = 1000,
        help_heading = "Test limits",
        help = "Total process budget"
    )]
    max_tests: u32,
    #[arg(
        short,
        long,
        value_name = "FOLDER",
        help_heading = "Review and export",
        help = "New folder for the reviewed files"
    )]
    out: Option<PathBuf>,
    #[arg(
        long,
        value_name = "ID",
        help_heading = "Review and export",
        help = "Approve a previously reviewed bundle by its full ID"
    )]
    approve: Option<String>,
    #[arg(
        long,
        help_heading = "Review and export",
        help = "Machine-readable review including every file"
    )]
    json: bool,
    #[arg(
        long,
        help_heading = "Review and export",
        help = "Disable progress and color"
    )]
    plain: bool,
}

fn confirm_export() -> Result<bool> {
    ui::print("  Type export to write these files, or Enter to cancel  > ")?;
    // Terminal reads can restart after a signal. Only this worker may block
    // on stdin, so the main thread can still return through normal cleanup.
    let (send, receive) = mpsc::channel();
    thread::Builder::new().spawn(move || {
        let mut line = String::new();
        let answer = io::stdin()
            .read_line(&mut line)
            .map(|_| line.trim_end_matches(['\r', '\n']) == "export");
        let _ = send.send(answer);
    })?;
    loop {
        let result = receive.recv_timeout(Duration::from_millis(10));
        if CANCELLED.load(Ordering::Relaxed) {
            return Err(Blocked::interrupted());
        }
        match result {
            Ok(answer) => return Ok(answer?),
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                return Err(io::Error::from(io::ErrorKind::BrokenPipe).into());
            }
        }
    }
}

fn save(options: &Options, review: &engine::Review) -> Result<()> {
    if CANCELLED.load(Ordering::Relaxed) {
        return Err(Blocked::interrupted());
    }
    let Some(out) = &options.out else {
        return Ok(());
    };
    match options.approve.as_deref() {
        Some(id) if id != review.id => {
            return Err(Blocked::export(
                "changed",
                "The review ID does not match.",
                "Review the latest files before approving the new ID.",
            ));
        }
        Some(_) => {}
        None if !confirm_export()? => {
            return Err(Blocked::export(
                "cancelled",
                "Export cancelled.",
                "No files written.",
            ));
        }
        None => {}
    }
    if CANCELLED.load(Ordering::Relaxed) {
        return Err(Blocked::interrupted());
    }
    local::write_new(out, &review.files)
}

fn execute(action: Action) -> Result<()> {
    let options = match &action {
        Action::Init { folder } => {
            let files = local::Files::from([
                ("check.py".to_owned(), recipe::CHECK.as_bytes().to_vec()),
                ("repro.toml".to_owned(), recipe::SAMPLE.as_bytes().to_vec()),
                ("customers.csv".to_owned(), table::example(24)),
            ]);
            local::write_new(folder, &files)?;
            ui::print(
                "\n  Fake Repro  /  Starter ready\n\n  Open the new folder and review check.py and repro.toml.\n  From that folder, run fake-repro run customers.csv\n\n",
            )?;
            return Ok(());
        }
        Action::Demo { options, .. } | Action::Run { options, .. } => options,
    };
    if options.approve.is_some() && options.out.is_none() {
        return Err(Blocked::input(
            "approval",
            "Approval requires an output folder.",
            "Add --out FOLDER.",
        ));
    }
    if let Some(out) = &options.out {
        local::check_destination(out)?;
        if options.approve.is_none()
            && (options.json || !io::stdin().is_terminal() || !io::stdout().is_terminal())
        {
            return Err(Blocked::export(
                "approval",
                "Export requires explicit approval.",
                "Preview without --out. Review every file, then use --out FOLDER --approve ID.",
            ));
        }
    }
    let mut limits = Limits::new(options.timeout, options.repeat, options.max_tests)?;
    limits.total_timeout = options.total_timeout;
    limits.max_review_bytes = options.max_review_bytes;
    let (recipe, inputs) = match &action {
        Action::Demo { rows, .. } => {
            if !(2..=1_000_000).contains(rows) {
                return Err(Blocked::input(
                    "rows",
                    "Invalid sample size.",
                    "Choose 2 to 1,000,000 rows.",
                ));
            }
            (Recipe::load(None)?, vec![table::example(*rows)])
        }
        Action::Run { csv, recipe, .. } => {
            let recipe = Recipe::load(Some(recipe))?;
            if csv.len() != recipe.count {
                return Err(Blocked::input(
                    "inputs",
                    format!("This recipe requires {} CSV file(s).", recipe.count),
                    "Match the order of the numbered slots in the recipe.",
                ));
            }
            let mut remaining = table::MAX_BYTES;
            let mut files = Vec::new();
            for (i, path) in csv.iter().enumerate() {
                let input = local::read(path, &format!("CSV at position {}", i + 1), remaining)?;
                remaining -= input.len();
                files.push(input);
            }
            (recipe, files)
        }
        Action::Init { .. } => unreachable!(),
    };
    let mut term = ui::Terminal::new(options.plain, options.json);
    let result = engine::reproduce(inputs, recipe, limits, &mut |stage, tests| {
        term.progress(stage, tests)
    });
    term.finish();
    let review = result?;
    if !options.json {
        term.review(&review)?;
    }
    save(options, &review)?;
    let status = if options.json {
        ui::json_review(&review, options.out.is_some())
    } else if options.out.is_some() {
        "  Saved. Local files only.\n\n".to_owned()
    } else {
        "  Preview only. Add --out FOLDER to save after review.\n\n".to_owned()
    };
    if ui::print(&status).is_err() && options.out.is_none() {
        return Err(io::Error::from(io::ErrorKind::BrokenPipe).into());
    }
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<_> = env::args_os().collect();
    if args.len() == 1 {
        let _ = Cli::command().print_help();
        return ExitCode::SUCCESS;
    }
    let machine = args
        .iter()
        .take_while(|a| *a != "--")
        .any(|a| a == "--json");
    let result = match Cli::try_parse_from(args) {
        Ok(cli) => ctrlc::set_handler(|| CANCELLED.store(true, Ordering::Relaxed))
            .map_err(|_| {
                Blocked::stop(
                    "signals",
                    "Could not register interruption handlers.",
                    "Check process permissions and available system resources.",
                )
            })
            .and_then(|()| execute(cli.action)),
        Err(e) if matches!(e.kind(), ErrorKind::DisplayHelp | ErrorKind::DisplayVersion) => {
            let _ = e.print();
            Ok(())
        }
        Err(_) => Err(Blocked::input(
            "usage",
            "Check command options.",
            "Run fake-repro --help or fake-repro run --help.",
        )),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            ui::error(&e, machine);
            ExitCode::from(e.status)
        }
    }
}
