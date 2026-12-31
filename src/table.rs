//! Turns a table file into a draft game definition.
use crate::model::*;
use crate::script::{
    Found, State, area_names, find_calls, game_name, kicked_per_routine, listed_events,
    names_per_routine, picked_lights, single_lights, uses_pinmame,
};
use regex::Regex;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io;
use std::path::Path;
use std::sync::LazyLock;
use vpin::vpx::gameitem::GameItemEnum;
use vpin::vpx::gameitem::flasher::{AddBlendMode, Flasher};
use vpin::vpx::gameitem::hittarget::TargetType;

/// Reads a table. A script next to it with the same name wins from the one
/// inside, as in Visual Pinball.
pub fn read(path: &Path) -> io::Result<(Game, Layout)> {
    let mut vpx = vpin::vpx::open(path)?;
    let info = vpx.read_tableinfo()?;
    let data = vpx.read_gamedata()?;
    let sidecar = path.with_extension("vbs");
    let script = if sidecar.is_file() {
        String::from_utf8_lossy(&std::fs::read(sidecar)?).into_owned()
    } else {
        data.code.string.clone()
    };
    let script = one_line_ending(&script);
    if uses_pinmame(&script) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "uses PinMAME, see https://github.com/vpinball/pinmame-game-defs",
        ));
    }
    let width = f64::from(data.right - data.left);
    let height = f64::from(data.bottom - data.top);
    let items = vpx.read_gameitems()?;
    let inserts: Vec<(f32, f32, &str)> = items.iter().filter_map(insert).collect();
    let parts: Vec<Part> = items.iter().filter_map(part).collect();
    let bumpers: Vec<(f64, f64)> = parts
        .iter()
        .filter(|p| p.kind == PartKind::Bumper)
        .map(|p| (p.x, p.y))
        .collect();
    let collections: Vec<(String, Vec<String>)> = vpx
        .read_collections()?
        .into_iter()
        .map(|c| (c.name, c.items))
        .collect();
    let general = general_lights(&collections);
    let single = lights_alone(&script, &collections, &parts);
    let parts: Vec<Part> = parts
        .into_iter()
        .map(|p| by_use(under_insert(p, &inserts), &general, &single))
        .map(|p| in_bumper(p, &bumpers))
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
    let found = per_item(find_calls(&script), &collections);
    let sent = found.iter().filter_map(|f| f.event.clone().ok()).collect();
    let mut events = build(&found, &listed_events(&script, &sent), &parts);
    place_by_kick(&mut events, &kicked_per_routine(&script), &parts);
    place_by_light(&mut events, &names_per_routine(&script), &parts);
    let switches = used_switches(&script, &collections);
    let layout = Layout {
        schema_version: SCHEMA_VERSION,
        game_name: name.clone(),
        file: file.clone(),
        playfield: Playfield {
            width: round(width),
            height: round(height),
            units: Units::Vpx,
        },
        parts: parts_to_draw(parts, &found, &switches),
    };
    let backglass = crate::display::read_backglass(path).unwrap_or_else(|e| {
        eprintln!("displays of the backglass left out: {e}");
        Vec::new()
    });
    let text = |s: Option<String>| s.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    let game = Game {
        schema_version: SCHEMA_VERSION,
        game_name: name,
        machine: machine(&file, &folder),
        parts: Vec::new(),
        coils: Vec::new(),
        inputs: Vec::new(),
        outputs: Vec::new(),
        displays: crate::display::displays(&script, &backglass),
        mechanisms: crate::display::reels(&backglass),
        sources: vec![Source {
            kind: SourceKind::VpxTable,
            original_filename: Some(file),
            revision: text(info.table_version),
            locator: None,
            attribution: text(info.author_name),
        }],
        events,
    };
    Ok((game, layout))
}

/// Visual Pinball also ends a line at a single carriage return, which old
/// tables have between the usual line endings.
fn one_line_ending(script: &str) -> String {
    script.replace("\r\n", "\n").replace('\r', "\n")
}

/// A collection has one routine for all its items, which gets the position of
/// the item: `DOF 110 + idx, DOFPulse` is 110 for the first one.
fn per_item(found: Vec<Found>, collections: &[(String, Vec<String>)]) -> Vec<Found> {
    static ROUTINE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)^(\w+)_(?:hit|unhit|spin|dropped)$").unwrap());
    static SUM: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)^(?:(\d+)\s*\+\s*[a-z]\w*|[a-z]\w*\s*\+\s*(\d+))$").unwrap()
    });
    let items = |f: &Found| {
        let sum = SUM.captures(f.event.as_ref().err()?)?;
        let first: u32 = sum.get(1).or(sum.get(2))?.as_str().parse().ok()?;
        let name = &ROUTINE.captures(&f.call.routine)?[1];
        let (_, items) = collections
            .iter()
            .find(|(c, _)| c.eq_ignore_ascii_case(name))?;
        Some((first, items))
    };
    let mut all = Vec::new();
    for f in found {
        let Some((first, items)) = items(&f) else {
            all.push(f);
            continue;
        };
        all.extend((first..).zip(items).map(|(number, item)| Found {
            event: Ok(number),
            mentions: vec![item.clone()],
            ..f.clone()
        }));
    }
    all
}

/// How many events each routine sends, by its name in lower case.
fn sent_per_routine(events: &[Event]) -> HashMap<String, usize> {
    let mut sent: HashMap<String, usize> = HashMap::new();
    for e in events {
        let routines: HashSet<String> = e.calls.iter().map(|c| c.routine.to_lowercase()).collect();
        for r in routines {
            *sent.entry(r).or_default() += 1;
        }
    }
    sent
}

