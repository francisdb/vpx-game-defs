//! Turns a table file into a draft game definition.
use crate::model::*;
use crate::script::{Found, State, find_calls, game_name, listed_events};
use regex::Regex;
use std::collections::BTreeMap;
use std::io;
use std::path::Path;
use std::sync::LazyLock;
use vpin::vpx::gameitem::GameItemEnum;

/// A named part and its place on the playfield.
#[derive(Debug, Clone, PartialEq)]
pub struct Part {
    pub name: String,
    pub kind: PartKind,
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PartKind {
    Bumper,
    Flipper,
    Gate,
    Kicker,
    Plunger,
    Spinner,
    Target,
    Trigger,
    Wall,
}

/// Reads a table. A script next to it with the same name wins from the one
/// inside, as in Visual Pinball.
pub fn read(path: &Path) -> io::Result<Game> {
    let mut vpx = vpin::vpx::open(path)?;
    let info = vpx.read_tableinfo()?;
    let data = vpx.read_gamedata()?;
    let sidecar = path.with_extension("vbs");
    let script = if sidecar.is_file() {
        String::from_utf8_lossy(&std::fs::read(sidecar)?).into_owned()
    } else {
        data.code.string.clone()
    };
    let width = f64::from(data.right - data.left);
    let height = f64::from(data.bottom - data.top);
    let parts: Vec<Part> = vpx
        .read_gameitems()?
        .iter()
        .filter_map(part)
        .map(|mut p| {
            p.x = round((p.x - f64::from(data.left)) / width);
            p.y = round((p.y - f64::from(data.top)) / height);
            p
        })
        .filter(|p| (0.0..=1.0).contains(&p.x) && (0.0..=1.0).contains(&p.y))
        .collect();
    let file = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let folder = path
        .parent()
        .and_then(Path::file_name)
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let name = game_name(&script).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!("{file} has no cGameName"),
        )
    })?;
    let found = find_calls(&script);
    let sent = found.iter().filter_map(|f| f.event.clone().ok()).collect();
    let (events, unresolved) = build(&found, &listed_events(&script, &sent), &parts);
    let text = |s: Option<String>| s.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    Ok(Game {
        schema_version: SCHEMA_VERSION,
        game_name: name,
        machine: machine(&file, &folder),
        sources: vec![Source {
            file,
            version: text(info.table_version),
            author: text(info.author_name),
            events: events.len(),
        }],
        events,
        unresolved,
    })
}

fn round(v: f64) -> f64 {
    (v * 10_000.0).round() / 10_000.0
}

fn part(item: &GameItemEnum) -> Option<Part> {
    let new = |name: &str, kind, x: f32, y: f32| {
        Some(Part {
            name: name.to_string(),
            kind,
            x: x.into(),
            y: y.into(),
        })
    };
    match item {
        GameItemEnum::Bumper(i) => new(&i.name, PartKind::Bumper, i.center.x, i.center.y),
        GameItemEnum::Flipper(i) => new(&i.name, PartKind::Flipper, i.center.x, i.center.y),
        GameItemEnum::Gate(i) => new(&i.name, PartKind::Gate, i.center.x, i.center.y),
        GameItemEnum::Kicker(i) => new(&i.name, PartKind::Kicker, i.center.x, i.center.y),
        GameItemEnum::Plunger(i) => new(&i.name, PartKind::Plunger, i.center.x, i.center.y),
        GameItemEnum::Spinner(i) => new(&i.name, PartKind::Spinner, i.center.x, i.center.y),
        GameItemEnum::HitTarget(i) => new(&i.name, PartKind::Target, i.position.x, i.position.y),
        GameItemEnum::Trigger(i) => new(&i.name, PartKind::Trigger, i.center.x, i.center.y),
        GameItemEnum::Wall(i) if !i.drag_points.is_empty() => {
            let n = i.drag_points.len() as f32;
            let x = i.drag_points.iter().map(|p| p.x).sum::<f32>() / n;
            let y = i.drag_points.iter().map(|p| p.y).sum::<f32>() / n;
            new(&i.name, PartKind::Wall, x, y)
        }
        _ => None,
    }
}

static TITLE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(.*?)\s*\(([^()]*?)\s*(\d{4})\)").unwrap());

