# vpx-game-defs

**[Browse the games](https://francisdb.github.io/vpx-game-defs/)**

Machine-readable definitions of virtual pinball tables that do **not** use
PinMAME: original tables, old machines without a ROM, and newer machines with
other software.

For each table, the data describes:

- **Parts**: flippers, bumpers, targets, kickers, switches and more, with their
  place on the playfield
- **Lights**: every insert, lamp and flasher, with its place and color
- **Displays**: the dot-matrix display, the LED digits and the score reels, with
  their size
- **Events**: what the script reports while you play, such as a target that is
  hit or a jackpot, with the part it belongs to

Programs can use it to draw a table, look up a part, or drive lights and
feedback devices.

> **PinMAME-based tables do not belong here.** If a table runs a ROM in
> PinMAME, its switches, lamps and coils are in
> [vpinball/pinmame-game-defs](https://github.com/vpinball/pinmame-game-defs).
> Look them up at [games.visualpinball.org](https://games.visualpinball.org/),
> and contribute there. `extract` refuses such tables.
> Tables that run a ROM in other software, such as VPMU, are welcome.

## The data

| Folder | Contents |
|---|---|
| [`layouts/`](layouts) | the parts and lights of each table |
| [`games/`](games) | the machine, its displays and events, and the switches, coils and lamps of a game with its own code |
| [`schema/`](schema) | JSON schemas of both |

An insert in a layout:

```json
{ "name": "LightTurbo", "kind": "light", "x": 0.3621, "y": 0.4136, "insert": true, "color": "#00ff00" }
```

An event of a game:

```json
{
  "label": "Mima target",
  "kind": "target",
  "binding": { "group": "dof.event", "device": 109 },
  "signal": "pulse",
  "placements": [{ "object": "MimaTargetBig", "x": 0.5527, "y": 0.3038 }]
}
```

`x` and `y` go from 0 to 1, from the back left corner of the playfield. The
`binding` is the number the script uses, here for
[DOF](https://github.com/vpinball/libdof). The format is described in
[docs/format.md](docs/format.md).

## Compared to pinmame-game-defs

The files follow the format of
[pinmame-game-defs](https://github.com/vpinball/pinmame-game-defs/blob/master/schemas/machine.schema.json)
where it fits, but they do not validate against its schema.

**The same field with the same meaning:** `label`, `binding`, `roles`, `inputs` and `outputs` with their `kind`,
`physical.part_number`, `displays` with their `id`, `label`, `kind`, `width` and `height`, `mechanisms` with their `id`, `label` and `kind`, `x` and `y`, `playfield`, `kind`, `original_filename`,
`revision`, `locator` and `attribution` of a source, and `name`,
`manufacturer`, `year`, `kind` and `ipdb_id` of a machine.

**Added:**

| Field | Reason |
|---|---|
| `game_name` | these tables have no PinMAME driver; this is the name in the script |
| `events`, with the binding group `dof.event` | most have no solenoid, switch or lamp numbers; the script sends its own |
| `signal` of an event | whether it is short or stays on |
| more values for `kind` of an event | an event can be a bumper, a target or a jackpot |
| `object` and `calls` | link an event to its part in the table and its routine in the script |
| `placements` of an input or output | shorter than `spatial`, and with the part in the table |
| `original_table` as `kind` of a machine | tables that never were a real machine |
| `vps_id` | the entry in the Virtual Pinball Spreadsheet |
| `parts` and `coils` | what a manual says about parts that have no number |
| `layouts/`, with `color` and `insert` of a light | all parts and lights, also those without an event |

**Left out:** the `id` and `aliases` of inputs and outputs, drivers, wiring, mechanisms other than score reels, and the provenance of each
value.

## Adding a game

```sh
cargo run --release -- extract "Fast Draw (Gottlieb 1975).vpx"
cargo run --release -- check
```

`vps` adds the ID a game has in the
[Virtual Pinball Spreadsheet](https://virtualpinballspreadsheet.github.io/),
and the IPDB number of a real machine, when name, maker and year have one match:

```sh
curl -O https://virtualpinballspreadsheet.github.io/vps-db/db/vpsdb.json
cargo run --release -- vps vpsdb.json
```

`extract` reads the script and the positions of the parts, and writes a draft to
`games/`. The LED digits and score reels come from the `.directb2s` file next to the table. All parts, lights included, go to `layouts/`, so that a program can
draw the table. Run it on another version of the same table to add what is new:
labels that are already there stay as they are.

Then improve the labels by hand. `check` also wants the standard JSON format, that
of `jq .` with the keys in the order of the schema; `check --fix` rewrites a file
that differs.

Limits:

- The table needs a `cGameName` in its script: that name identifies the game.
- Events with a number that is calculated while playing are left out.
- Only the numbers, names and positions are kept, never the script itself.

## Website

`site/build.sh` puts the website in `_site/`; `python3 -m http.server -d _site`
shows it. GitHub publishes it after every change on `main`.

## License

[MIT](LICENSE)
