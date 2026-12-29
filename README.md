# vpx-game-defs

**[Browse the games](https://francisdb.github.io/vpx-game-defs/)**

Machine-readable definitions of virtual pinball tables that do **not** use
PinMAME: original tables, old machines without a ROM, and newer machines with
other software.

For each table, the data describes:

- **Parts**: flippers, bumpers, targets, kickers, switches and more, with their
  place on the playfield
- **Lights**: every insert, lamp and flasher, with its place and color
- **Events**: what the script reports while you play, such as a target that is
  hit or a jackpot, with the part it belongs to

Programs can use it to draw a table, look up a part, or drive lights and
feedback devices.

> **PinMAME-based tables do not belong here.** If a table needs a ROM, its
> switches, lamps and coils are in
> [vpinball/pinmame-game-defs](https://github.com/vpinball/pinmame-game-defs).
> Look them up at [games.visualpinball.org](https://games.visualpinball.org/),
> and contribute there. `extract` refuses such tables.

## The data

| Folder | Contents |
|---|---|
| [`layouts/`](layouts) | the parts and lights of each table |
| [`games/`](games) | the machine and its events |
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
  "status": "draft",
  "placements": [{ "object": "MimaTargetBig", "x": 0.5527, "y": 0.3038 }]
}
```

`x` and `y` go from 0 to 1, from the back left corner of the playfield. The
`binding` is the number the script uses, here for
[DOF](https://github.com/vpinball/libdof). The format is described in
[docs/format.md](docs/format.md).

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
`games/`. All parts, lights included, go to `layouts/`, so that a program can
draw the table. Run it on another version of the same table to add what is new:
labels that are already there stay as they are.

Then improve the labels by hand, and set `status` to `checked` for the events
you have verified on the table.

Limits:

- The table needs a `cGameName` in its script: that name identifies the game.
- Numbers that are calculated while playing are listed under `unresolved`.
- Only the numbers, names and positions are kept, never the script itself.

## Website

`site/build.sh` puts the website in `_site/`; `python3 -m http.server -d _site`
shows it. GitHub publishes it after every change on `main`.

## License

[MIT](LICENSE)