/// "Fast Draw (Gottlieb 1975).vpx" holds the name, the maker and the year.
/// Otherwise the folder often does.
fn machine(file: &str, folder: &str) -> Machine {
    let Some(c) = TITLE.captures(file).or_else(|| TITLE.captures(folder)) else {
        return Machine {
            name: file.trim_end_matches(".vpx").to_string(),
            manufacturer: None,
            year: None,
            kind: MachineKind::OriginalTable,
        };
    };
    let maker = c[2].trim().to_string();
    let original = maker.is_empty() || maker.to_lowercase().contains("original");
    Machine {
        name: c[1].to_string(),
        manufacturer: (!original).then_some(maker),
        year: c[3].parse().ok(),
        kind: if original {
            MachineKind::OriginalTable
        } else {
            MachineKind::PhysicalPinball
        },
    }
}

fn build(
    found: &[Found],
    listed: &BTreeMap<u32, String>,
    parts: &[Part],
) -> (Vec<Event>, Vec<Unresolved>) {
    let mut by_number: BTreeMap<u32, Vec<&Found>> =
        listed.keys().map(|n| (*n, Vec::new())).collect();
    let mut unresolved = Vec::new();
    for f in found {
        match &f.event {
            Ok(n) => by_number.entry(*n).or_default().push(f),
            Err(expression) => {
                let u = Unresolved {
                    routine: f.call.routine.clone(),
                    expression: expression.clone(),
                };
                if !unresolved.contains(&u) {
                    unresolved.push(u);
                }
            }
        }
    }
    let events = by_number
        .into_iter()
        .map(|(number, found)| event(number, &found, listed.get(&number), parts))
        .collect();
    (events, unresolved)
}

fn event(number: u32, found: &[&Found], listed: Option<&String>, parts: &[Part]) -> Event {
    let mut calls: Vec<Call> = Vec::new();
    let mut placed: Vec<&Part> = Vec::new();
    for f in found {
        if !calls.contains(&f.call) {
            calls.push(f.call.clone());
        }
        if let Some(p) = part_of(&f.call.routine, parts)
            && !placed.iter().any(|q| q.name == p.name)
        {
            placed.push(p);
        }
    }
    let mut kind = kind_of(&calls, &placed);
    if kind == EventKind::Moment
        && let Some(text) = listed
    {
        kind = kind_of_text(text);
    }
    Event {
        label: listed.map_or_else(|| label_of(&calls, kind), |text| tidy(text)),
        author_text: listed.cloned(),
        kind,
        binding: Binding {
            group: "dof.event".to_string(),
            device: number,
        },
        signal: if found.iter().any(|f| f.state == State::On) {
            Signal::Hold
        } else {
            Signal::Pulse
        },
        status: Status::Draft,
        placements: placed
            .iter()
            .map(|p| Placement {
                object: p.name.clone(),
                x: p.x,
                y: p.y,
            })
            .collect(),
        calls,
    }
}

/// `Bumper1_Hit` is the routine of the part `Bumper1`.
fn part_of<'a>(routine: &str, parts: &'a [Part]) -> Option<&'a Part> {
    let (name, _) = routine.rsplit_once('_')?;
    parts.iter().find(|p| p.name.eq_ignore_ascii_case(name))
}

