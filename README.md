# vpx-game-defs

What pinball tables report to [DOF](https://github.com/vpinball/libdof), for
tables that PinMAME does not run: original tables, old machines without a ROM,
and newer machines with other software.

A table script only sends numbers, such as `DOF 108, DOFPulse`. The files in
[`games/`](games) say what each number means and where on the playfield it
happens:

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

The format is described in [docs/format.md](docs/format.md). What a cabinet does
with an event is not part of this project.

For games that PinMAME runs, see
[pinmame-game-defs](https://github.com/vpinball/pinmame-game-defs).

## Adding a game

```sh
cargo run --release -- extract "Fast Draw (Gottlieb 1975).vpx"
cargo run --release -- check
```

`extract` reads the script and the positions of the parts, and writes a draft to
`games/`. All parts, lights included, go to `layouts/`, so that a program can
draw the table. Run it on another version of the same table to add what is new:
labels that are already there stay as they are.

Then improve the labels by hand, and set `status` to `checked` for the events
you have verified on the table.

Limits:

- The table needs a `cGameName`: that is the name DOF looks for.
- Numbers that are calculated while playing are listed under `unresolved`.
- Only the numbers, names and positions are kept, never the script itself.

## License

[MIT](LICENSE)
