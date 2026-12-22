mod library;
mod mcp;
mod ui;

use anyhow::Result;
use clap::{Parser, Subcommand};
use library::{Entry, Store, search};

use std::{
    io::{self, IsTerminal},
    process,
};

#[derive(Parser)]
#[command(
    name = "lacish",
    version,
    about = "Find, organize, and run your saved scripts",
    after_help = "Examples:\n  lacish add ./deploy.sh -n Deploy --project web -- --production\n  lacish search deploy\n  lacish run <ID> --dry-run --json\n  lacish mcp --allow-notes"
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Action>,
}

#[derive(Subcommand)]
enum Action {
    /// Register a script by reference (it is never copied)
    Add {
        #[command(flatten)]
        entry: Box<Entry>,
        /// Print the saved entry as JSON
        #[arg(long)]
        json: bool,
    },
    /// List all saved scripts
    List {
        #[arg(long)]
        json: bool,
    },
    /// Search saved scripts by name, purpose, project, tags, or notes
    Search {
        query: String,
        #[arg(long)]
        json: bool,
    },
    /// Show one entry by its exact ID
    Show {
        id: String,
        #[arg(long)]
        json: bool,
    },
    /// Replace or append searchable notes
    Note {
        id: String,
        text: String,
        #[arg(long)]
        append: bool,
        #[arg(long)]
        json: bool,
    },
    /// Run one entry by its exact ID
    Run {
        id: String,
        #[arg(long)]
        dry_run: bool,
        #[arg(long, requires = "dry_run")]
        json: bool,
    },
    /// Serve the local stdio MCP interface
    Mcp {
        #[arg(long)]
        allow_notes: bool,
    },
}

fn main() {
    match run() {
        Ok(code) => process::exit(code),
        Err(error) => {
            eprintln!("Error: {error:#}");
            process::exit(1);
        }
    }
}

fn run() -> Result<i32> {
    let cli = Cli::parse();
    let store = Store::local()?;
    match cli.command {
        Some(Action::Add {
            entry,
            json: as_json,
        }) => {
            let entry = (*entry).prepare()?;
            let (entries, index) = store.update(None, |entries| entry.save(entries, None))?;
            let added = &entries[index];
            if as_json {
                println!("{}", added.record());
            } else {
                println!(
                    "Saved: {} (ID: {})\nCwd: {}\nCommand: {}",
                    added.name,
                    added.id(),
                    added.cwd,
                    added.preview()
                );
            }
            Ok(0)
        }
        Some(Action::List { json: as_json }) => {
            let entries = store.read()?;
            if as_json {
                println!("{}", records(entries.iter()));
            } else {
                for entry in &entries {
                    println!(
                        "{}  {}  [{}]\n  {}",
                        entry.id(),
                        entry.name,
                        entry.project,
                        entry.preview()
                    );
                    println!("  Cwd: {}", entry.cwd);
                }
            }
            Ok(0)
        }
        Some(Action::Search {
            query,
            json: as_json,
        }) => {
            let entries = store.read()?;
            let matches = search(&entries, &query)
                .into_iter()
                .map(|index| &entries[index]);
            if as_json {
                println!("{}", records(matches));
            } else {
                for entry in matches {
                    println!(
                        "{}  {}  [{}]\n  {}",
                        entry.id(),
                        entry.name,
                        entry.project,
                        entry.preview()
                    );
                    println!("  Cwd: {}", entry.cwd);
                }
            }
            Ok(0)
        }
        Some(Action::Show { id, json: as_json }) => {
            let entry = store.get(&id)?;
            if as_json {
                println!("{}", entry.record());
            } else {
                println!(
                    "{}  {}\nDescription: {}\nProject: {}\nTags: {}\nNotes: {}\nCwd: {}\nCommand: {}",
                    entry.id(),
                    entry.name,
                    entry.description,
                    entry.project,
                    entry.tags,
                    entry.notes,
                    entry.cwd,
                    entry.preview()
                );
            }
            Ok(0)
        }
        Some(Action::Note {
            id,
            text,
            append,
            json: as_json,
        }) => {
            let entry = store.note(&id, &text, append)?;
            if as_json {
                println!("{}", entry.record());
            } else {
                println!("Updated notes for {}", entry.name);
            }
            Ok(0)
        }
        Some(Action::Run {
            id,
            dry_run,
            json: as_json,
        }) => {
            let entry = store.get(&id)?;
            if dry_run {
                entry.check_paths()?;
                if as_json {
                    println!("{}", entry.record());
                } else {
                    println!("Cwd: {}\nCommand: {}", entry.cwd, entry.preview());
                }
                Ok(0)
            } else {
                let status = entry.command()?.status()?;
                #[cfg(unix)]
                {
                    use std::os::unix::process::ExitStatusExt;
                    Ok(status
                        .code()
                        .unwrap_or_else(|| status.signal().map_or(1, |signal| 128 + signal)))
                }
                #[cfg(not(unix))]
                {
                    Ok(status.code().unwrap_or(1))
                }
            }
        }
        Some(Action::Mcp { allow_notes }) => {
            mcp::serve(&store, allow_notes)?;
            Ok(0)
        }
        None => {
            anyhow::ensure!(
                io::stdin().is_terminal() && io::stdout().is_terminal(),
                "Open Lacish in an interactive terminal"
            );
            ui::open(store)?;
            Ok(0)
        }
    }
}

fn records<'a>(entries: impl Iterator<Item = &'a Entry>) -> serde_json::Value {
    serde_json::Value::Array(entries.map(Entry::record).collect())
}