/// An event that is only sent by routines that kick a ball out of a saucer
/// happens at that saucer. A routine for several saucers has to send no other
/// event, as it could be for one of them. A key or the start of the table does
/// more than that.
fn place_by_kick(events: &mut [Event], kicked: &HashMap<String, HashSet<String>>, parts: &[Part]) {
    let sent = sent_per_routine(events);
    for e in events
        .iter_mut()
        .filter(|e| e.placements.is_empty() && !in_cabinet(e.kind))
    {
        let mut placed: Vec<&Part> = Vec::new();
        let all = e.calls.iter().all(|call| {
            let routine = call.routine.to_lowercase();
            let Some(names) = kicked.get(&routine) else {
                return false;
            };
            if ["_keydown", "_keyup", "_init"]
                .iter()
                .any(|end| routine.ends_with(end))
            {
                return false;
            }
            let kickers: Vec<&Part> = parts
                .iter()
                .filter(|p| p.kind == PartKind::Kicker && names.contains(&p.name.to_lowercase()))
                .collect();
            let known = kickers.len() == 1 || (kickers.len() > 1 && sent[&routine] == 1);
            for p in kickers {
                if !placed.iter().any(|q| q.name == p.name) {
                    placed.push(p);
                }
            }
            known
        });
        if all && !placed.is_empty() {
            if e.kind == EventKind::Moment {
                let release = |p: &&Part| p.name.to_lowercase().contains("ballrelease");
                e.kind = if placed.iter().all(release) {
                    EventKind::BallRelease
                } else {
                    EventKind::Kicker
                };
            }
            e.placements = placed.into_iter().map(placement).collect();
        }
    }
}

/// A routine that sends one event and switches one or two lights or flashers
/// happens at those lights.
fn place_by_light(events: &mut [Event], names: &HashMap<String, HashSet<String>>, parts: &[Part]) {
    let sent = sent_per_routine(events);
    for e in events
        .iter_mut()
        .filter(|e| e.placements.is_empty() && !in_cabinet(e.kind))
    {
        let [call] = e.calls.as_slice() else { continue };
        let routine = call.routine.to_lowercase();
        let (Some(1), Some(used)) = (sent.get(&routine), names.get(&routine)) else {
            continue;
        };
        let lights: Vec<&Part> = parts
            .iter()
            .filter(|p| matches!(p.kind, PartKind::Light | PartKind::Flasher))
            .filter(|p| used.contains(&p.name.to_lowercase()))
            .collect();
        if (1..=2).contains(&lights.len()) {
            e.placements = lights.into_iter().map(placement).collect();
        }
    }
}

/// A shaker or knocker is in the cabinet, whatever is named along with it.
fn in_cabinet(kind: EventKind) -> bool {
    matches!(
        kind,
        EventKind::Knocker
            | EventKind::Shaker
            | EventKind::Gear
            | EventKind::Bell
            | EventKind::Chime
    )
}

fn placement(p: &Part) -> Placement {
    Placement {
        object: p.name.clone(),
        x: p.x,
        y: p.y,
    }
}

/// The triggers that do something: with a routine of their own or of a
/// collection they are in, or as the area of a magnet or plunger. Many tables
/// also use triggers to mark a position, for a sound or a moving part.
fn used_switches(script: &str, collections: &[(String, Vec<String>)]) -> HashSet<String> {
    static HIT: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)^(\w+)_(?:hit|unhit)$").unwrap());
    let names = names_per_routine(script);
    // Figures that look at the ball have a grid of triggers that turn them.
    let only_turns = |used: &HashSet<String>| {
        used.iter()
            .any(|n| n.starts_with("rot") || n.starts_with("objrot"))
            && !used
                .iter()
                .any(|n| n == "dof" || n.starts_with("addscore") || n.contains("sound"))
    };
    let mut used: HashSet<String> = names
        .iter()
        .filter(|(_, used)| !only_turns(used))
        .filter_map(|(routine, _)| HIT.captures(routine))
        .map(|c| c[1].to_lowercase())
        .collect();
    for (name, items) in collections {
        if used.contains(&name.to_lowercase()) {
            used.extend(items.iter().map(|i| i.to_lowercase()));
        }
    }
    used.extend(area_names(script));
    used
}

/// Leaves out what is no device: 3D objects without an event, walls too unless
/// they are a target, triggers that do nothing, and shadows.
fn parts_to_draw(parts: Vec<Part>, found: &[Found], switches: &HashSet<String>) -> Vec<Part> {
    static TARGET: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)target|^dt|^sw_?\d").unwrap());
    let used = |p: &Part| switches.contains(&p.name.to_lowercase());
    let sends_event = |p: &Part| {
        found.iter().any(|f| {
            f.call
                .routine
                .rsplit_once('_')
                .is_some_and(|(name, _)| name.eq_ignore_ascii_case(&p.name))
        })
    };
    let mut parts: Vec<Part> = parts
        .into_iter()
        .filter(|p| match p.kind {
            PartKind::Wall => sends_event(p) || (used(p) && TARGET.is_match(&p.name)),
            PartKind::Primitive => sends_event(p),
            PartKind::Trigger => sends_event(p) || used(p),
            PartKind::Flasher => !p.name.to_lowercase().contains("shadow"),
            _ => true,
        })
        .collect();
    parts.sort_by(|a, b| (a.kind, &a.name).cmp(&(b.kind, &b.name)));
    parts
}

fn round(v: f64) -> f64 {
    (v * 10_000.0).round() / 10_000.0
}

/// Other tables have a 3D insert, with its color in the name of the material,
/// such as `InsertPurpleOn`.
fn insert(item: &GameItemEnum) -> Option<(f32, f32, &'static str)> {
    let GameItemEnum::Primitive(p) = item else {
        return None;
    };
    Some((p.position.x, p.position.y, insert_color(&p.material)?))
}

