//! Finds the displays of a table: a dot-matrix display that the script makes
//! with FlexDMD or UltraDMD, and the LED digits and score reels of the backglass
//! file.
use crate::model::{Display, DisplayKind, Mechanism, MechanismKind};
use crate::script::{joined_lines, routine_start, split_comment};
use directb2s::{B2SPlayerNo, B2SScoreType, DirectB2SData, Score};
use regex::Regex;
use std::collections::{BTreeSet, HashSet};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

static FLEX: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?i)CreateObject\(\s*"FlexDMD\.FlexDMD"\s*\)"#).unwrap());
static ULTRA: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?i)CreateObject\(\s*"UltraDMD\.DMDObject"\s*\)"#).unwrap());
/// A screen with options or a QR code, on top of the display of the table.
static NOT_THE_GAME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)option|scorbit").unwrap());
static WIDTH: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^\s*\w*\.Width\s*=\s*(\w+)\s*$").unwrap());
static HEIGHT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^\s*\w*\.Height\s*=\s*(\w+)\s*$").unwrap());
static QUALITY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^\s*(?:const\s+)?\w*HighQuality\w*\s*=\s*(true|false)\b").unwrap()
});
/// FlexDMD can also draw two rows of 16 letters.
static ALPHANUMERIC: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\.RenderMode\s*=\s*(?:FlexDMD_RenderMode_SEG_2x16Alpha|3)\s*$").unwrap()
});

/// All displays of a table, from its script and its backglass.
pub fn displays(script: &str, backglass: &[Score]) -> Vec<Display> {
    let digits = segments(backglass);
    let mut displays = from_script(script);
    // The backglass draws the letters that FlexDMD passes to it.
    if !digits.is_empty() {
        displays.retain(|d| d.kind == DisplayKind::Dmd);
    }
    displays.extend(digits);
    displays
}

fn from_script(script: &str) -> Vec<Display> {
    let lines = joined_lines(script);
    let code: Vec<&str> = lines.iter().map(|l| split_comment(l).0).collect();
    let mut routine = String::new();
    let (mut flex, mut ultra, mut letters) = (false, false, false);
    let mut sizes = BTreeSet::new();
    for (i, line) in code.iter().enumerate() {
        if let Some(name) = routine_start(line) {
            routine = name;
        }
        if NOT_THE_GAME.is_match(&routine) {
            continue;
        }
        ultra |= ULTRA.is_match(line);
        if !FLEX.is_match(line) {
            continue;
        }
        let rest = &code[i..];
        let end = rest.iter().position(|l| routine_end(l));
        let rest = &rest[..end.unwrap_or(rest.len())];
        if rest.iter().any(|l| ALPHANUMERIC.is_match(l)) {
            letters = true;
        } else {
            flex = true;
            sizes.extend(sizes_in(rest, &code));
        }
    }
    if is_off(&["UseFlexDMD", "EnableFlexDMD"], &code) {
        (flex, ultra, letters) = (false, false, false);
    }
    ultra &= !is_off(&["UseUltraDMD"], &code);
    let mut displays = Vec::new();
    if flex || ultra {
        let size = if flex {
            chosen(&sizes, &code)
        } else {
            // UltraDMD has one size.
            Some((128, 32))
        };
        displays.push(Display {
            id: "display.dmd".into(),
            label: match size {
                Some((w, h)) => format!("{w}x{h} dot-matrix display"),
                None => "Dot-matrix display".into(),
            },
            kind: DisplayKind::Dmd,
            width: size.map(|s| s.0),
            height: size.map(|s| s.1),
        });
    }
    if letters {
        displays.extend((1..=2).map(|n| segment(&format!("Segment display {n}"), 16)));
    }
    displays
}

fn routine_end(line: &str) -> bool {
    let line = line.trim().to_lowercase();
    line.starts_with("end sub") || line.starts_with("end function")
}

/// Every width that is followed by a height.
fn sizes_in(routine: &[&str], code: &[&str]) -> Vec<(u32, u32)> {
    let statements: Vec<&str> = routine
        .iter()
        .flat_map(|l| l.split(':'))
        .filter(|s| !s.trim().is_empty())
        .collect();
    statements
        .windows(2)
        .filter_map(|pair| {
            let width = WIDTH.captures(pair[0])?;
            let height = HEIGHT.captures(pair[1])?;
            Some((number(&width[1], code)?, number(&height[1], code)?))
        })
        .collect()
}