fn kind_of(calls: &[Call], placed: &[&Part]) -> EventKind {
    let effect = |e: &str| {
        calls.iter().any(|c| {
            c.effect
                .as_deref()
                .is_some_and(|x| x.eq_ignore_ascii_case(e))
        })
    };
    let key = |k: &str| {
        calls
            .iter()
            .any(|c| c.key.as_deref().is_some_and(|x| x.eq_ignore_ascii_case(k)))
    };
    let routine = |words: &[&str]| {
        calls.iter().any(|c| {
            let r = c.routine.to_lowercase();
            words.iter().any(|w| r.contains(w))
        })
    };
    let part = |k| placed.iter().any(|p| p.kind == k);

    // What the author chose comes first, then the part, then the names.
    if effect("DOFFlippers") {
        EventKind::Flipper
    } else if effect("DOFKnocker") {
        EventKind::Knocker
    } else if effect("DOFChimes") {
        EventKind::Chime
    } else if effect("DOFBell") {
        EventKind::Bell
    } else if effect("DOFGear") {
        EventKind::Gear
    } else if effect("DOFShaker") {
        EventKind::Shaker
    } else if routine(&["slingshot_slingshot"]) {
        EventKind::Slingshot
    } else if part(PartKind::Bumper) {
        EventKind::Bumper
    } else if effect("DOFDropTargets") || routine(&["_dropped"]) {
        EventKind::DropTarget
    } else if effect("DOFTargets") || part(PartKind::Target) {
        EventKind::Target
    } else if part(PartKind::Spinner) {
        EventKind::Spinner
    } else if part(PartKind::Kicker) {
        EventKind::Kicker
    } else if part(PartKind::Gate) {
        EventKind::Gate
    } else if part(PartKind::Trigger) {
        EventKind::Trigger
    } else if part(PartKind::Wall) && routine(&["target"]) {
        EventKind::Target
    } else if part(PartKind::Wall) && routine(&["_hit"]) {
        EventKind::Trigger
    } else if key("LeftFlipperKey") || key("RightFlipperKey") || routine(&["lflip", "rflip"]) {
        EventKind::Flipper
    } else if key("PlungerKey") {
        EventKind::Launch
    } else if routine(&["knocker"]) {
        EventKind::Knocker
    } else if routine(&["createnewball", "ballrelease", "releaseball"]) {
        EventKind::BallRelease
    } else if routine(&["flash"]) {
        EventKind::Flasher
    } else {
        EventKind::Moment
    }
}

/// The kind, from the words of the author.
fn kind_of_text(text: &str) -> EventKind {
    let text = text.to_lowercase();
    let kinds = [
        ("slingshot", EventKind::Slingshot),
        ("flipper", EventKind::Flipper),
        ("bumper", EventKind::Bumper),
        ("drop target", EventKind::DropTarget),
        ("target", EventKind::Target),
        ("spinner", EventKind::Spinner),
        ("knocker", EventKind::Knocker),
        ("shaker", EventKind::Shaker),
        ("gear", EventKind::Gear),
        ("bell", EventKind::Bell),
        ("chime", EventKind::Chime),
        ("start button", EventKind::Button),
        ("gate", EventKind::Gate),
        ("flasher", EventKind::Flasher),
    ];
    kinds
        .into_iter()
        .find(|(word, _)| text.contains(word))
        .map_or(EventKind::Moment, |(_, kind)| kind)
}

/// "LEFT SLINGSHOT" and "LeftSlingshot" both become "Left slingshot".
fn tidy(text: &str) -> String {
    let shouting = !text.chars().any(char::is_lowercase);
    let text = if shouting {
        text.to_lowercase()
    } else if text.contains(' ') {
        text.to_string()
    } else {
        words(text)
    };
    capital(text.trim())
}

fn capital(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => "Outside a routine".to_string(),
    }
}

fn label_of(calls: &[Call], kind: EventKind) -> String {
    let side = calls.iter().find_map(|c| {
        let s = format!("{} {}", c.key.as_deref().unwrap_or(""), c.routine).to_lowercase();
        if s.contains("left") || s.contains("lflip") {
            Some("Left")
        } else if s.contains("right") || s.contains("rflip") {
            Some("Right")
        } else {
            None
        }
    });
    match (kind, side) {
        (EventKind::Flipper, Some(side)) => return format!("{side} flipper"),
        (EventKind::Slingshot, Some(side)) => return format!("{side} slingshot"),
        _ => {}
    }
    let call = &calls[0];
    let text = match (&call.comment, &call.key) {
        (Some(comment), _) if comment.len() <= 40 && !comment.contains(['=', '(', ',']) => {
            comment.clone()
        }
        (_, Some(key)) => words(key),
        _ => words(&call.routine),
    };
    capital(&text)
}

