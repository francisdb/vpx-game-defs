//! Finds the DOF calls in a table script.
use crate::model::Call;
use regex::Regex;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::LazyLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Off,
    On,
    Pulse,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// `Err` holds the expression when the number is not a plain number.
    pub event: Result<u32, String>,
    pub state: State,
    pub call: Call,
    /// Other names in the same statement, such as `BallRelease` in
    /// `PlaySoundAt SoundFXDOF("x", 123, DOFPulse, DOFContactors), BallRelease`.
    pub mentions: Vec<String>,
}

static ROUTINE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)^\s*(?:(?:public|private|default)\s+)*(?:sub|function)\s+(\w+)\s*(?:\([^)]*\))?(.*)$",
    )
    .unwrap()
});
static END: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\bend\s+(?:sub|function)\b").unwrap());
static CALL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(DOF|DOFALT|DOFGadget|SoundFXDOF\w*|\w+DOF)\b\s*").unwrap()
});
static CONST: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\bconst\s+(\w+)\s*=\s*(\d+)\b").unwrap());
static LISTED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^\s*'[\s'*]*(?:DOF\s*)?E?(\d{3})\s*(?:[-=:.)>]+\s*|\s+)(?:(?:0/1|\d)\s+)?([a-z].{2,})$")
        .unwrap()
});
static UNUSED: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)unused|^not used|^nil$").unwrap());
/// The next number in a line of the list.
static NEXT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r",\s*E?(\d{3})\s+").unwrap());
/// How lines of a change log start.
static CHANGE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(?:fixed|added|changed|removed|updated|converted|adjusted|replaced)\b")
        .unwrap()
});
static KEY: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\b(?:if|case)\b.*?\b(\w*key)\b").unwrap());
static KEY_ROUTINE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)key(?:down|up)$").unwrap());
/// A call, not one of the definitions that many scripts copy.
static PINMAME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?i)\bLoadVPM\w*\s*\(?\s*""#).unwrap());
static GAME_NAME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?i)\bcGameName\s*=\s*"([^"]+)""#).unwrap());

/// Whether the table runs a ROM in PinMAME.
pub fn uses_pinmame(script: &str) -> bool {
    let has = |pattern: &Regex| {
        script
            .lines()
            .any(|line| pattern.is_match(split_comment(line).0))
    };
    // Tables without a ROM keep one of the two, as an unused helper.
    static CONTROLLER: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r#"(?i)CreateObject\("VPinMAME\.Controller"\)"#).unwrap());
    static INIT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^\s*vpmInit\s+Me\b").unwrap());
    has(&PINMAME) || (has(&CONTROLLER) && has(&INIT))
}

/// The name of the routine that starts on this line.
pub fn routine_start(line: &str) -> Option<String> {
    ROUTINE.captures(line).map(|c| c[1].to_string())
}

/// The name the table gives to DOF.
pub fn game_name(script: &str) -> Option<String> {
    script
        .lines()
        .find_map(|line| GAME_NAME.captures(split_comment(line).0))
        .map(|c| c[1].trim().to_string())
}