/// The values that the script gives to a name, in lower case.
fn values(name: &str, code: &[&str]) -> HashSet<String> {
    static THEN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\bthen\b").unwrap());
    static ASSIGN: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^\s*(?:(?i:const|dim)\s+)?(\w+)\s*=\s*(.*?)\s*$").unwrap());
    code.iter()
        .flat_map(|l| THEN.split(l))
        // Also the second constant of a line, as in "Const W = 128, H = 32".
        .flat_map(|s| s.split([':', ',']))
        .filter_map(|s| ASSIGN.captures(s))
        .filter(|c| c[1].eq_ignore_ascii_case(name))
        .map(|c| c[2].to_lowercase())
        .collect()
}

/// A number, or the value of the constant or variable with that name.
fn number(text: &str, code: &[&str]) -> Option<u32> {
    if let Ok(n) = text.parse() {
        return Some(n);
    }
    let values = values(text, code);
    let value = values.iter().next().filter(|_| values.len() == 1)?;
    value.parse().ok()
}

/// Whether the table has a setting for a display, and it is off.
fn is_off(settings: &[&str], code: &[&str]) -> bool {
    settings.iter().any(|setting| {
        let values = values(setting, code);
        !values.is_empty() && values.iter().all(|v| v == "false" || v == "0")
    })
}

/// The size the table uses as it was published. None when that is not clear.
fn chosen(sizes: &BTreeSet<(u32, u32)>, code: &[&str]) -> Option<(u32, u32)> {
    let (small, large) = (sizes.first()?, sizes.last()?);
    if sizes.len() == 1 {
        return Some(*small);
    }
    let quality: HashSet<bool> = code
        .iter()
        .filter_map(|l| QUALITY.captures(l))
        .map(|c| c[1].eq_ignore_ascii_case("true"))
        .collect();
    match (sizes.len(), quality.len()) {
        (2, 1) => Some(if quality.contains(&true) {
            *large
        } else {
            *small
        }),
        _ => None,
    }
}

fn segment(name: &str, digits: u32) -> Display {
    Display {
        id: format!("display.{}", name.to_lowercase().replace(' ', "-")),
        label: match digits {
            1 => format!("{name}, 1 digit"),
            n => format!("{name}, {n} digits"),
        },
        kind: DisplayKind::Segment,
        width: Some(digits),
        height: None,
    }
}

/// The scores of a backglass that are LED digits, or those that are reels.
fn drawn_as(led: bool, scores: &[Score]) -> Vec<(&Score, u32)> {
    let all: Vec<&Score> = scores
        .iter()
        .filter(|s| s.reel_type.to_uppercase().contains("LED") == led)
        .collect();
    // Some have the same ones on the backglass and on the screen below it.
    let parent = match all.iter().any(|s| s.parent == "Backglass") {
        true => "Backglass",
        false => "DMD",
    };
    let digits = |s: &Score| s.digits.trim().parse().ok().filter(|d| *d > 0);
    all.into_iter()
        .filter(|s| s.parent == parent)
        .filter_map(|s| Some((s, digits(s)?)))
        .collect()
}

/// The score reels of a backglass. It can have each reel of a player apart.
pub fn reels(scores: &[Score]) -> Vec<Mechanism> {
    let mut groups: Vec<(Option<(bool, usize)>, u32)> = Vec::new();
    for (score, digits) in drawn_as(false, scores) {
        let player = score.b2s_player_no.as_ref().map_or(0, player);
        let credits = matches!(score.b2s_score_type, Some(B2SScoreType::Credits_29));
        let group = (credits || player > 0).then_some((credits, player));
        match groups.iter_mut().find(|g| group.is_some() && g.0 == group) {
            Some(known) => known.1 += digits,
            None => groups.push((group, digits)),
        }
    }
    let mut others = 0;
    groups
        .into_iter()
        .map(|(group, digits)| {
            let reels = if digits == 1 { "reel" } else { "reels" };
            let name = match group {
                Some((true, _)) => format!("Credits {reels}"),
                Some((false, player @ 1..=4)) => format!("Player {player} score {reels}"),
                _ => {
                    others += 1;
                    format!("Extra {reels} {others}")
                }
            };
            Mechanism {
                id: format!("mechanism.{}", name.to_lowercase().replace(' ', "-")),
                label: match digits {
                    1 => format!("{name}, 1 digit"),
                    n => format!("{name}, {n} digits"),
                },
                kind: MechanismKind::Reel,
            }
        })
        .collect()
}

fn player(number: &B2SPlayerNo) -> usize {
    match number {
        B2SPlayerNo::NotUsed => 0,
        B2SPlayerNo::Player1 => 1,
        B2SPlayerNo::Player2 => 2,
        B2SPlayerNo::Player3 => 3,
        B2SPlayerNo::Player4 => 4,
        B2SPlayerNo::Player5 => 5,
        B2SPlayerNo::Player6 => 6,
    }
}