fn insert_color(material: &str) -> Option<&'static str> {
    const COLORS: [(&str, &str); 11] = [
        ("lightblue", "#80c0ff"),
        ("purple", "#a000ff"),
        ("orange", "#ff8000"),
        ("yellow", "#ffff00"),
        ("green", "#00ff00"),
        ("white", "#ffffff"),
        ("amber", "#ffbf00"),
        ("blue", "#0000ff"),
        ("cyan", "#00ffff"),
        ("pink", "#ff60c0"),
        ("red", "#ff0000"),
    ];
    let material = material.to_lowercase();
    if !material.contains("insert") {
        return None;
    }
    COLORS
        .into_iter()
        .find(|(name, _)| material.contains(name))
        .map(|(_, color)| color)
}

fn under_insert(part: Part, inserts: &[(f32, f32, &str)]) -> Part {
    /// About a third of a normal insert, in table units.
    const NEAR: f64 = 18.0;
    if part.kind != PartKind::Light {
        return part;
    }
    let distance =
        |(x, y, _): &(f32, f32, &str)| (f64::from(*x) - part.x).hypot(f64::from(*y) - part.y);
    let nearest = inserts
        .iter()
        .filter(|i| distance(i) < NEAR)
        .min_by(|a, b| distance(a).total_cmp(&distance(b)));
    match nearest {
        Some((_, _, color)) => Part {
            insert: true,
            color: Some((*color).to_string()),
            ..part
        },
        None => part,
    }
}

/// The lights in a collection for the general lighting, in lower case.
fn general_lights(collections: &[(String, Vec<String>)]) -> HashSet<String> {
    static GENERAL: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^(?i:a?gi|col_?gi)|GI|_(?i:gi)").unwrap());
    collections
        .iter()
        .filter(|(name, _)| GENERAL.is_match(name))
        .flat_map(|(_, items)| items.iter().map(|i| i.to_lowercase()))
        .collect()
}

/// The lights the script switches one by one, in lower case, also when it picks
/// them from a collection or puts their name together.
fn lights_alone(
    script: &str,
    collections: &[(String, Vec<String>)],
    parts: &[Part],
) -> HashSet<String> {
    let mut lights = single_lights(script);
    let picked = picked_lights(script);
    for (name, items) in collections {
        if picked.collections.contains(&name.to_lowercase()) {
            lights.extend(items.iter().map(|i| i.to_lowercase()));
        }
    }
    let names = parts.iter().map(|p| p.name.to_lowercase());
    lights.extend(names.filter(|name| {
        let is_number = |rest: &str| !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit());
        let mut starts = picked.starts.iter();
        starts.any(|start| name.strip_prefix(start.as_str()).is_some_and(is_number))
    }));
    lights
}

/// The script tells more about a light than its image: it switches the general
/// lighting as a whole, and an insert on its own.
fn by_use(part: Part, general: &HashSet<String>, single: &HashSet<String>) -> Part {
    static GENERAL: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^gi(?:[^a-z]|l|bulb|$)").unwrap());
    static ELSEWHERE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"bump|bmp|flash|bulb|sling|backglass").unwrap());
    if part.kind != PartKind::Light {
        return part;
    }
    let name = part.name.to_lowercase();
    let alone = single.contains(&name);
    let insert = if GENERAL.is_match(&name) || (general.contains(&name) && !alone) {
        false
    } else {
        part.insert || (alone && !general.contains(&name) && !ELSEWHERE.is_match(&name))
    };
    Part { insert, ..part }
}

/// The light of a bumper shines through its cap, not through an insert.
fn in_bumper(part: Part, bumpers: &[(f64, f64)]) -> Part {
    /// Less than half of a bumper, in table units.
    const NEAR: f64 = 20.0;
    let inside = |(x, y): &(f64, f64)| (x - part.x).hypot(y - part.y) < NEAR;
    Part {
        insert: part.insert && !bumpers.iter().any(inside),
        ..part
    }
}

fn part(item: &GameItemEnum) -> Option<Part> {
    let new = |name: &str, kind, x: f32, y: f32| {
        Some(Part {
            name: name.to_string(),
            kind,
            x: x.into(),
            y: y.into(),
            insert: false,
            color: None,
            drops: false,
        })
    };
    let lit = |part: Option<Part>, color: &vpin::vpx::color::Color| {
        part.map(|p| Part {
            color: Some(format!("#{:02x}{:02x}{:02x}", color.r, color.g, color.b)),
            ..p
        })
    };
    match item {
        GameItemEnum::Bumper(i) => new(&i.name, PartKind::Bumper, i.center.x, i.center.y),
        GameItemEnum::Flipper(i) => new(&i.name, PartKind::Flipper, i.center.x, i.center.y),
        GameItemEnum::Gate(i) => new(&i.name, PartKind::Gate, i.center.x, i.center.y),
        GameItemEnum::Kicker(i) => new(&i.name, PartKind::Kicker, i.center.x, i.center.y),
        GameItemEnum::Plunger(i) => new(&i.name, PartKind::Plunger, i.center.x, i.center.y),
        GameItemEnum::Spinner(i) => new(&i.name, PartKind::Spinner, i.center.x, i.center.y),
        GameItemEnum::HitTarget(i) => new(&i.name, PartKind::Target, i.position.x, i.position.y)
            .map(|p| Part {
                drops: matches!(
                    i.target_type,
                    TargetType::DropTargetBeveled
                        | TargetType::DropTargetSimple
                        | TargetType::DropTargetFlatSimple
                ),
                ..p
            }),
        GameItemEnum::Trigger(i) => new(&i.name, PartKind::Trigger, i.center.x, i.center.y),
        GameItemEnum::Light(i) if !i.is_backglass => {
            // Black here means that only the second color is used.
            let black = i.color.r == 0 && i.color.g == 0 && i.color.b == 0;
            let color = if black { &i.color2 } else { &i.color };
            lit(new(&i.name, PartKind::Light, i.center.x, i.center.y), color).map(|p| Part {
                // Simple tables light up a piece of the playfield image.
                insert: !i.image.is_empty(),
                ..p
            })
        }
        GameItemEnum::Flasher(i) if i.backglass != Some(true) && gives_light(i) => {
            // The position in the file is not used by Visual Pinball, and newer
            // tables do not have it.
            let (x, y) = middle(i.drag_points.iter().map(|p| (p.x, p.y)))?;
            lit(new(&i.name, PartKind::Flasher, x, y), &i.color)
        }
        GameItemEnum::Primitive(i) if i.hit_event => {
            new(&i.name, PartKind::Primitive, i.position.x, i.position.y)
        }
        GameItemEnum::Wall(i) if !i.drag_points.is_empty() => {
            let n = i.drag_points.len() as f32;
            let x = i.drag_points.iter().map(|p| p.x).sum::<f32>() / n;
            let y = i.drag_points.iter().map(|p| p.y).sum::<f32>() / n;
            new(&i.name, PartKind::Wall, x, y)
        }
        _ => None,
    }
}