/// The list of DOF events many authors keep as comments in their script, such
/// as `'101 - Left Flipper`. Change logs look the same, so a list only counts
/// when it has eight lines or more and the script sends most of its numbers.
pub fn listed_events(script: &str, sent: &HashSet<u32>) -> BTreeMap<u32, String> {
    const MAX_GAP: usize = 3;
    let mut blocks: Vec<BTreeMap<u32, String>> = Vec::new();
    let mut gap = MAX_GAP + 1;
    for line in script.lines() {
        let Some(c) = LISTED.captures(line) else {
            gap += 1;
            continue;
        };
        if gap > MAX_GAP {
            blocks.push(BTreeMap::new());
        }
        gap = 0;
        let Some(block) = blocks.last_mut() else {
            continue;
        };
        // One line can hold several: "Drain, 125 Ball Release".
        let text = c[2].split('\'').next().unwrap_or("");
        let mut number = c[1].parse();
        let mut start = 0;
        let mut add = |number: Result<u32, _>, text: &str| {
            let text = text.trim().trim_end_matches(',');
            if let Ok(number) = number
                && !text.is_empty()
                && !UNUSED.is_match(text)
            {
                block.entry(number).or_insert_with(|| text.to_string());
            }
        };
        for next in NEXT.captures_iter(text) {
            let all = next.get(0).expect("group 0 always matches");
            add(number, &text[start..all.start()]);
            number = next[1].parse();
            start = all.end();
        }
        add(number, &text[start..]);
    }
    let mut listed = BTreeMap::new();
    for block in blocks {
        let known = block.keys().filter(|n| sent.contains(n)).count();
        let changes = block.values().filter(|t| CHANGE.is_match(t)).count();
        if block.len() >= 8 && known * 2 > block.len() && changes < 3 {
            for (number, text) in block {
                listed.entry(number).or_insert(text);
            }
        }
    }
    listed
}

/// The arguments with the number and the state. The helpers of common sound
/// libraries end in `DOF` and take them anywhere, as in
/// `RandomSoundFlipperLeftDOF LeftFlipper, 101, DOFOn`.
fn positions(name: &str, args: &[String]) -> Option<(usize, usize)> {
    let name = name.to_lowercase();
    if name.starts_with("soundfxdof") {
        return Some((1, 2));
    }
    if name == "dof" || name == "dofalt" {
        return Some((0, 1));
    }
    let state = args.iter().position(|a| {
        matches!(
            word(a).to_lowercase().as_str(),
            "dofon" | "dofoff" | "dofpulse"
        )
    })?;
    Some((state.checked_sub(1)?, state))
}

pub fn find_calls(script: &str) -> Vec<Found> {
    let constants: HashMap<String, u32> = script
        .lines()
        .filter_map(|line| CONST.captures(split_comment(line).0))
        .filter_map(|c| Some((c[1].to_lowercase(), c[2].parse().ok()?)))
        .collect();
    let mut found = Vec::new();
    let mut routine = String::new();
    let mut key: Option<String> = None;
    let mut condition = String::new();
    for line in joined_lines(script) {
        let (code, comment) = split_comment(&line);
        let whole = format!("{condition}{code}");
        if !code.trim().is_empty() {
            condition.clear();
        }
        if code.trim_end().to_lowercase().ends_with("then") {
            condition = format!("{} ", code.trim());
        }
        let mut code = code.to_string();
        if let Some(c) = ROUTINE.captures(&code) {
            routine = c[1].to_string();
            key = None;
            code = c[2].to_string();
        }
        if KEY_ROUTINE.is_match(&routine)
            && let Some(c) = KEY.captures(&code)
            && !c[1].eq_ignore_ascii_case("key")
        {
            key = Some(c[1].to_string());
        }
        let statements = split_statements(&code);
        for m in CALL.captures_iter(&code) {
            let args = arguments(&code[m.get(0).unwrap().end()..]);
            let Some((number_at, state)) = positions(&m[1], &args) else {
                continue;
            };
            let (Some(event), Some(state)) = (args.get(number_at), args.get(state)) else {
                continue;
            };
            let event = event.trim().trim_matches(['(', ')']).trim();
            // Words next to each other are text in a message, no expression.
            let is_text = event
                .split_whitespace()
                .collect::<Vec<_>>()
                .windows(2)
                .any(|w| w.iter().all(|w| w.chars().all(char::is_alphanumeric)));
            if event.is_empty() || is_text || event.eq_ignore_ascii_case("DOFevent") {
                continue;
            }
            let number = event
                .parse()
                .ok()
                .or_else(|| constants.get(&event.to_lowercase()).copied());
            found.push(Found {
                event: number.ok_or_else(|| event.to_string()),
                state: parse_state(state),
                mentions: statements
                    .iter()
                    .find(|(range, _)| range.contains(&m.get(0).unwrap().start()))
                    .map(|(_, names)| names.clone())
                    .unwrap_or_default(),
                call: Call {
                    routine: routine.clone(),
                    key: key.clone(),
                    effect: args
                        .get(number_at + 2)
                        .map(|a| word(a))
                        .filter(|e| e.to_lowercase().starts_with("dof")),
                    comment: comment
                        .map(|c| c.trim().to_string())
                        .filter(|c| c.chars().any(char::is_alphabetic)),
                    code: whole.clone(),
                },
            });
        }
        if END.is_match(&code) {
            routine.clear();
            key = None;
        }
    }
    found
}