/// The LED digits of a backglass.
fn segments(scores: &[Score]) -> Vec<Display> {
    let found: Vec<(Option<String>, u32)> = drawn_as(true, scores)
        .into_iter()
        .map(|(s, digits)| (purpose(s), digits))
        .collect();
    // A number that is used twice says nothing.
    let unique = |name: &String| {
        found
            .iter()
            .filter(|(n, _)| n.as_ref() == Some(name))
            .count()
            == 1
    };
    let mut others = 0;
    found
        .iter()
        .map(|(name, digits)| match name.as_ref().filter(|n| unique(n)) {
            Some(name) => segment(name, *digits),
            None => {
                others += 1;
                segment(&format!("Segment display {others}"), *digits)
            }
        })
        .collect()
}

/// What a display shows. Long ones show text, and authors use players above 4
/// for something else.
fn purpose(score: &Score) -> Option<String> {
    let player = player(score.b2s_player_no.as_ref()?);
    match score.b2s_score_type.as_ref()? {
        B2SScoreType::Credits_29 => Some("Credits".into()),
        B2SScoreType::Scores_01 if (1..=4).contains(&player) => {
            let digits: u32 = score.digits.trim().parse().ok()?;
            (3..=10)
                .contains(&digits)
                .then(|| format!("Player {player} score"))
        }
        _ => None,
    }
}

/// The backglass file of a table: with the same name, or the only one in its
/// folder.
fn backglass_file(table: &Path) -> Option<PathBuf> {
    let same = table.with_extension("directb2s");
    if same.is_file() {
        return Some(same);
    }
    let is_backglass = |p: &PathBuf| {
        p.extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("directb2s"))
    };
    let mut found = std::fs::read_dir(table.parent()?)
        .ok()?
        .filter_map(|e| Some(e.ok()?.path()))
        .filter(is_backglass);
    let only = found.next()?;
    found.next().is_none().then_some(only)
}

