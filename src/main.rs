mod display;
mod model;
mod script;
mod table;
mod vps;

use clap::{Parser, Subcommand};
use model::{Game, Layout, SCHEMA_VERSION};
use std::collections::{BTreeMap, HashMap};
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
        /// Folder with the layouts: all parts of a table, to draw it.
        #[arg(long, default_value = "layouts")]
        layouts: PathBuf,
    },
    /// Check all game files and layouts.
    Check {
        #[arg(long, default_value = "games")]
        games: PathBuf,
        #[arg(long, default_value = "layouts")]
        layouts: PathBuf,
        /// Rewrite files that are not in the standard JSON format.
        #[arg(long)]
        fix: bool,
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
        Command::Check {
            games,
            layouts,
            fix,
        } => check(&games, &layouts, fix),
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

fn read(path: &Path) -> Result<String> {
    std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))
}

fn load<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T> {
    serde_json::from_str(&read(path)?).map_err(|e| format!("{}: {e}", path.display()))
}

/// The standard JSON format: that of `jq .`, with the keys in the order of
/// the schema.
fn to_json<T: serde::Serialize>(value: &T) -> Result<String> {
    Ok(serde_json::to_string_pretty(value).map_err(|e| e.to_string())? + "\n")
}

fn save<T: serde::Serialize>(path: &Path, value: &T) -> Result<()> {
    std::fs::write(path, to_json(value)?).map_err(|e| format!("{}: {e}", path.display()))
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
            "{}: {sent} events in the table, {} in {}, {} parts",
            path.file_name().unwrap_or_default().to_string_lossy(),
            game.events.len(),
            target.display(),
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

/// Checks everything with a number: in one of the groups, which come in this
/// order, and each number once.
fn number_problems<'a>(
    groups: &[&str],
    numbered: impl Iterator<Item = (&'a String, &'a model::Binding, &'a Vec<model::Placement>)>,
) -> Vec<String> {
    let mut problems = Vec::new();
    let mut last = None;
    for (label, binding, placements) in numbered {
        let name = format!("{} {}", binding.group, binding.device);
        let Some(group) = groups.iter().position(|g| *g == binding.group) else {
            problems.push(format!("{name}: group must be {}", groups.join(" or ")));
            continue;
        };
        let place = (group, binding.device);
        if last.is_some_and(|l| l >= place) {
            problems.push(format!("{name}: numbers must be unique and in order"));
        }
        last = Some(place);
        if label.trim().is_empty() {
            problems.push(format!("{name}: label is empty"));
        }
        for p in placements {
            if !(0.0..=1.0).contains(&p.x) || !(0.0..=1.0).contains(&p.y) {
                problems.push(format!("{name}: {} is outside the playfield", p.object));
            }
        }
    }
    problems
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
    let events = game.events.iter();
    problems.extend(number_problems(
        &["dof.event"],
        events.map(|e| (&e.label, &e.binding, &e.placements)),
    ));
    let inputs = game.inputs.iter();
    problems.extend(number_problems(
        &["pinmame.input.switch"],
        inputs.map(|i| (&i.label, &i.binding, &i.placements)),
    ));
    let outputs = game.outputs.iter();
    problems.extend(number_problems(
        &["pinmame.output.solenoid", "pinmame.output.lamp"],
        outputs.map(|o| (&o.label, &o.binding, &o.placements)),
    ));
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
    game_name: String,
    machine: model::Machine,
    parts: usize,
    lights: usize,
    inserts: usize,
    events: usize,
    kinds: BTreeMap<String, usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    updated: Option<String>,
}

/// The day each game file last changed, from the git history. Empty outside
/// a git repository.
fn last_changes(games: &Path) -> HashMap<String, String> {
    let output = std::process::Command::new("git")
        .args(["log", "--format=%cs", "--name-only", "--"])
        .arg(games)
        .output();
    match output {
        Ok(o) if o.status.success() => parse_changes(&String::from_utf8_lossy(&o.stdout)),
        _ => HashMap::new(),
    }
}

/// Reads days, newest first, each followed by the files changed on it.
fn parse_changes(log: &str) -> HashMap<String, String> {
    let mut changes = HashMap::new();
    let mut day = "";
    for line in log.lines().filter(|l| !l.is_empty()) {
        match line.strip_suffix(".json") {
            Some(path) => {
                let id = path.rsplit('/').next().unwrap_or(path);
                changes.entry(id.to_string()).or_insert(day.to_string());
            }
            None => day = line,
        }
    }
    changes
}

/// How many parts and displays of each kind there are, lights left out. What the game file
/// says about a part goes before the kind in the table.
fn kinds(game: &Game, layout: &Layout) -> BTreeMap<String, usize> {
    let name = |kind: serde_json::Value| kind.as_str().unwrap_or_default().to_string();
    let mut counts = BTreeMap::new();
    for part in &layout.parts {
        if matches!(part.kind, model::PartKind::Light | model::PartKind::Flasher) {
            continue;
        }
        let known = game.parts.iter().find(|p| p.object == part.name);
        let kind = match known.and_then(|p| p.kind) {
            Some(kind) => serde_json::json!(kind),
            None => serde_json::json!(part.kind),
        };
        *counts.entry(name(kind)).or_default() += 1;
    }
    // Tables build it from a trigger for each step, so only its name tells.
    let labels = game.parts.iter().map(|p| &p.label);
    let mut labels = labels.chain(game.events.iter().map(|e| &e.label));
    if labels.any(|l| l.to_lowercase().replace('-', " ").contains("vari target")) {
        counts.insert("vari_target".into(), 1);
    }
    for display in &game.displays {
        let kind = match (display.kind, display.width, display.height) {
            (model::DisplayKind::Segment, ..) => "segment".to_string(),
            (model::DisplayKind::Dmd, Some(w), Some(h)) => format!("dmd {w}x{h}"),
            (model::DisplayKind::Dmd, ..) => "dmd".to_string(),
        };
        *counts.entry(kind).or_default() += 1;
    }
    if !game.mechanisms.is_empty() {
        counts.insert("reel".into(), game.mechanisms.len());
    }
    counts
}

fn index(games: &Path, layouts: &Path) -> Result<()> {
    let changes = last_changes(games);
    let mut entries = Vec::new();
    for path in game_files(games)? {
        let game: Game = load(&path)?;
        let id = file_name(&game.game_name);
        let layout: Layout = load(&layouts.join(&id))?;
        let lights = layout
            .parts
            .iter()
            .filter(|p| matches!(p.kind, model::PartKind::Light | model::PartKind::Flasher));
        entries.push(Entry {
            updated: changes.get(id.trim_end_matches(".json")).cloned(),
            kinds: kinds(&game, &layout),
            events: game.events.len(),
            id: id.replace(".json", ""),
            parts: layout.parts.len() - lights.clone().count(),
            inserts: lights.clone().filter(|p| p.insert).count(),
            lights: lights.count(),
            game_name: game.game_name,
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

fn layout_problems(path: &Path, layout: &Layout) -> Vec<String> {
    let mut problems = Vec::new();
    if layout.schema_version != SCHEMA_VERSION {
        problems.push(format!("schema_version must be {SCHEMA_VERSION}"));
    }
    let expected = file_name(&layout.game_name);
    if path.file_name().is_none_or(|n| n != expected.as_str()) {
        problems.push(format!("file name must be {expected}"));
    }
    problems
}

/// Prints what is wrong with a file, and tells whether it is fine.
fn check_file<T: serde::de::DeserializeOwned + serde::Serialize>(
    path: &Path,
    fix: bool,
    problems: impl Fn(&Path, &T) -> Vec<String>,
) -> Result<bool> {
    let text = read(path)?;
    let found = match serde_json::from_str::<T>(&text) {
        Err(e) => vec![e.to_string()],
        Ok(value) => {
            let mut found = problems(path, &value);
            if text != to_json(&value)? {
                if fix {
                    save(path, &value)?;
                    println!("{}: rewritten in the standard format", path.display());
                } else {
                    found.push("not in the standard format, run: check --fix".into());
                }
            }
            found
        }
    };
    for p in &found {
        eprintln!("{}: {p}", path.display());
    }
    Ok(found.is_empty())
}

fn check(games: &Path, layouts: &Path, fix: bool) -> Result<()> {
    let (games, layouts) = (game_files(games)?, game_files(layouts)?);
    let mut bad = 0;
    for path in &games {
        bad += usize::from(!check_file(path, fix, problems)?);
    }
    for path in &layouts {
        bad += usize::from(!check_file(path, fix, layout_problems)?);
    }
    if bad > 0 {
        return Err(format!("{bad} files have problems"));
    }
    println!(
        "{} game files and {} layouts are fine",
        games.len(),
        layouts.len()
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newest_change_of_a_game_counts() {
        let log = "2026-12-31\n\ngames/a.json\n2026-12-29\n\ngames/a.json\ngames/b.c.json\n";
        let changes = parse_changes(log);
        assert_eq!(changes["a"], "2026-12-31");
        assert_eq!(changes["b.c"], "2026-12-29");
    }

    #[test]
    fn schema_file_is_up_to_date() {
        let file = std::fs::read_to_string("schema/game.schema.json").unwrap();
        assert_eq!(
            file,
            schema::<Game>(),
            "run: vpx-game-defs schema > schema/game.schema.json"
        );
        let file = std::fs::read_to_string("schema/layout.schema.json").unwrap();
        assert_eq!(
            file,
            schema::<Layout>(),
            "run: vpx-game-defs schema --layout > schema/layout.schema.json"
        );
    }

    #[test]
    fn game_files_are_fine() {
        check(Path::new("games"), Path::new("layouts"), false).unwrap();
    }

    #[test]
    fn every_game_has_a_layout() {
        for entry in std::fs::read_dir("games").unwrap() {
            let game: Game = load(&entry.unwrap().path()).unwrap();
            let named = game.parts.iter().map(|p| &p.object);
            let named = named.chain(game.coils.iter().flat_map(|c| &c.objects));
            let inputs = game.inputs.iter().flat_map(|i| &i.placements);
            let outputs = game.outputs.iter().flat_map(|o| &o.placements);
            let named = named.chain(inputs.chain(outputs).map(|p| &p.object));
            let path = Path::new("layouts").join(file_name(&game.game_name));
            let layout: Layout =
                serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
            assert_eq!(layout.game_name, game.game_name);
            // A slot machine only shows images.
            let sends = !game.events.is_empty();
            assert!(
                !sends || !layout.parts.is_empty(),
                "{} has no parts",
                game.game_name
            );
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
    fn a_file_in_another_format_is_a_problem_until_it_is_fixed() {
        let source = Path::new("games/spiritof76_1975.json");
        let game: Game = load(source).unwrap();
        let folder = std::env::temp_dir().join(format!("vpx-game-defs-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("spiritof76_1975.json");
        std::fs::write(&path, serde_json::to_string(&game).unwrap()).unwrap();
        assert!(!check_file(&path, false, problems).unwrap());
        assert!(check_file(&path, true, problems).unwrap());
        assert_eq!(read(&path).unwrap(), read(source).unwrap());
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn numbers_are_in_their_group_and_in_order() {
        let binding = |group: &str, device| model::Binding {
            group: group.into(),
            device,
        };
        let (label, nowhere) = ("Knocker".to_string(), Vec::new());
        let check = |bindings: &[model::Binding]| {
            let all = bindings.iter().map(|b| (&label, b, &nowhere));
            number_problems(&["pinmame.output.solenoid", "pinmame.output.lamp"], all).len()
        };
        let (coil, lamp) = ("pinmame.output.solenoid", "pinmame.output.lamp");
        assert_eq!(check(&[binding(coil, 7), binding(lamp, 2)]), 0);
        assert_eq!(check(&[binding(lamp, 2), binding(coil, 7)]), 1);
        assert_eq!(check(&[binding(coil, 7), binding(coil, 7)]), 1);
        assert_eq!(check(&[binding("dof.event", 7)]), 1);
    }

    #[test]
    fn file_name_is_safe() {
        assert_eq!(file_name("Eye of the Tiger"), "eye_of_the_tiger.json");
    }
}