/// The triggers that are the area of a magnet or an automatic plunger, in lower
/// case.
pub fn area_names(script: &str) -> Vec<String> {
    static AREA: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\.?\b(?:InitMagnet|InitTurntable|InitImpulseP)\s*\(?\s*(\w+)").unwrap()
    });
    script
        .lines()
        .filter_map(|line| AREA.captures(split_comment(line).0))
        .map(|c| c[1].to_lowercase())
        .collect()
}

/// The lights the script switches one by one, in lower case.
pub fn single_lights(script: &str) -> HashSet<String> {
    static LIGHT: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\b(\w+)\.(?:state|duration)\b|\b(?:SetLightColor|FlashForMs|SetLight)\s*\(?\s*(\w+)")
            .unwrap()
    });
    let lines = joined_lines(script);
    let mut lights = HashSet::new();
    for line in &lines {
        for c in LIGHT.captures_iter(split_comment(line).0) {
            if let Some(name) = c.get(1).or(c.get(2)) {
                lights.insert(name.as_str().to_lowercase());
            }
        }
    }
    lights
}

/// How the script picks one light out of a group.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Picked {
    /// Collections, as in `BallRack(n).State = 1`.
    pub collections: HashSet<String>,
    /// How names start, as in `Eval("Bonus" & n).State = 1`.
    pub starts: HashSet<String>,
}

/// The groups the script picks a single light from, in lower case. A loop over
/// the group does not count, as that switches them together.
pub fn picked_lights(script: &str) -> Picked {
    static ITEM: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)\b(\w+)\s*\(([^()]*)\)\.(?:state|duration)\b").unwrap());
    static NAME: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r#"(?i)\beval\s*\(\s*"(\w+)"\s*&([^()]*(?:\([^()]*\))?[^()]*)\)\.(?:state|duration)\b"#,
        )
        .unwrap()
    });
    static LOOP: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)\bfor\s+(\w+)\s*=|\bnext\b").unwrap());
    static WORD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\w+").unwrap());
    let mut picked = Picked::default();
    let mut loops: Vec<String> = Vec::new();
    for line in &joined_lines(script) {
        let code = split_comment(line).0;
        if routine_start(code).is_some() {
            loops.clear();
        }
        // A loop can be on one line, so its start comes before the use.
        let mut ended = 0;
        for c in LOOP.captures_iter(code) {
            match c.get(1) {
                Some(variable) => loops.push(variable.as_str().to_lowercase()),
                None => ended += 1,
            }
        }
        let alone = |index: &str| {
            !WORD
                .find_iter(index)
                .any(|w| loops.contains(&w.as_str().to_lowercase()))
        };
        for (pattern, groups) in [
            (&ITEM, &mut picked.collections),
            (&NAME, &mut picked.starts),
        ] {
            for c in pattern.captures_iter(code).filter(|c| alone(&c[2])) {
                groups.insert(c[1].to_lowercase());
            }
        }
        loops.truncate(loops.len().saturating_sub(ended));
    }
    picked.collections.remove("eval");
    picked
}