/// The scores and credits on the backglass of a table. Empty without one.
pub fn read_backglass(table: &Path) -> io::Result<Vec<Score>> {
    let Some(path) = backglass_file(table) else {
        return Ok(Vec::new());
    };
    let file = io::BufReader::new(std::fs::File::open(&path)?);
    let data: DirectB2SData = directb2s::read(file).map_err(|e| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!("{}: {e}", path.display()),
        )
    })?;
    Ok(data.scores.and_then(|s| s.score).unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    const FLEX: &str = "Sub DMD_Init\nSet FlexDMD = CreateObject(\"FlexDMD.FlexDMD\")\n";

    fn size(script: &str) -> Option<(u32, u32)> {
        let found = displays(script, &[]);
        assert_eq!(found.len(), 1);
        found[0].width.zip(found[0].height)
    }

    fn two_sizes(setting: &str) -> String {
        format!(
            "{setting}\n{FLEX}If FlexDMDHighQuality Then\nFlexDMD.Width = 256\nFlexDMD.Height = 64\nElse\nFlexDMD.Width = 128\nFlexDMD.Height = 32\nEnd If\nEnd Sub"
        )
    }

    #[test]
    fn dot_matrix_size() {
        let plain = format!("{FLEX}With FlexDMD\n.Width = 128\n.Height = 36\nEnd With\nEnd Sub");
        assert_eq!(size(&plain), Some((128, 36)));
        let on = two_sizes("Const FlexDMDHighQuality = True 'False is smaller");
        assert_eq!(size(&on), Some((256, 64)));
        let off = two_sizes("Const FlexDMDHighQuality = False");
        assert_eq!(size(&off), Some((128, 32)));
        assert_eq!(size(&two_sizes("")), None);
        let named = format!(
            "Const DmdWidth = 128, DmdHeight = 16\n{FLEX}.Width = DmdWidth\n.Height = DmdHeight\nEnd Sub"
        );
        assert_eq!(size(&named), Some((128, 16)));
        let ultra = "Set UltraDMD = CreateObject(\"UltraDMD.DMDObject\")";
        assert_eq!(size(ultra), Some((128, 32)));
    }

    #[test]
    fn no_display() {
        assert!(displays("'Set F = CreateObject(\"FlexDMD.FlexDMD\")", &[]).is_empty());
        let options = "Sub Options_Open\nSet O = CreateObject(\"FlexDMD.FlexDMD\")\nEnd Sub";
        assert!(displays(options, &[]).is_empty());
    }

    #[test]
    fn display_that_is_off() {
        let ultra = "Set UltraDMD = CreateObject(\"UltraDMD.DMDObject\")";
        let off = "Const UseUltraDMD = 0 '1 = on\nIf UseUltraDMD = 1 Then Init";
        assert!(displays(&format!("{off}\n{ultra}"), &[]).is_empty());
        let off = "Dim UseFlexDMD : UseFlexDMD = False";
        assert!(displays(&format!("{off}\n{FLEX}"), &[]).is_empty());
        let depends = format!("{off}\nIf Cabinet Then UseFlexDMD = True\n{FLEX}");
        assert_eq!(displays(&depends, &[]).len(), 1);
    }

    #[test]
    fn letters_of_flexdmd() {
        let script = format!("{FLEX}.RenderMode = FlexDMD_RenderMode_SEG_2x16Alpha\nEnd Sub");
        let found = displays(&script, &[]);
        assert_eq!(found.len(), 2);
        assert_eq!(found[1].id, "display.segment-display-2");
        assert_eq!(found[1].width, Some(16));
        assert_eq!(
            displays(&script, &[score("Backglass", "LED", 1, 1, 20)]).len(),
            1
        );
    }

    fn score(parent: &str, reel: &str, kind: u8, player: u8, digits: u32) -> Score {
        let players = [
            B2SPlayerNo::NotUsed,
            B2SPlayerNo::Player1,
            B2SPlayerNo::Player2,
            B2SPlayerNo::Player3,
            B2SPlayerNo::Player4,
            B2SPlayerNo::Player5,
        ];
        let text = String::new;
        Score {
            id: text(),
            parent: parent.into(),
            b2s_start_digit: None,
            b2s_score_type: Some(match kind {
                1 => B2SScoreType::Scores_01,
                2 => B2SScoreType::Credits_29,
                _ => B2SScoreType::NotUsed,
            }),
            b2s_player_no: players.into_iter().nth(player.into()),
            reel_type: reel.into(),
            reel_illu_image_set: None,
            reel_illu_location: None,
            reel_illu_intensity: None,
            reel_illu_b2s_id: None,
            reel_illu_b2s_id_type: None,
            reel_illu_b2s_value: None,
            reel_lit_color: text(),
            reel_dark_color: text(),
            glow: text(),
            thickness: text(),
            shear: text(),
            digits: digits.to_string(),
            spacing: text(),
            display_state: None,
            loc_x: text(),
            loc_y: text(),
            width: text(),
            height: text(),
            sound1: None,
            sound2: None,
            sound3: None,
            sound4: None,
            sound5: None,
            sound6: None,
            sound7: None,
            sound8: None,
            sound9: None,
            sound10: None,
        }
    }

    #[test]
    fn digits_of_the_backglass() {
        let labels = |scores: &[Score]| -> Vec<String> {
            displays("", scores).into_iter().map(|d| d.label).collect()
        };
        let machine = [
            score("Backglass", "Dream7LED8", 1, 1, 6),
            score("Backglass", "Dream7LED8", 1, 5, 1),
            score("Backglass", "Dream7LED8", 2, 0, 1),
            score("Backglass", "EMR_T1_0", 1, 2, 5),
            score("DMD", "Dream7LED8", 1, 1, 6),
        ];
        assert_eq!(
            labels(&machine),
            [
                "Player 1 score, 6 digits",
                "Segment display 1, 1 digit",
                "Credits, 1 digit"
            ]
        );
        let text = [
            score("DMD", "ImportedLED_T1", 1, 1, 16),
            score("DMD", "ImportedLED_T1", 1, 1, 16),
        ];
        assert_eq!(
            labels(&text),
            [
                "Segment display 1, 16 digits",
                "Segment display 2, 16 digits"
            ]
        );
    }

    #[test]
    fn reels_of_the_backglass() {
        let found = reels(&[
            score("Backglass", "EMR_T1_0", 1, 1, 1),
            score("Backglass", "EMR_T1_0", 1, 1, 1),
            score("Backglass", "ImportedEMR_T1", 1, 2, 5),
            score("Backglass", "EMR_CT1_00", 2, 0, 1),
            score("Backglass", "Dream7LED8", 1, 3, 6),
            score("Backglass", "EMR_T1_0", 1, 5, 1),
            score("DMD", "EMR_T1_0", 1, 1, 5),
        ]);
        let labels: Vec<&str> = found.iter().map(|m| m.label.as_str()).collect();
        assert_eq!(
            labels,
            [
                "Player 1 score reels, 2 digits",
                "Player 2 score reels, 5 digits",
                "Credits reel, 1 digit",
                "Extra reel 1, 1 digit",
            ]
        );
        assert_eq!(found[0].id, "mechanism.player-1-score-reels");
    }
}