/// Most flashers only show an image, such as the letters of a high score. One
/// that gives light adds it to what is behind it.
fn gives_light(flasher: &Flasher) -> bool {
    flasher.add_blend != AddBlendMode::None || flasher.image_a.to_lowercase().contains("flash")
}

/// The middle of the box around the points, as Visual Pinball does it.
fn middle(points: impl Iterator<Item = (f32, f32)>) -> Option<(f32, f32)> {
    let (left, top, right, bottom) = points.fold(None, |found, (x, y)| {
        let (l, t, r, b) = found.unwrap_or((x, y, x, y));
        Some((x.min(l), y.min(t), x.max(r), y.max(b)))
    })?;
    Some(((left + right) / 2.0, (top + bottom) / 2.0))
}

static TITLE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(.*?)\s*\(([^()]*?)\s*(\d{4})\)").unwrap());

/// The name without what file systems and uploads did to it: "VR ROOM Get
/// Smart", "Teacher_s Pet", "110719374_SpaceMission".
fn clean_name(name: &str) -> String {
    static PREFIX: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)^(?:\d{6,}_|vr room\s+)").unwrap());
    static VERSION: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)\s+v?\d+(?:\.\d+)+\b.*$").unwrap());
    let name = PREFIX.replace(name, "");
    let name = VERSION.replace(&name, "");
    let name = name.replace("_s ", "'s ").replace(" _n_ ", " 'n' ");
    name.replace('_', " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// "Fast Draw (Gottlieb 1975).vpx" holds the name, the maker and the year.
/// Otherwise the folder often does.
fn machine(file: &str, folder: &str) -> Machine {
    let Some(c) = TITLE.captures(file).or_else(|| TITLE.captures(folder)) else {
        return Machine {
            name: clean_name(file.trim_end_matches(".vpx")),
            manufacturer: None,
            year: None,
            kind: MachineKind::OriginalTable,
            vps_id: None,
            ipdb_id: None,
        };
    };
    let maker = c[2].trim_matches([' ', '-', ',']).to_string();
    let original = maker.is_empty() || maker.to_lowercase().contains("original");
    Machine {
        name: clean_name(&c[1]),
        manufacturer: (!original).then_some(maker),
        year: c[3].parse().ok(),
        kind: if original {
            MachineKind::OriginalTable
        } else {
            MachineKind::PhysicalPinball
        },
        vps_id: None,
        ipdb_id: None,
    }
}

fn build(found: &[Found], listed: &BTreeMap<u32, String>, parts: &[Part]) -> Vec<Event> {
    let mut by_number: BTreeMap<u32, Vec<&Found>> =
        listed.keys().map(|n| (*n, Vec::new())).collect();
    for f in found {
        if let Ok(n) = &f.event {
            by_number.entry(*n).or_default().push(f);
        }
    }
    let mut events: Vec<Event> = by_number
        .iter()
        .map(|(number, found)| event(*number, found, listed.get(number), parts))
        .collect();
    number_twins(&mut events, |n| {
        by_number[&n].iter().any(|f| f.call.effect.is_some())
    });
    events
}

/// Many tables send two events for one hit: one for a coil and one for a light
/// effect. The one for the coil keeps the name.
fn number_twins(events: &mut [Event], has_device: impl Fn(u32) -> bool) {
    let mut order: Vec<usize> = (0..events.len()).collect();
    order.sort_by_key(|i| !has_device(events[*i].binding.device));
    let mut seen: HashMap<String, usize> = HashMap::new();
    for i in order {
        let e = &mut events[i];
        if e.placements.is_empty() {
            continue;
        }
        let names: Vec<&str> = e.placements.iter().map(|p| p.object.as_str()).collect();
        let times = seen
            .entry(format!("{} {}", e.label, names.join(" ")))
            .or_default();
        *times += 1;
        match times {
            1 => {}
            2 => e.label.push_str(" (second event)"),
            3 => e.label.push_str(" (third event)"),
            n => e.label.push_str(&format!(" (event {n})")),
        }
    }
}

fn event<'a>(number: u32, found: &[&Found], listed: Option<&String>, parts: &'a [Part]) -> Event {
    let mut calls: Vec<Call> = Vec::new();
    let mut placed: Vec<&'a Part> = Vec::new();
    for f in found {
        if !calls.contains(&f.call) {
            calls.push(f.call.clone());
        }
        let mut add = |p: &'a Part| {
            if !placed.iter().any(|q| q.name == p.name) {
                placed.push(p);
            }
        };
        match part_of(&f.call.routine, parts) {
            Some(p) => add(p),
            None => {
                let flipper = f.call.key.as_deref().and_then(|k| k.strip_suffix("Key"));
                f.mentions
                    .iter()
                    .map(String::as_str)
                    .chain(flipper)
                    .filter_map(|name| parts.iter().find(|p| p.name.eq_ignore_ascii_case(name)))
                    .for_each(&mut add);
            }
        }
    }
    let mut kind = kind_of(&calls, &placed);
    if kind == EventKind::Moment
        && let Some(text) = listed
    {
        kind = kind_of_text(text);
    }
    if kind == EventKind::Moment && listed.is_none() && shows_credits(found) {
        kind = EventKind::Button;
    }
    if in_cabinet(kind) {
        placed.retain(|p| {
            calls
                .iter()
                .any(|c| part_of(&c.routine, parts).is_some_and(|q| q.name == p.name))
        });
    }
    let label = listed.map_or_else(|| label_of(&calls, kind, &placed), |text| tidy(text));
    let placements: Vec<_> = placed.iter().map(|p| placement(p)).collect();
    let mut sent_by: Vec<Call> = Vec::new();
    for call in calls {
        let call = Call {
            effect: None,
            comment: None,
            code: String::new(),
            ..call
        };
        if !sent_by.contains(&call) {
            sent_by.push(call);
        }
    }
    Event {
        roles: roles(kind, &label, &placements),
        label,
        kind,
        binding: Binding {
            group: "dof.event".to_string(),
            device: number,
        },
        signal: if stays_on(found) {
            Signal::Hold
        } else {
            Signal::Pulse
        },
        placements,
        calls: sent_by,
    }
}

