mod model;
mod outline;
mod script;
mod table;
mod vps;

use clap::{Parser, Subcommand};
use model::{Game, Layout, SCHEMA_VERSION};
use regex::Regex;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::LazyLock;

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
        /// Folder with the layouts: all parts of a table, to draw it.
        #[arg(long, default_value = "layouts")]
        layouts: PathBuf,
    },
    /// Check all game files.
    Check {
        #[arg(default_value = "games")]
        games: PathBuf,
    },
    /// Add the Virtual Pinball Spreadsheet and IPDB IDs to games without them.
    Vps {
        /// Its database, vpsdb.json.
        database: PathBuf,
        #[arg(long, default_value = "games")]
        games: PathBuf,
    },
    /// Print the list of games for the website.
    Index {
        #[arg(long, default_value = "games")]
        games: PathBuf,
        #[arg(long, default_value = "layouts")]
        layouts: PathBuf,
    },
    /// Print the JSON schema of a game file, or of a layout.
    Schema {
        #[arg(long)]
        layout: bool,
    },
}

fn main() -> ExitCode {
    let result = match Cli::parse().command {
        Command::Extract {
            tables,
            games,
            layouts,
        } => extract(&tables, &games, &layouts),
        Command::Check { games } => check(&games),
        Command::Vps { database, games } => link_vps(&database, &games),
        Command::Index { games, layouts } => index(&games, &layouts),
        Command::Schema { layout } => {
            print!(
                "{}",
                if layout {
                    schema::<Layout>()
                } else {
                    schema::<Game>()
                }
            );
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

fn schema<T: schemars::JsonSchema>() -> String {
    let schema = schemars::schema_for!(T);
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

fn load<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))
}

fn save<T: serde::Serialize>(path: &Path, value: &T) -> Result<()> {
    // Points of an outline belong on one line.
    static NUMBERS: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"\[\s+(-?[\d.e-]+),\s+(-?[\d.e-]+)\s+\]").unwrap());
    let text = serde_json::to_string_pretty(value).map_err(|e| e.to_string())? + "\n";
    let text = NUMBERS.replace_all(&text, "[$1, $2]").into_owned();
    std::fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))
}

fn extract(tables: &[PathBuf], games: &Path, layouts: &Path) -> Result<()> {
    for folder in [games, layouts] {
        std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    }
    let mut failed = 0;
    for path in tables {
        let (game, layout) = match table::read(path) {
            Ok(read) => read,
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
            table::merge(&mut known, game, &layout);
            known
        } else {
            game
        };
        save(&target, &game)?;
        save(&layouts.join(file_name(&game.game_name)), &layout)?;
        println!(
            "{}: {sent} events in the table, {} in {}, {} calculated numbers, {} parts",
            path.file_name().unwrap_or_default().to_string_lossy(),
            game.events.len(),
            target.display(),
            game.unresolved.len(),
            layout.parts.len(),
        );
    }
    match failed {
        0 => Ok(()),
        n => Err(format!("{n} of {} tables could not be read", tables.len())),
    }
}

fn link_vps(database: &Path, games: &Path) -> Result<()> {
    let known: Vec<vps::Entry> = load(database)?;
    for path in game_files(games)? {
        let mut game: Game = load(&path)?;
        let before = game.machine.clone();
        vps::correct_kind(&mut game.machine, &known);
        let Some(entry) = vps::find(&game.machine, &known) else {
            println!("{}: no single match, add vps_id by hand", game.machine.name);
            if game.machine != before {
                save(&path, &game)?;
            }
            continue;
        };
        vps::link(&mut game.machine, entry);
        if game.machine != before {
            println!("{}: {} ({})", game.machine.name, entry.id, entry.name);
            save(&path, &game)?;
        }
    }
    Ok(())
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

fn game_files(games: &Path) -> Result<Vec<PathBuf>> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(games)
        .map_err(|e| format!("{}: {e}", games.display()))?
        .filter_map(|e| Some(e.ok()?.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    files.sort();
    Ok(files)
}

/// One line of the list of games on the website.
#[derive(serde::Serialize)]
struct Entry {
    id: String,
    machine: model::Machine,
    parts: usize,
    lights: usize,
    inserts: usize,
}

fn index(games: &Path, layouts: &Path) -> Result<()> {
    let mut entries = Vec::new();
    for path in game_files(games)? {
        let game: Game = load(&path)?;
        let id = file_name(&game.game_name);
        let layout: Layout = load(&layouts.join(&id))?;
        let lights = layout
            .parts
            .iter()
            .filter(|p| p.kind == model::PartKind::Light);
        entries.push(Entry {
            id: id.replace(".json", ""),
            parts: layout.parts.len() - lights.clone().count(),
            inserts: lights.clone().filter(|p| p.insert).count(),
            lights: lights.count(),
            machine: game.machine,
        });
    }
    entries.sort_by_key(|e| e.machine.name.to_lowercase());
    println!(
        "{}",
        serde_json::to_string(&entries).map_err(|e| e.to_string())?
    );
    Ok(())
}

fn check(games: &Path) -> Result<()> {
    let files = game_files(games)?;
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
            schema::<Game>(),
            "run: vpx-game-defs schema > schema/game.schema.json"
        );
    }

    #[test]
    fn game_files_are_fine() {
        check(Path::new("games")).unwrap();
    }

    #[test]
    fn every_game_has_a_layout() {
        for entry in std::fs::read_dir("games").unwrap() {
            let game: Game = load(&entry.unwrap().path()).unwrap();
            let named = game.parts.iter().map(|p| &p.object);
            let named = named.chain(game.coils.iter().flat_map(|c| &c.objects));
            let path = Path::new("layouts").join(file_name(&game.game_name));
            let layout: Layout =
                serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
            assert_eq!(layout.game_name, game.game_name);
            assert!(!layout.parts.is_empty(), "{} has no parts", game.game_name);
            for object in named {
                assert!(
                    layout.parts.iter().any(|p| p.name == *object),
                    "{}: no part {object}",
                    game.game_name
                );
            }
        }
    }

    #[test]
    fn file_name_is_safe() {
        assert_eq!(file_name("Eye of the Tiger"), "eye_of_the_tiger.json");
    }
}
