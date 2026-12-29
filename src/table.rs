//! Turns a table file into a draft game definition.
use crate::model::*;
use crate::script::{
    Found, State, area_names, find_calls, game_name, listed_events, names_per_routine, uses_pinmame,
};
use regex::Regex;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io;
use std::path::Path;
use std::sync::LazyLock;
use vpin::vpx::gameitem::GameItemEnum;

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
    let parts: Vec<Part> = items
        .iter()
        .filter_map(part)
        .map(|p| under_insert(p, &inserts))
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
    let mut events = build(&found, &listed_events(&script, &sent), &parts);
    place_by_light(&mut events, &names_per_routine(&script), &parts);
    let collections: Vec<(String, Vec<String>)> = vpx
        .read_collections()?
        .into_iter()
        .map(|c| (c.name, c.items))
        .collect();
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
    let text = |s: Option<String>| s.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    let game = Game {
        schema_version: SCHEMA_VERSION,
        game_name: name,
        machine: machine(&file, &folder),
        parts: Vec::new(),
        coils: Vec::new(),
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

/// A routine that sends one event and switches one or two lights or flashers
/// happens at those lights.
fn place_by_light(events: &mut [Event], names: &HashMap<String, HashSet<String>>, parts: &[Part]) {
    let mut sent: HashMap<String, usize> = HashMap::new();
    for e in events.iter() {
        let routines: HashSet<String> = e.calls.iter().map(|c| c.routine.to_lowercase()).collect();
        for r in routines {
            *sent.entry(r).or_default() += 1;
        }
    }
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

/// Leaves out what is no device: walls and 3D objects without an event,
/// triggers that do nothing, and shadows.
fn parts_to_draw(parts: Vec<Part>, found: &[Found], switches: &HashSet<String>) -> Vec<Part> {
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
            PartKind::Wall | PartKind::Primitive => sends_event(p),
            PartKind::Trigger => sends_event(p) || switches.contains(&p.name.to_lowercase()),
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

fn part(item: &GameItemEnum) -> Option<Part> {
    let new = |name: &str, kind, x: f32, y: f32| {
        Some(Part {
            name: name.to_string(),
            kind,
            x: x.into(),
            y: y.into(),
            insert: false,
            color: None,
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
        GameItemEnum::HitTarget(i) => new(&i.name, PartKind::Target, i.position.x, i.position.y),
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
        GameItemEnum::Flasher(i) if i.backglass != Some(true) => lit(
            new(&i.name, PartKind::Flasher, i.pos_x?, i.pos_y?),
            &i.color,
        ),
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
    by_number
        .into_iter()
        .map(|(number, found)| event(number, &found, listed.get(&number), parts))
        .collect()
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
    if in_cabinet(kind) {
        placed.retain(|p| {
            calls
                .iter()
                .any(|c| part_of(&c.routine, parts).is_some_and(|q| q.name == p.name))
        });
    }
    let label = listed.map_or_else(|| label_of(&calls, kind), |text| tidy(text));
    let placements: Vec<_> = placed.iter().map(|p| placement(p)).collect();
    let mut sent_by: Vec<Call> = Vec::new();
    for call in calls {
        let call = Call {
            effect: None,
            comment: None,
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
        signal: if found.iter().any(|f| f.state == State::On) {
            Signal::Hold
        } else {
            Signal::Pulse
        },
        placements,
        calls: sent_by,
    }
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
    out.split_whitespace().collect::<Vec<_>>().join(" ")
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
    for e in &mut known.events {
        // A part that is only in another version keeps its place there.
        for placed in &mut e.placements {
            if let Some(p) = layout.parts.iter().find(|p| p.name == placed.object) {
                (placed.x, placed.y) = (p.x, p.y);
            }
        }
        if e.roles.is_empty() {
            e.roles = roles(e.kind, &e.label, &e.placements);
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
        let events = build(&find_calls(script), &BTreeMap::new(), parts);
        Game {
            schema_version: SCHEMA_VERSION,
            game_name: "test".into(),
            machine: machine("Fast Draw (Gottlieb 1975)_MOD.vpx", ""),
            parts: Vec::new(),
            coils: Vec::new(),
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
        };
        let mut g = game(script, &[]);
        place_by_light(&mut g.events, &names_per_routine(script), &[light]);
        assert_eq!(g.events[0].placements[0].object, "CLight1");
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
        };
        let inserts = [(103.0, 201.0, "#a000ff")];
        let lit = under_insert(light.clone(), &inserts);
        assert!(lit.insert);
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
        assert_eq!(label(&["Target007"]), "Target 007 hit");
        assert_eq!(label(&["Target007", "Target008"]), "Target 007 or 008 hit");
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
}