/// Some scripts only turn a flipper off, to be sure.
fn stays_on(found: &[&Found]) -> bool {
    let has = |state| found.iter().any(|f| f.state == state);
    has(State::On) || (has(State::Off) && !has(State::Pulse))
}

/// The light in the start button: on or off, depending on the credits.
fn shows_credits(found: &[&Found]) -> bool {
    static CREDITS: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)\bif\b.*\bcredits?\w*(?:\(\w*\))?\s*[<>=]").unwrap());
    // Some scripts also turn the general lighting off without credits.
    let general = |f: &&Found| f.call.routine.to_lowercase().starts_with("gi");
    stays_on(found)
        && !found.iter().any(general)
        && found.iter().any(|f| CREDITS.is_match(&f.call.code))
}

/// The points in the name of the sound: "bell100", "SJ_Chime_100a".
fn chime_points(calls: &[Call]) -> Option<String> {
    static SOUND: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#""([^"]*)""#).unwrap());
    static NUMBER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\d+").unwrap());
    let mut points: Vec<u32> = Vec::new();
    for call in calls {
        let sound = SOUND.captures(&call.code)?;
        let number = NUMBER
            .find_iter(&sound[1])
            .filter_map(|n| n.as_str().parse().ok())
            .filter(|n| [10, 100, 1000, 10_000].contains(n))
            .max()?;
        points.push(number);
    }
    points.sort_unstable();
    points.dedup();
    let points: Vec<String> = points.iter().map(u32::to_string).collect();
    Some(format!("Chime: {} points", points.join(" or ")))
}

