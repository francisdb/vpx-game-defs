//! The file format of `games/*.json`. `schema/game.schema.json` is generated
//! from these types.
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub const SCHEMA_VERSION: u32 = 1;

/// Everything a table reports to DOF, by the name DOF looks it up with.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Game {
    pub schema_version: u32,
    /// The name DOF matches on: `cGameName` in the script.
    pub game_name: String,
    pub machine: Machine,
    /// What parts are called and do on the machine, from its manual.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<PartInfo>,
    /// The coils of a real machine that move something: no relays.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub coils: Vec<Coil>,
    /// Where `parts` and `coils` come from.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub documents: Vec<Document>,
    /// What the script sends, ordered by number.
    pub events: Vec<Event>,
    /// Calls whose number is calculated while playing.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unresolved: Vec<Unresolved>,
    /// The table files this was read from.
    pub sources: Vec<Source>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Machine {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub manufacturer: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub year: Option<u16>,
    pub kind: MachineKind,
    /// The ID of the game in the
    /// [Virtual Pinball Spreadsheet](https://virtualpinballspreadsheet.github.io/).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vps_id: Option<String>,
    /// The number of a real machine in the
    /// [Internet Pinball Database](https://www.ipdb.org/).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ipdb_id: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum MachineKind {
    /// Exists as a real machine, but PinMAME does not run it.
    PhysicalPinball,
    /// Only exists as a virtual table.
    OriginalTable,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PartInfo {
    /// The name of the part in the layout.
    pub object: String,
    /// What it is called on the machine.
    pub label: String,
    /// What it is, when the table uses another kind of part for it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<EventKind>,
    /// What it does or scores.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Coil {
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part_number: Option<String>,
    /// The parts it moves, by their name in the layout. Empty for a coil in the
    /// cabinet.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub objects: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Document {
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub publisher: Option<String>,
    /// Its own number, such as `W-1042-143A`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub number: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Event {
    /// What happens on the table, in words a player understands.
    pub label: String,
    pub kind: EventKind,
    pub binding: Binding,
    pub signal: Signal,
    /// `draft` until a person has checked the label and the kind.
    pub status: Status,
    /// How the table author describes it in the script.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author_text: Option<String>,
    /// Where on the playfield it happens.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub placements: Vec<Placement>,
    /// Where the script sends it. Empty when only the author's list has it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub calls: Vec<Call>,
}

/// Same shape as in vpinball/pinmame-game-defs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Binding {
    /// Always `dof.event`.
    pub group: String,
    /// The number: 108 is `E108` in DOF.
    pub device: u32,
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum EventKind {
    Flipper,
    Slingshot,
    Bumper,
    Target,
    DropTarget,
    Spinner,
    Kicker,
    Trigger,
    Gate,
    BallRelease,
    Launch,
    Knocker,
    Chime,
    Bell,
    Gear,
    Shaker,
    Button,
    Lamp,
    Flasher,
    /// A coil or motor that fits none of the others.
    Mechanism,
    /// Something in the game, such as a jackpot.
    Moment,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Signal {
    /// A single short signal.
    Pulse,
    /// Stays on until the script turns it off.
    Hold,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Draft,
    Checked,
}

/// 0,0 is the back left corner of the playfield, 1,1 the front right one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Placement {
    /// Name of the part in the table.
    pub object: String,
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Call {
    pub routine: String,
    /// The key it belongs to, inside a key routine.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    /// The device the table author chose, such as `DOFChimes`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effect: Option<String>,
    /// The author's comment on that line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub comment: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Unresolved {
    pub routine: String,
    pub expression: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Source {
    pub file: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    /// How many different events this file sends.
    pub events: usize,
}

/// All parts of a table with their place, to draw it: `layouts/*.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Layout {
    pub schema_version: u32,
    pub game_name: String,
    /// The table file it was read from.
    pub file: String,
    /// Playfield width divided by its length.
    pub aspect: f64,
    pub parts: Vec<Part>,
    /// The shapes on the playfield, to draw it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub outlines: Vec<Outline>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Outline {
    pub kind: OutlineKind,
    /// `[x, y]` of its corners. The last one connects to the first.
    pub points: Vec<[f64; 2]>,
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum OutlineKind {
    Wall,
    Rubber,
    Ramp,
}

/// A named part. Places are as in [`Placement`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Part {
    pub name: String,
    pub kind: PartKind,
    pub x: f64,
    pub y: f64,
    /// Of a bumper, kicker or flipper, in playfield widths.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub radius: Option<f64>,
    /// `[x, y]` of the end of a flipper at rest.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tip: Option<[f64; 2]>,
    /// Whether a light is under an insert in the playfield.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub insert: bool,
    /// Color of a light, or of the insert above it, as `#rrggbb`. White can
    /// also mean that the script sets the color while playing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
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
    Light,
    Flasher,
    /// A 3D object the ball can hit.
    Primitive,
}