/// The names each routine kicks a ball out of, both in lower case.
pub fn kicked_per_routine(script: &str) -> HashMap<String, HashSet<String>> {
    static KICK: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)\b(\w+)\.kick(?:z|xyz)?\b").unwrap());
    let mut kicked: HashMap<String, HashSet<String>> = HashMap::new();
    let mut routine = String::new();
    for line in script.lines() {
        let code = split_comment(line).0;
        if let Some(c) = ROUTINE.captures(code) {
            routine = c[1].to_lowercase();
        }
        for c in KICK.captures_iter(code) {
            kicked
                .entry(routine.clone())
                .or_default()
                .insert(c[1].to_lowercase());
        }
        if END.is_match(code) {
            routine.clear();
        }
    }
    kicked
}

/// The names used in each routine, both in lower case.
pub fn names_per_routine(script: &str) -> HashMap<String, HashSet<String>> {
    let mut names: HashMap<String, HashSet<String>> = HashMap::new();
    let mut routine = String::new();
    for line in script.lines() {
        let code = split_comment(line).0;
        if let Some(c) = ROUTINE.captures(code) {
            routine = c[1].to_lowercase();
        }
        for (_, used) in split_statements(code) {
            names
                .entry(routine.clone())
                .or_default()
                .extend(used.iter().map(|n| n.to_lowercase()));
        }
        if END.is_match(code) {
            routine.clear();
        }
    }
    names
}

/// The statements of a line, with the names used in each. Names inside text
/// do not count.
fn split_statements(code: &str) -> Vec<(std::ops::Range<usize>, Vec<String>)> {
    let mut statements = Vec::new();
    let (mut start, mut in_string) = (0, false);
    let mut names: Vec<String> = Vec::new();
    let mut name = String::new();
    for (i, c) in code.char_indices().chain([(code.len(), ':')]) {
        if c == '"' {
            in_string = !in_string;
        }
        if !in_string && (c.is_alphanumeric() || c == '_') {
            name.push(c);
            continue;
        }
        if !name.is_empty() {
            names.push(std::mem::take(&mut name));
        }
        if i == code.len() || (c == ':' && !in_string) {
            statements.push((start..i, std::mem::take(&mut names)));
            start = i + 1;
        }
    }
    statements
}

pub fn joined_lines(script: &str) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut open = false;
    for line in script.lines() {
        let line = line.trim_end();
        let continues = split_comment(line).0.trim_end().ends_with(" _");
        let part = if continues {
            line.trim_end_matches('_')
        } else {
            line
        };
        match lines.last_mut() {
            Some(last) if open => last.push_str(part),
            _ => lines.push(part.to_string()),
        }
        open = continues;
    }
    lines
}

pub fn split_comment(line: &str) -> (&str, Option<&str>) {
    let mut in_string = false;
    for (i, c) in line.char_indices() {
        match c {
            '"' => in_string = !in_string,
            '\'' if !in_string => return (&line[..i], Some(&line[i + 1..])),
            _ => {}
        }
    }
    (line, None)
}

/// Splits the arguments of a call, with or without parentheses around them.
fn arguments(text: &str) -> Vec<String> {
    let inner = text.strip_prefix('(').filter(|rest| {
        // "(101), 1" has parentheses around the first argument only
        let mut depth = 0;
        for c in rest.chars() {
            match c {
                '(' => depth += 1,
                ')' if depth == 0 => return false,
                ')' => depth -= 1,
                ',' if depth == 0 => return true,
                _ => {}
            }
        }
        false
    });
    let mut args = vec![String::new()];
    let (mut depth, mut in_string) = (0, false);
    for c in inner.unwrap_or(text).chars() {
        match c {
            '"' => in_string = !in_string,
            _ if in_string => {}
            '(' => depth += 1,
            ')' if depth == 0 => break,
            ')' => depth -= 1,
            ':' if depth == 0 => break,
            ',' if depth == 0 => {
                args.push(String::new());
                continue;
            }
            _ => {}
        }
        args.last_mut().unwrap().push(c);
    }
    args
}

fn word(text: &str) -> String {
    text.trim()
        .chars()
        .take_while(|c| c.is_alphanumeric() || *c == '_')
        .collect()
}

