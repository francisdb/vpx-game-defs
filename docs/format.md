# Format of a game file

One JSON file per game, in `games/`. The file name is the name DOF uses, in
lower case: `bloodmach.json`. The exact rules are in
[`schema/game.schema.json`](../schema/game.schema.json).

| Field | Meaning |
|---|---|
| `schema_version` | version of this format |
| `game_name` | `cGameName` in the script: the name DOF looks for |
| `machine` | name, maker, year, and `kind`: `original_table` or `physical_pinball`. `vps_id` is its ID in the [Virtual Pinball Spreadsheet](https://virtualpinballspreadsheet.github.io/), and `ipdb_id` the number of a real machine in the [Internet Pinball Database](https://www.ipdb.org/) |
| `parts` | what parts are called and do on the machine, from its manual: `object` (the name in the layout), `label`, and optionally `kind` and `note` |
| `coils` | the coils that move something: `label`, `physical.part_number`, and the `objects` they move; none for coils in the cabinet |
| `inputs` and `outputs` | the switches, coils and lamps of a game that runs its own code in other software than PinMAME, such as VPMU |
| `displays` | the displays: `kind` is `dmd`, with `width` and `height` in dots, or `segment`, with `width` in digits. When the table has a setting for the size, it is the default. No size when the script does not make it clear. A display that is off in the settings of the script is left out |
| `mechanisms` | the score reels, with `kind` `reel`, as in pinmame-game-defs: one for the score of each player and one for the credits. The number of digits is in the `label` |
| `events` | everything the table's script sends, ordered by number |
| `sources` | what it was read from: `vpx_table` with `original_filename`, `revision` and `attribution`, or `manual` with `locator` (title and number) and `attribution`. Only facts are taken over from manuals: no scans |

All versions of a table share one file. An event that a version does not send
does no harm.

## Events

| Field | Meaning |
|---|---|
| `label` | what happens, in words a player understands |
| `kind` | what sort of part or moment it is, see below |
| `binding` | `group` is always `dof.event`, `device` is the number: 108 is `E108` in DOF |
| `roles` | what the part is on the machine: `flipper.lower.left`, `flipper.upper.right`, `slingshot.left`, `cabinet.knocker`, `cabinet.chime`, `cabinet.bell` or `cabinet.shaker` |
| `signal` | `pulse` for a short signal, `hold` when it stays on until the script turns it off |
| `placements` | the parts it belongs to, and their place |
| `calls` | the routines that send it, with the key |

`label`, `kind` and `roles` are for people to edit. The tool fills in the rest.

The [README](../README.md#compared-to-pinmame-game-defs) lists what is the same as in
pinmame-game-defs and what is added.

## Inputs and outputs

A table that runs the code of the real machine also has the numbers of that
machine. They are written down as in pinmame-game-defs:

```json
{
  "label": "Right eject saucer",
  "kind": "coil",
  "binding": { "group": "pinmame.output.solenoid", "device": 19 },
  "placements": [{ "object": "K2mystery", "x": 0.947, "y": 0.4377 }]
}
```

| `group` | In | `kind` | In DOF |
|---|---|---|---|
| `pinmame.input.switch` | `inputs` | `switch` | `W19` |
| `pinmame.output.solenoid` | `outputs` | `coil`, `flasher`, `motor`, `magnet`, or `virtual` for a state of the game | `S19` |
| `pinmame.output.lamp` | `outputs` | `lamp`, `flasher` or `gi`; a lamp with several colors has one number per color | `L19` |

`placements` is left out for a device in the cabinet, or when the table does not
tell where it is. `extract` does not fill in these lists.

## Kinds

These are the kinds of an event.


- **Parts**: `flipper`, `slingshot`, `bumper`, `target`, `drop_target`,
  `spinner`, `kicker`, `trigger`, `gate`, `ball_release`, `launch`, `mechanism`
- **Sound makers in the cabinet**: `knocker`, `chime`, `bell`, `gear`, `shaker`
- **Lights**: `lamp`, `flasher`, `button`
- **Something in the game**: `moment`, such as a jackpot

## Places

`x` goes from 0 (left) to 1 (right), `y` from 0 (back) to 1 (front), as in
pinmame-game-defs.

A place comes from the first of these that is known: the part the routine
belongs to (`Bumper1_Hit`), a part named in the call, the flipper of the key, or
the one or two lights the routine switches.

## Layouts

`layouts/` has one file per game with the parts of the table and their places:
bumpers, flippers, targets, kickers, spinners, gates, triggers, lights and
flashers. Lights and flashers have a `color`. A light with `insert` is under an
insert in the playfield, and has the color of that insert. The general lighting
and the lights in bumpers are no inserts. White can also mean
that the script sets the color while playing. `playfield` is
the size of the playfield. Walls and 3D objects are only listed when they
send an event or are a target, and triggers only when they do something: many tables use
invisible triggers to mark a position. Shadows and flashers that only show an
image, such as the letters of a high score, are left out. With several versions of a table, the layout is that of the
version read last. The exact rules are in
[`schema/layout.schema.json`](../schema/layout.schema.json).