/// The role of a part, for those that vpinball/pinmame-game-defs has a name for.
fn roles(kind: EventKind, label: &str, placements: &[Placement]) -> Vec<String> {
    let side = |text: &str| {
        let text = text.to_lowercase();
        match (text.contains("left"), text.contains("right")) {
            (true, false) => Some("left"),
            (false, true) => Some("right"),
            _ => None,
        }
    };
    let fixed = |role: &str| vec![role.to_string()];
    let mut roles: Vec<String> = match kind {
        EventKind::Knocker => fixed("cabinet.knocker"),
        EventKind::Chime => fixed("cabinet.chime"),
        EventKind::Bell => fixed("cabinet.bell"),
        EventKind::Shaker => fixed("cabinet.shaker"),
        EventKind::Slingshot => placements
            .iter()
            .filter_map(|p| side(&p.object))
            .chain(side(label))
            .map(|side| format!("slingshot.{side}"))
            .collect(),
        EventKind::Flipper => placements
            .iter()
            .filter_map(|p| {
                let level = if p.y > 0.75 { "lower" } else { "upper" };
                let side = side(&p.object).or_else(|| side(label))?;
                Some(format!("flipper.{level}.{side}"))
            })
            .collect(),
        _ => Vec::new(),
    };
    roles.sort();
    roles.dedup();
    roles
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

    // Any wall can kick like a slingshot; some targets are made that way.
    let slingshot = calls.iter().any(|c| {
        let r = c.routine.to_lowercase();
        r.ends_with("_slingshot") && !r.contains("target")
    });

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
    } else if slingshot {
        EventKind::Slingshot
    } else if part(PartKind::Bumper) {
        EventKind::Bumper
    } else if effect("DOFDropTargets") || routine(&["_dropped"]) || placed.iter().any(|p| p.drops) {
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

fn label_of(calls: &[Call], kind: EventKind, placed: &[&Part]) -> String {
    let called = calls
        .iter()
        .map(|c| format!("{} {}", c.key.as_deref().unwrap_or(""), c.routine));
    let side = called
        .chain(placed.iter().map(|p| p.name.clone()))
        .find_map(|s| {
            let s = s.to_lowercase();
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
        (EventKind::Button, _) => return "Start button light: credits available".to_string(),
        (EventKind::Chime, _) => {
            if let Some(label) = chime_points(calls) {
                return label;
            }
        }
        _ => {}
    }
    let call = &calls[0];
    let text = match (&call.comment, &call.key) {
        (Some(comment), _) if comment.len() <= 40 && !comment.contains(['=', '(', ',']) => {
            comment.clone()
        }
        (_, Some(key)) => words(key),
        _ => hit_parts(calls).unwrap_or_else(|| words(&call.routine)),
    };
    capital(&text)
}

/// Parts that send the same event are all in its label: "target 007 or 008
/// hit". `None` when it is only one part.
fn hit_parts(calls: &[Call]) -> Option<String> {
    let mut names: Vec<String> = Vec::new();
    for call in calls {
        if let Some((name, "hit")) = call.routine.to_lowercase().rsplit_once('_') {
            // The case of the script shows where the words start.
            let name = words(&call.routine[..name.len()]);
            if !names.contains(&name) {
                names.push(name);
            }
        }
    }
    if names.len() > 4 {
        return Some(format!(
            "{} or {} other parts hit",
            names[0],
            names.len() - 1
        ));
    }
    // "target 007 or target 008" needs the word only once.
    let word = |name: &str| name.rsplit_once(' ').map(|(word, _)| word.to_string());
    let first = word(&names.first()?.clone());
    if first.is_some() && names.iter().all(|n| word(n) == first) {
        for name in names.iter_mut().skip(1) {
            *name = name.rsplit_once(' ').map_or("", |(_, n)| n).to_string();
        }
    }
    let last = names.pop()?;
    (!names.is_empty()).then(|| format!("{} or {last} hit", names.join(", ")))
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
    out.split_whitespace()
        .map(|w| match w.trim_start_matches('0') {
            // Visual Pinball numbers copies of a part: "Target001".
            n if !n.is_empty() && w.bytes().all(|b| b.is_ascii_digit()) => n,
            _ => w,
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Adds what another version of the table sends. Existing labels stay. The places
/// are those of the new layout, as the map shows that version.
pub fn merge(known: &mut Game, new: Game, layout: &Layout) {
    for event in new.events {
        match known.events.iter_mut().find(|e| e.binding == event.binding) {
            Some(e) => {
                // Without a new call there is no new place: people correct them.
                let known_calls = e.calls.len();
                for call in event.calls {
                    if !e.calls.contains(&call) {
                        e.calls.push(call);
                    }
                }
                if e.calls.len() > known_calls {
                    for p in event.placements {
                        if !e.placements.iter().any(|q| q.object == p.object) {
                            e.placements.push(p);
                        }
                    }
                }
                if event.signal == Signal::Hold {
                    e.signal = Signal::Hold;
                }
            }
            None => known.events.push(event),
        }
    }
    known.events.sort_by_key(|e| e.binding.device);
    // A part that is only in another version keeps its place there.
    let places = known.events.iter_mut().flat_map(|e| &mut e.placements);
    let places = places.chain(known.inputs.iter_mut().flat_map(|i| &mut i.placements));
    let places = places.chain(known.outputs.iter_mut().flat_map(|o| &mut o.placements));
    for placed in places {
        if let Some(p) = layout.parts.iter().find(|p| p.name == placed.object) {
            (placed.x, placed.y) = (p.x, p.y);
        }
    }
    for e in &mut known.events {
        if e.roles.is_empty() {
            e.roles = roles(e.kind, &e.label, &e.placements);
        }
    }
    // People correct these too.
    if known.displays.is_empty() {
        known.displays = new.displays;
    }
    if known.mechanisms.is_empty() {
        known.mechanisms = new.mechanisms;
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
        let events = build(&find_calls(script), &BTreeMap::new(), parts);
        Game {
            schema_version: SCHEMA_VERSION,
            game_name: "test".into(),
            machine: machine("Fast Draw (Gottlieb 1975)_MOD.vpx", ""),
            parts: Vec::new(),
            coils: Vec::new(),
            inputs: Vec::new(),
            outputs: Vec::new(),
            displays: Vec::new(),
            mechanisms: Vec::new(),
            events,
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
        let m = machine("VR ROOM Teacher_s Pet (Inder - 1965).vpx", "");
        assert_eq!(m.name, "Teacher's Pet");
        assert_eq!(m.manufacturer.as_deref(), Some("Inder"));
        let m = machine("110719374_SpaceMission v1.2.3 final.vpx", "");
        assert_eq!(m.name, "SpaceMission");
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
        let events = build(&[], &listed, &[]);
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
            insert: false,
            color: None,
            drops: false,
        };
        let g = game("Sub bumper1_Hit\nDOF 107, 2\nEnd Sub", &[bumper]);
        assert_eq!(g.events[0].kind, EventKind::Bumper);
        assert_eq!(g.events[0].placements[0].x, 0.25);
    }

    #[test]
    fn part_named_in_the_call_gives_the_place() {
        let part = |name: &str, kind| Part {
            name: name.into(),
            kind,
            x: 0.9,
            y: 0.9,
            insert: false,
            color: None,
            drops: false,
        };
        let parts = [
            part("BallRelease", PartKind::Kicker),
            part("LeftFlipper", PartKind::Flipper),
        ];
        let g = game(
            "Sub T_KeyDown(k)\nIf k = LeftFlipperKey Then\nDOF 101, 1\nEnd If\nEnd Sub\nSub NewBall\nPlaySoundAt SoundFXDOF(\"x\", 123, DOFPulse, DOFContactors), BallRelease\nEnd Sub",
            &parts,
        );
        assert_eq!(g.events[0].placements[0].object, "LeftFlipper");
        assert_eq!(g.events[1].placements[0].object, "BallRelease");
    }

    #[test]
    fn light_in_the_routine_gives_the_place() {
        let script = "Sub Flash1(Enabled)\ncLight1.state = 0\nDOF 115, 2\nEnd Sub";
        let light = Part {
            name: "CLight1".into(),
            kind: PartKind::Light,
            x: 0.3,
            y: 0.2,
            insert: false,
            color: None,
            drops: false,
        };
        let mut g = game(script, &[]);
        place_by_light(&mut g.events, &names_per_routine(script), &[light]);
        assert_eq!(g.events[0].placements[0].object, "CLight1");
    }

    #[test]
    fn saucer_in_the_routine_gives_the_place() {
        let parts = [
            named("Kicker1", PartKind::Kicker, false),
            named("Kicker2", PartKind::Kicker, false),
        ];
        let placed = |script: &str| {
            let mut g = game(script, &parts);
            place_by_kick(&mut g.events, &kicked_per_routine(script), &parts);
            let names = |e: &Event| -> Vec<String> {
                e.placements.iter().map(|p| p.object.clone()).collect()
            };
            g.events
                .iter()
                .map(|e| (e.kind, names(e)))
                .collect::<Vec<_>>()
        };
        let one = "Sub Out1\nDOF 211, DOFPulse\nkicker1.kick 30, 10\nEnd Sub\n";
        assert_eq!(placed(one), [(EventKind::Kicker, vec!["Kicker1".into()])]);
        // Also sent for something else.
        let other = format!("{one}Sub Award\nDOF 211, DOFPulse\nEnd Sub");
        assert_eq!(placed(&other), [(EventKind::Moment, vec![])]);
        // One of the two saucers, but not known which.
        let both =
            "Sub Out\nDOF 1, 2\nKicker1.Kick 1, 2\nDOF 3, 2\nKicker2.KickZ 1, 2, 3, 4\nEnd Sub";
        assert!(placed(both).iter().all(|(_, names)| names.is_empty()));
        let knocker = "Sub Out1\nPlaySound SoundFXDOF(\"k\", 122, DOFPulse, DOFKnocker)\nKicker1.Kick 1, 2\nEnd Sub";
        assert_eq!(placed(knocker), [(EventKind::Knocker, vec![])]);
        let key = "Sub Table1_KeyDown(k)\nDOF 1, 2\nKicker1.Kick 1, 2\nEnd Sub";
        assert_eq!(placed(key), [(EventKind::Moment, vec![])]);
    }

    #[test]
    fn carriage_return_ends_a_line() {
        let script = one_line_ending("Sub A_Hit\r\nDOF 101, 2\rEnd Sub\rSub B_Hit\rDOF 102, 2\r\n");
        let found = find_calls(&script);
        assert_eq!(found[0].call.routine, "A_Hit");
        assert_eq!(found[1].call.routine, "B_Hit");
    }

    #[test]
    fn collection_has_an_event_per_item() {
        let script = "Sub Lanes_Hit(idx)\nDOF 110 + idx, DOFPulse\nEnd Sub\nSub Add(n)\nDOF 130 + n, DOFPulse\nEnd Sub";
        let lanes = [("lanes".into(), vec!["LaneA".into(), "LaneB".into()])];
        let found = per_item(find_calls(script), &lanes);
        assert_eq!(found[0].event, Ok(110));
        assert_eq!(found[1].event, Ok(111));
        assert_eq!(found[1].mentions, ["LaneB"]);
        assert_eq!(found[2].event, Err("130 + n".into()));
    }

    #[test]
    fn general_lighting_is_no_insert() {
        let light = |name: &str, insert| Part {
            name: name.into(),
            kind: PartKind::Light,
            x: 0.0,
            y: 0.0,
            insert,
            color: None,
            drops: false,
        };
        let general = general_lights(&[
            ("aGiLights".into(), vec!["Light9".into(), "LBonus1".into()]),
            ("Targets".into(), vec!["bl009".into()]),
        ]);
        let single = single_lights("bl009.State = 1\nLBonus1.State = 1\n'old.State = 1");
        let insert = |name, image| by_use(light(name, image), &general, &single).insert;
        assert!(!insert("gi34", true));
        assert!(!insert("Light9", true));
        assert!(insert("LBonus1", true));
        assert!(insert("bl009", false));
        assert!(!insert("old", false));
        assert!(insert("old", true));
    }

    #[test]
    fn insert_gives_the_light_its_color() {
        assert_eq!(insert_color("InsertRedOffTridarker"), Some("#ff0000"));
        assert_eq!(insert_color("Rubber White"), None);
        let light = Part {
            name: "L1".into(),
            kind: PartKind::Light,
            x: 100.0,
            y: 200.0,
            insert: false,
            color: Some("#000000".into()),
            drops: false,
        };
        let inserts = [(103.0, 201.0, "#a000ff")];
        let lit = under_insert(light.clone(), &inserts);
        assert!(lit.insert);
        assert!(in_bumper(lit.clone(), &[(200.0, 200.0)]).insert);
        assert!(!in_bumper(lit.clone(), &[(lit.x + 5.0, lit.y)]).insert);
        assert_eq!(lit.color.as_deref(), Some("#a000ff"));
        assert_eq!(
            under_insert(light.clone(), &[(150.0, 200.0, "#ff0000")]),
            light
        );
    }

    #[test]
    fn helpers_are_left_out() {
        let part = |name: &str, kind| Part {
            name: name.into(),
            kind,
            x: 0.5,
            y: 0.5,
            insert: false,
            color: None,
            drops: false,
        };
        let script = "Sub Idols_Hit(i)\nCrow.RotZ = i * 2\nEnd Sub\nSub sw1_Hit\nEnd Sub\nSub Lanes_Hit(i)\nEnd Sub\n\
            Magnet.InitMagnet GrabMagnet, 30\nPlaySoundAt \"x\", ShakerPosition";
        let collections = [
            ("Lanes".to_string(), vec!["sw2".to_string()]),
            ("Idols".to_string(), vec!["IdolPos1".to_string()]),
        ];
        let kept = parts_to_draw(
            vec![
                part("sw1", PartKind::Trigger),
                part("sw2", PartKind::Trigger),
                part("GrabMagnet", PartKind::Trigger),
                part("ShakerPosition", PartKind::Trigger),
                part("IdolPos1", PartKind::Trigger),
                part("BallShadow1", PartKind::Flasher),
                part("Dome1", PartKind::Flasher),
            ],
            &[],
            &used_switches(script, &collections),
        );
        let names: Vec<_> = kept.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["GrabMagnet", "sw1", "sw2", "Dome1"]);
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
    fn shared_event_names_all_its_parts() {
        let label = |parts: &[&str]| {
            let script: String = parts
                .iter()
                .map(|p| format!("Sub {p}_Hit\nDOF 111, DOFPulse\nEnd Sub\n"))
                .collect();
            game(&script, &[]).events[0].label.clone()
        };
        assert_eq!(label(&["Target007"]), "Target 7 hit");
        assert_eq!(label(&["Target007", "Target008"]), "Target 7 or 8 hit");
        assert_eq!(label(&["sw1", "sw2", "Lock"]), "Sw 1, sw 2 or lock hit");
        assert_eq!(
            label(&["sw1", "sw2", "sw3", "sw4", "sw5"]),
            "Sw 1 or 4 other parts hit"
        );
    }

    #[test]
    fn roles_have_side_and_level() {
        let place = |object: &str, y| Placement {
            object: object.into(),
            x: 0.3,
            y,
        };
        let flipper = |label, places: &[Placement]| roles(EventKind::Flipper, label, places);
        assert_eq!(
            flipper(
                "Left flipper",
                &[place("LeftFlipper", 0.85), place("Flipper3", 0.4)]
            ),
            ["flipper.lower.left", "flipper.upper.left"]
        );
        assert!(flipper("Left flipper", &[]).is_empty());
        assert_eq!(
            roles(EventKind::Slingshot, "Right slingshot", &[]),
            ["slingshot.right"]
        );
        assert!(roles(EventKind::Bumper, "Left bumper", &[]).is_empty());
    }

    #[test]
    fn merging_keeps_labels_and_adds_events() {
        let mut a = game("Sub A_Hit\nDOF 110, 2\nEnd Sub", &[]);
        a.events[0].label = "Castle gate".into();
        let b = game("Sub A_Hit\nDOF 110, 2\nDOF 105, 2\nEnd Sub", &[]);
        let place = |object: &str, x| Placement {
            object: object.into(),
            x,
            y: 0.5,
        };
        a.events[0].placements = vec![place("A", 0.1), place("Gone", 0.1)];
        let layout = Layout {
            schema_version: SCHEMA_VERSION,
            game_name: String::new(),
            file: String::new(),
            playfield: Playfield {
                width: 1.0,
                height: 2.0,
                units: Units::Vpx,
            },
            parts: vec![Part {
                name: "A".into(),
                kind: PartKind::Target,
                x: 0.2,
                y: 0.5,
                insert: false,
                color: None,
                drops: false,
            }],
        };
        merge(&mut a, b, &layout);
        assert_eq!(
            a.events[1].placements,
            [place("A", 0.2), place("Gone", 0.1)]
        );
        assert_eq!(a.events.len(), 2);
        assert_eq!(a.events[0].binding.device, 105);
        assert_eq!(a.events[1].label, "Castle gate");
    }

    fn named(name: &str, kind: PartKind, drops: bool) -> Part {
        Part {
            name: name.into(),
            kind,
            x: 0.5,
            y: 0.8,
            insert: false,
            color: None,
            drops,
        }
    }

    #[test]
    fn a_flipper_that_is_only_turned_off() {
        let parts = [named("RightFlipper", PartKind::Flipper, false)];
        let script = "Sub EndOfBall2()\nPlaySoundAt SoundFXDOF(\"x\", 102, DOFOff, DOFFlippers), RightFlipper\nEnd Sub";
        let e = &game(script, &parts).events[0];
        assert_eq!(e.label, "Right flipper");
        assert_eq!(e.signal, Signal::Hold);
    }

    #[test]
    fn the_light_of_the_start_button() {
        let script = "Sub Table1_Init\nIf Credits > 0 Then DOF 125, DOFOn\nEnd Sub";
        let e = &game(script, &[]).events[0];
        assert_eq!(e.kind, EventKind::Button);
        assert_eq!(e.label, "Start button light: credits available");
        let script = "Sub Table1_Init\nIf Credits(0) = 0 Then\nDOF 125, DOFOff\nEnd If\nEnd Sub";
        assert_eq!(game(script, &[]).events[0].kind, EventKind::Button);
        let script = "Sub GiOn\nDOF 125, DOFOn\nEnd Sub\nSub Start\nIf Credits < 1 Then DOF 125, DOFOff\nEnd Sub";
        assert_eq!(game(script, &[]).events[0].kind, EventKind::Moment);
        let script = "Sub Table1_Init\nDOF 125, DOFOn\nEnd Sub";
        assert_eq!(game(script, &[]).events[0].kind, EventKind::Moment);
    }

    #[test]
    fn chimes_are_named_after_their_points() {
        let chime =
            |sound: &str| format!("PlaySound SoundFXDOF(\"{sound}\", 153, DOFPulse, DOFChimes)\n");
        let label = |sounds: &[&str]| {
            let calls: String = sounds.iter().map(|s| chime(s)).collect();
            let script = format!("Sub PlayChime(x)\n{calls}End Sub");
            game(&script, &[]).events[0].label.clone()
        };
        assert_eq!(
            label(&["SpinACard_1_10_Point_Bell", "SJ_Chime_10a"]),
            "Chime: 10 points"
        );
        assert_eq!(label(&["bell100", "bell10"]), "Chime: 10 or 100 points");
        assert_eq!(label(&["bell"]), "Play chime");
    }

    #[test]
    fn two_events_for_one_hit() {
        let parts = [named("Target001", PartKind::Target, false)];
        let script = "Sub Target001_Hit\nDOF 215, DOFPulse\nPlaySound SoundFXDOF(\"x\", 413, DOFPulse, DOFTargets)\nEnd Sub";
        let labels: Vec<String> = game(script, &parts)
            .events
            .into_iter()
            .map(|e| e.label)
            .collect();
        assert_eq!(labels, ["Target 1 hit (second event)", "Target 1 hit"]);
    }

    #[test]
    fn a_target_that_drops() {
        let parts = [named("Target1", PartKind::Target, true)];
        let script = "Sub Target1_Hit\nDOF 108, DOFPulse\nEnd Sub";
        assert_eq!(game(script, &parts).events[0].kind, EventKind::DropTarget);
    }

    #[test]
    fn a_flasher_is_in_the_middle_of_its_box() {
        let points = [(0.0, 0.0), (10.0, 0.0), (10.0, 4.0), (9.0, 4.0)];
        assert_eq!(middle(points.into_iter()), Some((5.0, 2.0)));
        assert_eq!(middle([].into_iter()), None);
    }
}