/// `CaptiveTrigger_hit` becomes "captive trigger hit".
fn words(name: &str) -> String {
    let mut out = String::new();
    let mut before = ' ';
    for c in name.chars() {
        let digit = c.is_ascii_digit() && before.is_alphabetic();
        if c == '_' || (c.is_uppercase() && before.is_lowercase()) || digit {
            out.push(' ');
        }
        if c != '_' {
            out.extend(c.to_lowercase());
        }
        before = c;
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Adds what another version of the table sends. Existing labels stay.
pub fn merge(known: &mut Game, new: Game) {
    for event in new.events {
        match known.events.iter_mut().find(|e| e.binding == event.binding) {
            Some(e) => {
                for call in event.calls {
                    if !e.calls.contains(&call) {
                        e.calls.push(call);
                    }
                }
                for p in event.placements {
                    if !e.placements.iter().any(|q| q.object == p.object) {
                        e.placements.push(p);
                    }
                }
                if e.author_text.is_none() {
                    e.author_text = event.author_text;
                }
                if event.signal == Signal::Hold {
                    e.signal = Signal::Hold;
                }
            }
            None => known.events.push(event),
        }
    }
    known.events.sort_by_key(|e| e.binding.device);
    for u in new.unresolved {
        if !known.unresolved.contains(&u) {
            known.unresolved.push(u);
        }
    }
    for s in new.sources {
        if !known.sources.contains(&s) {
            known.sources.push(s);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game(script: &str, parts: &[Part]) -> Game {
        let (events, unresolved) = build(&find_calls(script), &BTreeMap::new(), parts);
        Game {
            schema_version: SCHEMA_VERSION,
            game_name: "test".into(),
            machine: machine("Fast Draw (Gottlieb 1975)_MOD.vpx", ""),
            events,
            unresolved,
            sources: vec![],
        }
    }

    #[test]
    fn machine_from_file_name() {
        let m = machine("Fast Draw (Gottlieb 1975)_MOD.vpx", "");
        assert_eq!(m.name, "Fast Draw");
        assert_eq!(m.manufacturer.as_deref(), Some("Gottlieb"));
        assert_eq!(m.year, Some(1975));
        assert_eq!(m.kind, MachineKind::PhysicalPinball);
        let m = machine("Hellraiser (Original 2022).vpx", "");
        assert_eq!(m.kind, MachineKind::OriginalTable);
    }

    #[test]
    fn folder_helps_when_the_file_name_does_not() {
        let m = machine("Blood Machines 2.0.vpx", "Blood Machines (Original 2022)");
        assert_eq!((m.name.as_str(), m.year), ("Blood Machines", Some(2022)));
    }

    #[test]
    fn list_gives_the_label_and_events_without_a_call() {
        let listed = BTreeMap::from([(129, "KNOCKER".to_string())]);
        let (events, _) = build(&[], &listed, &[]);
        assert_eq!(events[0].label, "Knocker");
        assert_eq!(events[0].kind, EventKind::Knocker);
        assert!(events[0].calls.is_empty());
    }

    #[test]
    fn part_gives_kind_and_place() {
        let bumper = Part {
            name: "Bumper1".into(),
            kind: PartKind::Bumper,
            x: 0.25,
            y: 0.5,
        };
        let g = game("Sub bumper1_Hit\nDOF 107, 2\nEnd Sub", &[bumper]);
        assert_eq!(g.events[0].kind, EventKind::Bumper);
        assert_eq!(g.events[0].placements[0].x, 0.25);
    }

    #[test]
    fn device_of_the_author_wins() {
        let g = game(
            "Sub Bumper1_Hit\nPlaySound SoundFXDOF(\"c\", 141, DOFPulse, DOFChimes)\nEnd Sub",
            &[],
        );
        assert_eq!(g.events[0].kind, EventKind::Chime);
    }

    #[test]
    fn merging_keeps_labels_and_adds_events() {
        let mut a = game("Sub A_Hit\nDOF 110, 2\nEnd Sub", &[]);
        a.events[0].label = "Castle gate".into();
        a.events[0].status = Status::Checked;
        let b = game("Sub A_Hit\nDOF 110, 2\nDOF 105, 2\nEnd Sub", &[]);
        merge(&mut a, b);
        assert_eq!(a.events.len(), 2);
        assert_eq!(a.events[0].binding.device, 105);
        assert_eq!(a.events[1].label, "Castle gate");
        assert_eq!(a.events[1].status, Status::Checked);
    }
}
