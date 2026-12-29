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
| `coils` | the coils that move something: `label`, `part_number`, and the `objects` they move; none for coils in the cabinet |
| `documents` | the manuals and schematics that `parts` and `coils` come from. Only facts are taken over: no scans |
| `events` | everything the table sends, ordered by number |
| `unresolved` | calls with a number that is calculated while playing |
| `sources` | the table files it was read from |

All versions of a table share one file. An event that a version does not send
does no harm.

## Events

| Field | Meaning |
|---|---|
| `label` | what happens, in words a player understands |
| `kind` | what sort of part or moment it is, see below |
| `binding` | `group` is always `dof.event`, `device` is the number: 108 is `E108` in DOF |
| `signal` | `pulse` for a short signal, `hold` when it stays on until the script turns it off |
| `status` | `draft`, or `checked` once a person has verified it |
| `author_text` | the description from the list many authors keep in their script |
| `placements` | the parts it belongs to, and their place |
| `calls` | the routines that send it, with the key, the device the author chose and the comment |

`label`, `kind` and `status` are for people to edit. The tool fills in the rest.

## Kinds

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
insert in the playfield, and has the color of that insert. White can also mean
that the script sets the color while playing. `aspect` is the width of the
playfield divided by its length. Walls and 3D objects are only listed when they
send an event, and triggers only when they do something: many tables use
invisible triggers to mark a position. Shadows are left out.

Bumpers, kickers and flippers have a `radius`, in playfield widths, and flippers
the `tip` they point to at rest. `outlines` has the walls, rubbers and ramps as
simplified lines, to draw the playfield. With several versions of a table, the layout is that of the
version read last. The exact rules are in
[`schema/layout.schema.json`](../schema/layout.schema.json).
