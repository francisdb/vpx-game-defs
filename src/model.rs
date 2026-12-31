//! The file format of `games/*.json`. `schema/game.schema.json` is generated
//! from these types.
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub const SCHEMA_VERSION: u32 = 2;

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
    /// The switches of a game that runs its own code, ordered by number.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub inputs: Vec<Input>,
    /// The coils and lamps of a game that runs its own code, ordered by group
    /// and number.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub outputs: Vec<Output>,
    /// The dot-matrix and segment displays. Score reels are mechanisms.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub displays: Vec<Display>,
    /// The score reels.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mechanisms: Vec<Mechanism>,
    /// What the script sends, ordered by number.
    pub events: Vec<Event>,
    /// The table files and manuals this was read from.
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
    pub physical: Option<Physical>,
    /// The parts it moves, by their name in the layout. Empty for a coil in the
    /// cabinet.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub objects: Vec<String>,
}

/// What the game code reads, as in vpinball/pinmame-game-defs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Input {
    pub label: String,
    pub kind: InputKind,
    pub binding: Binding,
    /// Where on the playfield it is.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub placements: Vec<Placement>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum InputKind {
    Switch,
}

/// What the game code controls, as in vpinball/pinmame-game-defs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Output {
    pub label: String,
    pub kind: OutputKind,
    pub binding: Binding,
    /// Where on the playfield it is.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub placements: Vec<Placement>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum OutputKind {
    Coil,
    Flasher,
    /// Also one color of a lamp with several colors.
    Lamp,
    Gi,
    Motor,
    Magnet,
    /// A state of the game, without a device.
    Virtual,
}

/// A mechanism, as in vpinball/pinmame-game-defs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Mechanism {
    /// Such as `mechanism.player-1-score-reels`.
    pub id: String,
    pub label: String,
    pub kind: MechanismKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum MechanismKind {
    /// One or more reels that show a number.
    Reel,
}

/// A display, as in vpinball/pinmame-game-defs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Display {
    /// Such as `display.dmd` or `display.player-1-score`.
    pub id: String,
    pub label: String,
    pub kind: DisplayKind,
    /// In dots, or in digits for a segment display.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    /// In dots.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DisplayKind {
    Segment,
    Dmd,
}

/// Same field as in vpinball/pinmame-game-defs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Physical {
    pub part_number: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Event {
    /// What happens on the table, in words a player understands.
    pub label: String,
    pub kind: EventKind,
    pub binding: Binding,
    /// What the part is on the machine, with the names of
    /// vpinball/pinmame-game-defs, such as `flipper.lower.left`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub roles: Vec<String>,
    pub signal: Signal,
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
    /// `dof.event` for an event, `pinmame.input.switch` for an input, and
    /// `pinmame.output.solenoid` or `pinmame.output.lamp` for an output.
    pub group: String,
    /// The number: event 108 is `E108` in DOF, a solenoid `S`, a lamp `L` and
    /// a switch `W`.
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
    /// The device the table author chose, such as `DOFChimes`. Not in the file.
    #[serde(skip)]
    pub effect: Option<String>,
    /// The author's comment on that line. Not in the file.
    #[serde(skip)]
    pub comment: Option<String>,
    /// The line itself, after the `If` it belongs to. Not in the file.
    #[serde(skip)]
    pub code: String,
}

/// The fields that vpinball/pinmame-game-defs has for a source.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Source {
    pub kind: SourceKind,
    /// The name of a table file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub original_filename: Option<String>,
    /// The version of a table.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revision: Option<String>,
    /// The title and number of a manual or schematic.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub locator: Option<String>,
    /// Who made it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attribution: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SourceKind {
    VpxTable,
    /// Also a schematic.
    Manual,
}

/// All parts of a table with their place, to draw it: `layouts/*.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Layout {
    pub schema_version: u32,
    pub game_name: String,
    /// The table file it was read from.
    pub file: String,
    pub playfield: Playfield,
    pub parts: Vec<Part>,
}

/// The size of the playfield, as in vpinball/pinmame-game-defs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Playfield {
    pub width: f64,
    pub height: f64,
    pub units: Units,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Units {
    Vpx,
}

/// A named part. Places are as in [`Placement`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Part {
    pub name: String,
    pub kind: PartKind,
    pub x: f64,
    pub y: f64,
    /// Whether a light is under an insert in the playfield.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub insert: bool,
    /// Color of a light, or of the insert above it, as `#rrggbb`. White can
    /// also mean that the script sets the color while playing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    /// A target that drops when it is hit. Not in the file.
    #[serde(skip)]
    pub drops: bool,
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
