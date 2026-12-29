mod model;
mod script;
mod table;

use clap::{Parser, Subcommand};
use model::{Game, SCHEMA_VERSION};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

#[derive(Parser)]
#[command(version, about)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Read tables and add what they send to the game files.
    Extract {
        #[arg(required = true)]
        tables: Vec<PathBuf>,
        /// Folder with the game files.
        #[arg(long, default_value = "games")]
        games: PathBuf,
    },
    /// Check all game files.
    Check {
        #[arg(default_value = "games")]
        games: PathBuf,
    },
    /// Print the JSON schema of a game file.
    Schema,
}

fn main() -> ExitCode {
    let result = match Cli::parse().command {
        Command::Extract { tables, games } => extract(&tables, &games),
        Command::Check { games } => check(&games),
        Command::Schema => {
            print!("{}", schema());
            Ok(())
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

type Result<T> = std::result::Result<T, String>;

fn schema() -> String {
    let schema = schemars::schema_for!(Game);
    serde_json::to_string_pretty(&schema).expect("schema is valid JSON") + "\n"
}

/// The file of a game, from the name DOF uses.
fn file_name(game_name: &str) -> String {
    let safe: String = game_name
        .to_lowercase()
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || "_-.".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect();
    format!("{safe}.json")
}

fn load(path: &Path) -> Result<Game> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))
}

fn extract(tables: &[PathBuf], games: &Path) -> Result<()> {
    std::fs::create_dir_all(games).map_err(|e| e.to_string())?;
    let mut failed = 0;
    for path in tables {
        let game = match table::read(path) {
            Ok(game) => game,
            Err(e) => {
                eprintln!("{}: {e}", path.display());
                failed += 1;
                continue;
            }
        };
        let target = games.join(file_name(&game.game_name));
        let sent = game.events.len();
        let game = if target.exists() {
            let mut known = load(&target)?;
            table::merge(&mut known, game);
            known
        } else {
            game
        };
        let text = serde_json::to_string_pretty(&game).map_err(|e| e.to_string())? + "\n";
        std::fs::write(&target, text).map_err(|e| format!("{}: {e}", target.display()))?;
        println!(
            "{}: {sent} events in the table, {} in {}, {} calculated numbers",
            path.file_name().unwrap_or_default().to_string_lossy(),
            game.events.len(),
            target.display(),
            game.unresolved.len(),
        );
    }
    match failed {
        0 => Ok(()),
        n => Err(format!("{n} of {} tables could not be read", tables.len())),
    }
}

fn problems(path: &Path, game: &Game) -> Vec<String> {
    let mut problems = Vec::new();
    if game.schema_version != SCHEMA_VERSION {
        problems.push(format!("schema_version must be {SCHEMA_VERSION}"));
    }
    let expected = file_name(&game.game_name);
    if path.file_name().is_none_or(|n| n != expected.as_str()) {
        problems.push(format!("file name must be {expected}"));
    }
    let mut last = None;
    for e in &game.events {
        let n = e.binding.device;
        if e.binding.group != "dof.event" {
            problems.push(format!("E{n}: group must be dof.event"));
        }
        if last.is_some_and(|l| l >= n) {
            problems.push(format!("E{n}: events must be unique and in order"));
        }
        last = Some(n);
        if e.label.trim().is_empty() {
            problems.push(format!("E{n}: label is empty"));
        }
        for p in &e.placements {
            if !(0.0..=1.0).contains(&p.x) || !(0.0..=1.0).contains(&p.y) {
                problems.push(format!("E{n}: {} is outside the playfield", p.object));
            }
        }
    }
    problems
}

fn check(games: &Path) -> Result<()> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(games)
        .map_err(|e| format!("{}: {e}", games.display()))?
        .filter_map(|e| Some(e.ok()?.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    files.sort();
    let mut bad = 0;
    for path in &files {
        let problems = load(path).map_or_else(|e| vec![e], |game| problems(path, &game));
        for p in &problems {
            eprintln!("{}: {p}", path.display());
        }
        bad += usize::from(!problems.is_empty());
    }
    if bad > 0 {
        return Err(format!("{bad} of {} game files have problems", files.len()));
    }
    println!("{} game files are fine", files.len());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schema_file_is_up_to_date() {
        let file = std::fs::read_to_string("schema/game.schema.json").unwrap();
        assert_eq!(
            file,
            schema(),
            "run: vpx-game-defs schema > schema/game.schema.json"
        );
    }

    #[test]
    fn game_files_are_fine() {
        check(Path::new("games")).unwrap();
    }

    #[test]
    fn file_name_is_safe() {
        assert_eq!(file_name("Eye of the Tiger"), "eye_of_the_tiger.json");
    }
}