fn parse_state(text: &str) -> State {
    match word(text).to_lowercase().as_str() {
        "dofoff" | "0" | "false" => State::Off,
        "dofon" | "1" | "true" => State::On,
        "dofpulse" | "2" => State::Pulse,
        _ => State::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn light_out_of_a_group() {
        let script = "Sub Add(n)\nBallRack(n).State = 1 'GI(n).State\nFor i = 0 To 9\nGI(i).State = 1\nNext\nFor i = 1 To 9 : Eval(\"Top\" & i).State = 0 : Next\nEval(\"Bonus\" & i).State = 1\nEnd Sub";
        let picked = picked_lights(script);
        assert_eq!(picked.collections, HashSet::from(["ballrack".to_string()]));
        assert_eq!(picked.starts, HashSet::from(["bonus".to_string()]));
    }

    fn numbers(script: &str) -> Vec<Result<u32, String>> {
        find_calls(script).into_iter().map(|f| f.event).collect()
    }

    #[test]
    fn skips_numbers_that_are_not_used() {
        let script: String = (101..=110)
            .map(|n| format!("'{n} {}\n", if n == 105 { "Not Used" } else { "Drain" }))
            .collect();
        let listed = listed_events(&script, &(101..=110).collect());
        assert_eq!(listed.len(), 9);
        assert!(!listed.contains_key(&105));
    }

    #[test]
    fn finds_calls_through_a_helper() {
        let found = find_calls("Sub T1_Hit\nDOFGadget 113, DOFPulse, DOFTargets\nEnd Sub");
        assert_eq!(found[0].event, Ok(113));
        assert_eq!(found[0].call.routine, "T1_Hit");
    }

    #[test]
    fn list_with_several_events_on_a_line() {
        let script = "'101 Left Flipper, 102 Right Flipper\n'103 Left sling, 104 Right sling\n\
            '105 Bumper1, 106 bumper2, 107 Bumper3\n'108 Drain, 109 Ball Release,\n";
        let sent: HashSet<u32> = (101..=109).collect();
        let listed = listed_events(script, &sent);
        assert_eq!(listed.len(), 9);
        assert_eq!(listed[&106], "bumper2");
        assert_eq!(listed[&109], "Ball Release");
    }

    #[test]
    fn change_log_is_no_list() {
        let script: String = (101..=110)
            .map(|n| format!("'{n} - Fixed the thing\n"))
            .collect();
        assert!(listed_events(&script, &(101..=110).collect()).is_empty());
    }

    #[test]
    fn plain_call_with_comment() {
        let found = find_calls("Sub Bumper1_Hit\n  DOF 107, DOFPulse 'left bumper\nEnd Sub");
        assert_eq!(found[0].event, Ok(107));
        assert_eq!(found[0].state, State::Pulse);
        assert_eq!(found[0].call.routine, "Bumper1_Hit");
        assert_eq!(found[0].call.comment.as_deref(), Some("left bumper"));
    }

    #[test]
    fn commented_out_call_is_skipped() {
        assert!(numbers("Sub A\n ' DOF 101, 1\nEnd Sub").is_empty());
    }

    #[test]
    fn sound_call_gives_the_device() {
        let found = find_calls(
            "Sub Hit\n PlaySoundAt SoundFXDOF(Pick(\"a,b\", 2), 141, DOFPulse, DOFChimes), Drain\nEnd Sub",
        );
        assert_eq!(found[0].event, Ok(141));
        assert_eq!(found[0].call.effect.as_deref(), Some("DOFChimes"));
    }

    #[test]
    fn one_line_routine() {
        let found = find_calls("Sub Target1_Hit : DOF 112, 2 : End Sub\nDOF 5, 1");
        assert_eq!(found[0].call.routine, "Target1_Hit");
        assert_eq!(found[1].call.routine, "");
    }

    #[test]
    fn keys_are_told_apart() {
        let script = "Sub Table1_KeyDown(ByVal keycode)\nIf keycode = LeftFlipperKey Then\nDOF 101, 1\nEnd If\nIf keycode = RightFlipperKey Then DOF 102, 1\nEnd Sub";
        let keys: Vec<_> = find_calls(script)
            .into_iter()
            .map(|f| f.call.key.unwrap())
            .collect();
        assert_eq!(keys, ["LeftFlipperKey", "RightFlipperKey"]);
    }

    #[test]
    fn calculated_number_is_kept_as_expression() {
        assert_eq!(
            numbers("Sub A(n)\nDOF 200 + n, DOFPulse\nEnd Sub"),
            [Err("200 + n".to_string())]
        );
    }

    #[test]
    fn call_in_a_timer_string() {
        assert_eq!(
            numbers("Sub A\nvpmTimer.AddTimer 500, \"DOF 126, 0 '\"\nEnd Sub"),
            [Ok(126)]
        );
    }

    #[test]
    fn definition_of_dof_is_no_call() {
        assert!(numbers("Sub DOF(DOFevent, State)\nEnd Sub").is_empty());
    }

    #[test]
    fn parentheses_around_all_or_one_argument() {
        assert_eq!(numbers("DOF (101, 1)\nDOF (102), 1"), [Ok(101), Ok(102)]);
    }

    #[test]
    fn helper_of_a_sound_library() {
        let found = find_calls(
            "Sub SolLFlipper(Enabled)\nRandomSoundFlipperLeftDOF LeftFlipper, 101, DOFOn\nEnd Sub",
        );
        assert_eq!(found[0].event, Ok(101));
        assert_eq!(found[0].state, State::On);
    }

    #[test]
    fn part_in_the_same_statement() {
        let found = find_calls(
            "Sub A\nPlaySoundAt SoundFXDOF(\"Drain\", 123, DOFPulse, DOFContactors), BallRelease : Kicker1.Kick 1, 2\nEnd Sub",
        );
        let has = |n: &str| found[0].mentions.iter().any(|m| m == n);
        assert!(has("BallRelease"));
        assert!(!has("Drain"));
        assert!(!has("Kicker1"));
    }

    #[test]
    fn named_number() {
        assert_eq!(
            numbers("Const DOFgreen = 148\nSub A\nDOF DOFgreen, DOFOn\nEnd Sub"),
            [Ok(148)]
        );
    }

    #[test]
    fn text_in_a_message_is_no_call() {
        assert!(numbers("MsgBox \"see the DOF section of the manual, page 2\"").is_empty());
    }

    #[test]
    fn list_of_the_author() {
        let mut script =
            String::from("'115 -- Multiball\n'140 - Credits 'Start Button\n'141 - unused\n");
        for n in 101..108 {
            script += &format!("'{n} - Event {n}\n");
        }
        let sent: HashSet<u32> = (101..108).collect();
        let listed = listed_events(&script, &sent);
        assert_eq!(listed[&115], "Multiball");
        assert_eq!(listed[&140], "Credits");
        assert!(!listed.contains_key(&141));
        assert!(listed_events("'101 - Left Flipper", &sent).is_empty());
        assert!(listed_events(&script, &HashSet::from([101, 102])).is_empty());
    }

    #[test]
    fn pinmame_table_is_recognized() {
        assert!(uses_pinmame("LoadVPM \"01560000\", \"WPC.VBS\", 3.26"));
        assert!(!uses_pinmame(
            "Sub LoadVPM(VPMver, VBSfile, VBSver)\nEnd Sub"
        ));
        // FlexDMD has a game name too.
        assert!(!uses_pinmame(
            "With FlexDMD\n .GameName = cGameName\nEnd With"
        ));
        assert!(!uses_pinmame(
            "'LoadVPM \"01560000\"\nConst cGameName = \"tna\""
        ));
    }

    #[test]
    fn name_of_the_game() {
        let script = "'cGameName = \"old\"\nConst cGameName = \"bloodmach\"";
        assert_eq!(game_name(script).as_deref(), Some("bloodmach"));
    }
}
