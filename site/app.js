const REPO = 'https://github.com/francisdb/vpx-game-defs';
/** Kinds in the order of the list, with their plural and color. */
const KINDS = {
  flipper: ['Flippers', '#ffffff'], slingshot: ['Slingshots', '#22d3ee'],
  bumper: ['Bumpers', '#ef4444'], target: ['Targets', '#facc15'],
  drop_target: ['Drop targets', '#eab308'], vari_target: ['Vari-targets', '#fb923c'],
  spinner: ['Spinners', '#e879f9'],
  kicker: ['Kickers', '#60a5fa'], plunger: ['Plungers', '#a3a3a3'],
  trigger: ['Triggers', '#86efac'], gate: ['Gates', '#94a3b8'],
  other: ['Other parts', '#a8a29e'],
  cabinet: ['In the cabinet', '#d97706'],
  unplaced: ['Without a place on the map', '#a8a29e'],
  insert: ['Inserts', null],
  light: ['Other lights', null], flasher: ['Flashers', null],
  moment: ['Not on the playfield', null],
};
/** Devices of the cabinet, which have no place on the playfield. */
const CABINET = ['knocker', 'chime', 'bell', 'gear', 'shaker'];
const LIGHTS = ['insert', 'light', 'flasher'];
const main = document.getElementById('main');

/** Makes an element. Text is always set as text, never as HTML. */
function el(tag, attributes = {}, ...children) {
  const node = ['svg', 'g', 'defs', 'radialGradient', 'stop', 'circle', 'rect', 'path'].includes(tag)
    ? document.createElementNS('http://www.w3.org/2000/svg', tag)
    : document.createElement(tag);
  for (const [name, value] of Object.entries(attributes)) {
    if (name.startsWith('on')) node.addEventListener(name.slice(2), value);
    else if (value !== undefined && value !== false) node.setAttribute(name, value);
  }
  node.append(...children.filter(c => c !== undefined && c !== null));
  return node;
}

/**
 * A symbol for each kind, around 0,0 and in its color: a diamond for what moves
 * the ball with a coil, a ring for what senses it, and a bumper is round. The
 * files have the place of a part, not its size or direction, so the symbols do
 * not suggest any.
 */
const SHAPES = {
  flipper: ['path', { d: 'M0 -18L18 0L0 18L-18 0Z' }],
  slingshot: ['path', { d: 'M0 -18L18 0L0 18L-18 0Z' }],
  bumper: ['circle', { r: 31, class: 'ring' }, 'circle', { r: 18 }],
  kicker: ['path', { d: 'M0 -16L16 0L0 16L-16 0Z' }],
  plunger: ['path', { d: 'M0 -16L16 0L0 16L-16 0Z' }],
  target: ['circle', { r: 12, class: 'ring' }],
  drop_target: ['circle', { r: 12, class: 'ring thin' }, 'circle', { r: 5 }],
  vari_target: ['path', { d: 'M-12 12H12M0 12V-12M-7 -5L0 -12L7 -5', class: 'ring thin' }],
  spinner: ['circle', { r: 12, class: 'ring' }],
  trigger: ['circle', { r: 8, class: 'ring thin' }],
  gate: ['circle', { r: 8, class: 'ring thin' }],
  insert: ['rect', { x: -12, y: -12, width: 24, height: 24, rx: 6 }],
  // General illumination and other bulbs light an area, an insert only itself.
  light: ['circle', { r: 36, class: 'glow' }, 'circle', { r: 25, class: 'glow' }, 'circle', { r: 15, class: 'glow' }, 'circle', { r: 5 }],
  flasher: ['circle', { r: 26, class: 'glow' }, 'path', { d: 'M0 -15L4 -4L15 0L4 4L0 15L-4 4L-15 0L-4 -4Z' }],
  other: ['path', { d: 'M-10 0H10M0 -10V10', class: 'ring thin' }],
};
function symbol(kind, attributes = {}) {
  const shape = SHAPES[kind] ?? SHAPES.other, nodes = [];
  for (let i = 0; i < shape.length; i += 2) nodes.push(el(shape[i], shape[i + 1]));
  return el('g', attributes, ...nodes);
}
const icon = (kind, color) => el('svg', { class: 'icon', viewBox: ['bumper', 'light', 'flasher'].includes(kind) ? '-36 -36 72 72' : '-20 -20 40 40', style: `color:${color}`, 'aria-hidden': 'true' }, symbol(kind));

/** When a game last changed, with a clock. */
const changed = day => el('span', { class: 'changed' },
  el('svg', { viewBox: '0 0 16 16', 'aria-hidden': 'true' }, el('circle', { cx: 8, cy: 8, r: 6.5 }), el('path', { d: 'M8 4.2V8L10.6 9.6' })),
  'Updated ', el('time', { datetime: day }, day));

/** Like JSON.stringify, but what fits on a line stays on one line. */
function pretty(value, indent = '') {
  const line = JSON.stringify(value, null, 1).replace(/\n\s*/g, ' ');
  if (value === null || typeof value !== 'object' || indent.length + line.length <= 72) return line;
  const inner = `${indent}  `;
  const [open, close] = Array.isArray(value) ? '[]' : '{}';
  const rows = Array.isArray(value)
    ? value.map(v => inner + pretty(v, inner))
    : Object.entries(value).map(([k, v]) => `${inner}${JSON.stringify(k)}: ${pretty(v, inner)}`);
  return `${open}\n${rows.join(',\n')}\n${indent}${close}`;
}

async function json(path) {
  const response = await fetch(path);
  if (!response.ok) throw new Error(`${path}: ${response.status}`);
  return response.json();
}

const about = m => [
  m.kind === 'original_table' ? 'Original table' : m.manufacturer, m.year,
].filter(Boolean).join(', ');
/** The number of an event, coil, lamp or switch as DOF writes it. */
const NUMBERS = {
  'pinmame.input.switch': ['W', 'Switch', 'Tells the game code that a ball or a button is there. Controller.Switch in the script.'],
  'pinmame.output.solenoid': ['S', 'Solenoid', 'A coil, motor, magnet or flasher that the game code turns on. SolCallback in the script.'],
  'pinmame.output.lamp': ['L', 'Lamp', 'A light that the game code turns on. Controller.Lamp or ChangedLamps in the script.'],
  'dof.event': ['E', 'Event', 'A number chosen by the author of the table, sent to DOF with DOF or SoundFXDOF in the script.'],
};
const number = e => `${NUMBERS[e.binding.group]?.[0] ?? '?'}${e.binding.device}`;
/** An icon that opens what the letters of the numbers in this game mean. */
function legend(items) {
  const used = new Set(items.flatMap(i => i.events.map(e => e.binding.group)));
  const rows = Object.entries(NUMBERS).filter(([group]) => used.has(group));
  if (!rows.length) return null;
  const node = el('details', { class: 'legend', onkeydown: e => { if (e.key === 'Escape') node.open = false; } },
    el('summary', { 'aria-label': 'What the numbers mean', title: 'What the numbers mean' }, 'i'),
    el('div', {}, ...rows.map(([, [letter, name, text]]) => el('p', {}, el('span', { class: 'dof' }, letter), ' ', el('b', {}, name), el('br'), text))));
  document.addEventListener('click', e => { if (!node.contains(e.target)) node.open = false; });
  return node;
}
/** The same game on other websites. */
const links = (m, id) => [
  m.vps_id && ['Spreadsheet', `https://virtualpinballspreadsheet.github.io/?game=${encodeURIComponent(m.vps_id)}`, 'Virtual Pinball Spreadsheet'],
  m.ipdb_id && ['IPDB', `https://www.ipdb.org/machine.cgi?id=${m.ipdb_id}`, 'Internet Pinball Database'],
  ['Game JSON', `games/${id}.json`, 'Machine, part names and events'],
  ['Layout JSON', `layouts/${id}.json`, 'Parts and lights with their place'],
].filter(Boolean).flatMap(([text, href, title]) => [' ', el('a', { href, title }, text)]);
const singular = kind => ({ moment: 'game event', other: 'part', unplaced: 'device' })[kind] ?? kind.replaceAll('_', ' ');

/** Parts to filter the games on: those that not nearly every table has. */
const FACETS = ['drop_target', 'vari_target', 'spinner'];
/** The text of a label on a card, or of a filter when there are more. */
function facetName(kind, count) {
  if (kind.startsWith('dmd')) return `${kind.slice(4).replace('x', '\u00d7')} DMD`.trim();
  if (kind === 'reel') return 'Score reels';
  if (kind === 'segment') return count > 1 ? 'Segment displays' : 'Segment display';
  return count > 1 ? KINDS[kind][0] : KINDS[kind][0].slice(0, -1);
}
const ORDERS = {
  name: ['name', () => 0],
  updated: ['recently updated', (a, b) => (b.updated ?? '').localeCompare(a.updated ?? '')],
  newest: ['newest first', (a, b) => (b.machine.year ?? 0) - (a.machine.year ?? 0)],
  oldest: ['oldest first', (a, b) => (a.machine.year ?? 9999) - (b.machine.year ?? 9999)],
  parts: ['most parts', (a, b) => b.parts - a.parts],
};
/** A row of buttons of which one is chosen. */
function choice(label, options, value, change) {
  const buttons = options.map(([id, text, count]) => el('button', { type: 'button', 'aria-pressed': id === value, onclick: () => {
    buttons.forEach((b, i) => b.setAttribute('aria-pressed', options[i][0] === id));
    change(id);
  } }, text, ' ', el('span', { class: 'dim' }, count)));
  return el('div', { class: 'choice', role: 'group', 'aria-label': label }, ...buttons);
}

async function showGames() {
  const games = await json('index.json');
  const given = new URLSearchParams(location.search);
  let type = ['physical_pinball', 'original_table'].includes(given.get('type')) ? given.get('type') : '';
  // The sizes of the dot-matrix displays, the most common first.
  const tables = kind => games.filter(g => g.kinds[kind]).length;
  const sizes = [...new Set(games.flatMap(g => Object.keys(g.kinds)))].filter(k => k.startsWith('dmd')).sort((a, b) => tables(b) - tables(a));
  const all = [...FACETS, ...sizes, 'segment', 'reel'];
  const wanted = new Set((given.get('with') ?? '').split(',').filter(f => all.includes(f)));
  const search = el('input', { type: 'search', placeholder: 'Search by name, game name, maker or year', 'aria-label': 'Search a table', value: given.get('q') ?? '', oninput: draw });
  const makers = Map.groupBy(games.filter(g => g.machine.manufacturer), g => g.machine.manufacturer);
  const maker = el('select', { 'aria-label': 'Maker', onchange: draw }, el('option', { value: '' }, 'All makers'),
    ...[...makers].sort(([a], [b]) => a.localeCompare(b)).map(([name, list]) => el('option', { value: name }, `${name} (${list.length})`)));
  const order = el('select', { 'aria-label': 'Order', onchange: draw },
    ...Object.entries(ORDERS).map(([id, [text]]) => el('option', { value: id }, `Sort: ${text}`)));
  if (makers.has(given.get('maker'))) maker.value = given.get('maker');
  if (given.get('sort') in ORDERS) order.value = given.get('sort');
  const types = choice('Type of table', [['', 'All', games.length],
    ...[['physical_pinball', 'Real machines'], ['original_table', 'Original tables']].map(([id, text]) => [id, text, games.filter(g => g.machine.kind === id).length])],
    type, id => { type = id; draw(); });
  const facets = all.map(kind => {
    const count = el('span', { class: 'dim' });
    const button = el('button', { type: 'button', onclick: () => {
      if (!wanted.delete(kind)) wanted.add(kind);
      draw();
    } }, kind in KINDS ? icon(kind, KINDS[kind][1]) : null, facetName(kind, 2), count);
    return { kind, button, count };
  });
  const total = el('p', { class: 'dim total', role: 'status' });
  const list = el('ul', { class: 'games' });

  const stat = (count, text, color) => el('div', {}, el('b', { style: `color:${color}` }, count), el('span', { class: 'dim' }, text));
  const cards = new Map(games.map(g => [g, el('li', {}, el('a', { href: `?game=${encodeURIComponent(g.id)}` },
    el('b', { class: 'name', title: g.machine.name }, g.machine.name),
    el('span', { class: 'dim' }, about(g.machine)),
    el('div', { class: 'tags' }, ...all.filter(k => g.kinds[k]).map(k => el('span', {}, facetName(k, g.kinds[k])))),
    el('div', { class: 'stats' }, stat(g.parts, 'parts', 'var(--c-part)'), stat(g.inserts, 'inserts', 'var(--c-insert)'),
      stat(g.lights - g.inserts, 'other lights', 'var(--c-light)'), stat(g.events, 'events', 'var(--c-event)')),
    el('div', { class: 'updated dim' }, g.updated ? changed(g.updated) : null,
      el('code', { title: `Game name: ${g.game_name}` }, g.game_name))))]));

  function draw() {
    const text = search.value.trim().toLowerCase();
    const before = games.filter(g => (!type || g.machine.kind === type) && (!maker.value || g.machine.manufacturer === maker.value)
      && `${g.machine.name} ${g.machine.manufacturer ?? ''} ${g.machine.year ?? ''} ${g.game_name}`.toLowerCase().includes(text));
    const found = before.filter(g => [...wanted].every(k => g.kinds[k])).sort(ORDERS[order.value][1]);
    for (const { kind, button, count } of facets) {
      button.setAttribute('aria-pressed', wanted.has(kind));
      count.textContent = before.filter(g => g.kinds[kind]).length;
    }
    total.textContent = `${found.length} ${found.length === 1 ? 'table' : 'tables'}`;
    list.replaceChildren(...found.map(g => cards.get(g)));
    const state = Object.entries({ q: search.value.trim(), type, maker: maker.value, sort: order.value === 'name' ? '' : order.value, with: [...wanted].join(',') }).filter(([, v]) => v);
    history.replaceState(null, '', location.pathname + (state.length ? `?${new URLSearchParams(state)}` : ''));
  }
  main.replaceChildren(
    el('h1', { class: 'big' }, 'Tables'),
    el('p', { class: 'intro dim' }, 'Machine-readable data about virtual pinball tables: their parts, lights and insert colors, the place of each on the playfield, and what the table reports while you play. Only for tables that do not use PinMAME. If a table runs a ROM in PinMAME, look in the ',
      el('a', { href: 'https://games.visualpinball.org/' }, 'PinMAME Machine Reference'), '.'),
    el('div', { class: 'bar' }, el('div', { class: 'row' }, search, types, maker, order),
      el('div', { class: 'kinds' }, el('span', { class: 'dim' }, 'With'), ...facets.map(f => f.button))),
    total, list,
    el('p', { class: 'dim' }, 'The data is open: ', el('a', { href: `${REPO}#the-data` }, 'JSON files and their format'), '. Is a table missing? ', el('a', { href: `${REPO}#adding-a-game` }, 'Add it'), '.'));
  draw();
}

/** Every device of the table, with what happens there. */
function itemsOf(game, layout) {
  const items = new Map();
  const add = p => {
    const kind = p.kind === 'light' && p.insert ? 'insert' : p.kind in KINDS ? p.kind : 'other';
    items.set(p.name, { name: p.name, kind, place: p, color: p.color, events: [], coils: [] });
  };
  layout.parts.forEach(add);
  for (const p of game.parts ?? []) {
    const item = items.get(p.object);
    if (item) Object.assign(item, { name: p.label, note: p.note, object: p.object }, p.kind in KINDS && { kind: p.kind });
  }
  // The devices of a game with its own code come first: they name the part.
  const devices = [...game.inputs ?? [], ...game.outputs ?? []];
  for (const e of [...devices, ...game.events]) {
    // Parts that only another version of the table has are left out.
    const here = (e.placements ?? []).filter(p => items.has(p.object));
    for (const p of here.length ? here : e.placements ?? []) {
      if (!items.has(p.object)) add({ ...p, name: p.object, kind: 'other' });
      const item = items.get(p.object);
      item.events.push(e);
      if (item.kind === 'other' && e.kind in KINDS) item.kind = e.kind;
    }
  }
  for (const e of game.events.filter(e => !e.placements?.length)) {
    if (!CABINET.includes(e.kind)) {
      items.set(number(e), { name: e.label, kind: 'moment', events: [e], coils: [] });
      continue;
    }
    const kind = e.kind[0].toUpperCase() + e.kind.slice(1);
    // Scripts also use the gear for other motors, so that name says little.
    const name = e.kind === 'gear' || e.label.toLowerCase().includes(e.kind) ? e.label : `${kind}: ${e.label}`;
    items.set(number(e), { name, kind: 'cabinet', events: [e], coils: [] });
  }
  for (const e of devices.filter(e => !e.placements?.length)) {
    items.set(number(e), { name: e.label, kind: e.kind === 'virtual' ? 'moment' : 'unplaced', events: [e], coils: [] });
  }
  for (const coil of game.coils ?? []) {
    for (const object of coil.objects ?? []) items.get(object)?.coils.push(coil);
    if (coil.objects?.length) continue;
    const item = [...items.values()].find(i => i.name === coil.label);
    if (item) item.coils.push(coil);
    else items.set(`coil ${coil.label}`, { name: coil.label, kind: 'cabinet', events: [], coils: [coil] });
  }
  const order = Object.keys(KINDS);
  return [...items.values()].sort((a, b) => order.indexOf(a.kind) - order.indexOf(b.kind)
    || a.name.localeCompare(b.name, 'en', { numeric: true }));
}

/** The displays and score reels of this game, if it has any. */
function displaysOf(game) {
  const all = [...game.displays ?? [], ...game.mechanisms ?? []];
  if (!all.length) return null;
  return el('section', { class: 'sources' },
    el('h2', {}, game.mechanisms?.length ? game.displays?.length ? 'Displays and score reels' : 'Score reels' : 'Displays', el('span', { class: 'dim' }, ` ${all.length}`)),
    el('ul', { class: 'small' }, ...all.map(d => el('li', {}, d.label))));
}

/** What the data of this game was read from. */
function sourcesOf(game, layout) {
  const names = { vpx_table: 'VPX table', manual: 'Manual' };
  return el('section', { id: 'sources', class: 'sources' },
    el('h2', {}, 'Sources', el('span', { class: 'dim' }, ` ${game.sources.length}`)),
    el('ul', {}, ...game.sources.map(s => el('li', {},
      el('div', {}, el('b', {}, names[s.kind] ?? s.kind.replaceAll('_', ' ')),
        s.original_filename && s.original_filename === layout.file ? el('span', { class: 'dof' }, 'Used for the map') : null),
      el('div', {}, s.original_filename ?? s.locator),
      el('div', { class: 'dim' }, [s.revision && `Version ${s.revision}`, s.attribution && `By ${s.attribution}`].filter(Boolean).join('. '))))));
}

async function showGame(id) {
  if (!/^[\p{L}\p{N}._-]+$/u.test(id)) throw new Error('Unknown table');
  const [game, layout, updated] = await Promise.all([json(`games/${id}.json`), json(`layouts/${id}.json`),
    // The page works without the date.
    json('index.json').then(games => games.find(g => g.id === id)?.updated, () => null)]);
  document.title = `${game.machine.name} - VPX game definitions`;
  const W = 1000, H = W * layout.playfield.height / layout.playfield.width;
  const items = itemsOf(game, layout);
  let selected = null;
  /** Stays open while going through the devices. */
  let showJson = false;

  // The map. Lights come first, so that parts are drawn over them.
  const svg = el('svg', { viewBox: `-20 -20 ${W + 40} ${(H + 40).toFixed(0)}`, role: 'img', 'aria-label': `Playfield of ${game.machine.name}` },
    el('defs', {}, el('radialGradient', { id: 'field', cx: '50%', cy: '32%', r: '72%' },
      el('stop', { offset: '0%', class: 'middle' }), el('stop', { offset: '100%', class: 'edge' }))),
    el('rect', { class: 'board', width: W, height: H.toFixed(0), rx: 24 }));
  const layer = i => (LIGHTS.includes(i.kind) ? 0 : 1);
  const placed = items.filter(i => i.place);
  for (const item of [...placed].sort((a, b) => layer(a) - layer(b))) {
    const x = item.place.x * W, y = item.place.y * H;
    item.r = { bumper: 34, trigger: 8, gate: 8, light: 6, flasher: 7 }[item.kind] ?? 14;
    item.node = symbol(item.kind, {
      class: `item ${item.kind}`, transform: `translate(${x.toFixed(1)} ${y.toFixed(1)})`,
      style: `color:${KINDS[item.kind][1] ?? item.color ?? '#a8a29e'}`,
    });
    svg.append(item.node);
  }

  /** The ring around the selected part. */
  const halo = el('circle', { class: 'halo', visibility: 'hidden' });
  svg.append(halo);

  const search = el('input', { type: 'search', placeholder: 'Search a device', 'aria-label': 'Search a device', oninput: () => filter(selected && !matches(selected)) });
  const present = Object.keys(KINDS).filter(k => items.some(i => i.kind === k));
  const count = k => items.filter(i => i.kind === k).length;
  /** The kinds to show; none chosen is everything. */
  const chosen = new Set();
  const kinds = el('div', { class: 'kinds', role: 'group', 'aria-label': 'Kinds to show' },
    ...present.map(k => el('button', { type: 'button', 'aria-pressed': 'false', onclick: e => {
      if (!chosen.delete(k)) chosen.add(k);
      e.currentTarget.setAttribute('aria-pressed', chosen.has(k));
      filter(selected && !matches(selected));
    } }, k in SHAPES ? icon(k, KINDS[k][1] ?? '#fbbf24') : null, KINDS[k][0], el('span', { class: 'dim' }, count(k)))));
  const list = el('div', { class: 'list' });
  const tip = el('div', { class: 'tip', role: 'status', hidden: true });
  const field = el('div', { class: 'field' }, svg, tip);

  const swatch = item => {
    const color = LIGHTS.includes(item.kind) ? item.color : KINDS[item.kind][1];
    return item.place ? icon(item.kind, color ?? '#a8a29e') : el('span', { class: 'icon' });
  };
  const labels = item => [...new Set(item.events.map(e => e.label))];
  /** What happens at a part says more than its name, unless they are the same. */
  const extra = item => {
    if (!item.place) return null;
    const plain = t => t.toLowerCase().replace(/[^a-z0-9]|hit|unhit|timer/g, '');
    const text = labels(item).filter(l => plain(l) !== plain(item.name)).join(', ');
    return text ? el('div', { class: 'dim extra', title: text }, text) : null;
  };

  const dof = item => item.events.map(e => number(e)).join(' ');

  /** Where the script sends an event. */
  function routines(event) {
    const names = [...new Set((event.calls ?? []).map(c => c.routine).filter(Boolean))];
    return names.length ? el('span', { class: 'dim' }, ' from ', ...names.flatMap((n, i) => [i ? ', ' : '', el('code', {}, n)])) : null;
  }

  function details(item) {
    const part = layout.parts.find(p => p === item.place);
    const named = (game.parts ?? []).find(p => p.object === item.object);
    const data = Object.fromEntries(Object.entries({ layout: part, part: named, events: item.events, coils: item.coils })
      .filter(([, v]) => v && v.length !== 0));
    return el('div', { class: 'more' },
      item.note ? el('p', {}, item.note) : null,
      ...item.coils.map(c => el('p', {}, `Coil: ${c.label}`, c.physical ? ', ' : '', c.physical ? el('code', {}, c.physical.part_number) : '')),
      item.object ? el('p', {}, 'Name in the table: ', el('code', {}, item.object)) : null,
      ...item.events.map(e => el('p', {}, el('span', { class: 'dof' }, number(e)), ` ${e.label}`,
        routines(e))),
      el('details', { open: showJson, ontoggle: e => { showJson = e.target.open; } },
        el('summary', {}, 'JSON'), el('pre', {}, pretty(data))),
      item.events.length ? el('p', {}, el('a', { href: `${REPO}/edit/main/games/${id}.json` }, 'Improve this on GitHub')) : null);
  }

  function select(item, scroll) {
    selected = item;
    history.replaceState(null, '', location.pathname + location.search + (item ? `#${encodeURIComponent(item.object ?? item.name)}` : ''));
    draw();
    if (scroll) list.querySelector('.on')?.scrollIntoView({ block: 'nearest' });
  }
  /** Another filter starts without a selected device. */
  function filter(deselect) {
    tip.hidden = true;
    if (deselect) select(null);
    else draw();
  }
  function row(item) {
    const on = item === selected;
    const point = hot => () => item.node?.classList.toggle('hot', hot);
    return el('li', { class: on ? 'on' : '', onpointerenter: point(true), onpointerleave: point(false) },
      el('button', { type: 'button', 'aria-expanded': on, onclick: () => {
        select(on ? null : item);
        item.button?.focus({ preventScroll: true });
      } }, swatch(item), el('span', {}, item.name, extra(item)),
        item.events.length ? el('span', { class: 'dof', title: 'DOF number' }, dof(item)) : null),
      on ? details(item) : null);
  }
  function matches(item) {
    const text = search.value.trim().toLowerCase();
    return (!chosen.size || chosen.has(item.kind))
      && (!text || [item.name, item.object ?? '', item.note ?? '', singular(item.kind), ...item.events.flatMap(e => [e.label, number(e)])].join(' ').toLowerCase().includes(text));
  }
  function draw() {
    const found = items.filter(matches);
    const kept = new Set(found);
    list.replaceChildren(...present.map(k => [k, found.filter(i => i.kind === k)]).filter(([, group]) => group.length).map(([k, group]) => {
      const rows = group.map(item => {
        const li = row(item);
        item.button = li.querySelector('button');
        return li;
      });
      return el('section', {}, el('h2', {}, KINDS[k][0], el('span', { class: 'dim' }, ` ${group.length}`)), el('ul', {}, ...rows));
    }));
    if (!found.length) list.replaceChildren(el('p', { class: 'dim' }, 'Nothing found.'));
    for (const item of placed) {
      item.node.classList.toggle('off', !kept.has(item));
      item.node.classList.toggle('on', item === selected);
      item.node.classList.remove('hot');
    }
    svg.classList.toggle('dimmed', Boolean(selected?.node));
    halo.setAttribute('visibility', selected?.node ? 'visible' : 'hidden');
    if (selected?.node) {
      halo.setAttribute('cx', selected.place.x * W);
      halo.setAttribute('cy', selected.place.y * H);
      halo.setAttribute('r', selected.r + 16);
    }
    if (selected?.node) svg.append(selected.node);
  }

  // Small parts are hard to hit, so the nearest one near the pointer counts.
  function nearest(event, reach) {
    const box = svg.getBoundingClientRect();
    const scale = Math.min(box.width / (W + 40), box.height / (H + 40));
    const x = (event.clientX - box.left - (box.width - W * scale) / 2) / scale;
    const y = (event.clientY - box.top - (box.height - H * scale) / 2) / scale;
    let best = null, least = reach / scale;
    for (const item of placed.filter(matches)) {
      // A small light on a big bumper must stay reachable.
      const distance = Math.hypot(item.place.x * W - x, item.place.y * H - y) - item.r / 2;
      if (distance < least) { least = distance; best = item; }
    }
    return best;
  }
  function explain(item, event) {
    tip.hidden = !item;
    if (!item) return;
    tip.replaceChildren(...[swatch(item), el('b', {}, item.name), el('div', { class: 'dim' }, singular(item.kind)),
      item.note ? el('div', {}, item.note) : null,
      ...item.events.slice(0, 6).map(e => el('div', {}, el('span', { class: 'dof' }, number(e)), ` ${e.label}`))].filter(Boolean));
    const area = field.getBoundingClientRect();
    const left = event.clientX - area.left, top = event.clientY - area.top;
    tip.style.left = `${Math.max(0, Math.min(left + 14, area.width - tip.offsetWidth))}px`;
    tip.style.top = `${top + 18 + tip.offsetHeight > area.height ? Math.max(0, top - tip.offsetHeight - 12) : top + 18}px`;
  }
  svg.addEventListener('pointermove', e => { if (e.pointerType === 'mouse') explain(nearest(e, 8), e); });
  svg.addEventListener('pointerleave', e => { if (e.pointerType === 'mouse') tip.hidden = true; });
  svg.addEventListener('click', e => {
    const item = nearest(e, e.pointerType === 'mouse' ? 8 : 18);
    // On a small screen the list is below the map: do not jump away from it.
    select(item, !matchMedia('(max-width: 760px)').matches);
    explain(item, e);
  });

  const lights = items.filter(i => LIGHTS.includes(i.kind)).length;
  main.replaceChildren(
    el('h1', {}, game.machine.name),
    el('div', { class: 'dim' }, `${about(game.machine)}. ${placed.length - lights} parts and ${lights} lights. Read from the `, el('a', { href: '#sources', onclick: e => { e.preventDefault(); document.getElementById('sources').scrollIntoView(); } }, 'sources'), ', not checked by a person yet.'),
    el('div', { class: 'dim' }, 'Game name: ', el('code', { class: 'gamename', title: 'cGameName in the script' }, game.game_name), updated ? changed(updated) : null),
    el('div', { class: 'links' }, ...links(game.machine, id)),
    el('div', { class: 'game' }, field, el('div', { class: 'side' }, el('div', { class: 'filters' }, search, legend(items)), kinds, list)),
    ...[displaysOf(game), sourcesOf(game, layout)].filter(Boolean));
  const wanted = decodeURIComponent(location.hash.slice(1));
  if (wanted) {
    selected = items.find(i => i.name === wanted || i.object === wanted)
      ?? items.find(i => i.events.some(e => number(e) === wanted || e.label === wanted)) ?? null;
  }
  draw();
  if (selected) list.querySelector('.on')?.scrollIntoView({ block: 'nearest' });
  else if (wanted === 'sources') document.getElementById('sources').scrollIntoView();
}

/** The themes, in the order of the button: its text, and its icon. */
const THEMES = {
  '': ['auto, as the system', '<circle cx="8" cy="8" r="6.3" fill="none" stroke="currentColor" stroke-width="1.4"/><path d="M8 1.7a6.3 6.3 0 0 1 0 12.6z" fill="currentColor"/>'],
  light: ['light', '<circle cx="8" cy="8" r="3.2" fill="currentColor"/><path d="M8 .8v2M8 13.2v2M.8 8h2M13.2 8h2M2.9 2.9l1.4 1.4M11.7 11.7l1.4 1.4M2.9 13.1l1.4-1.4M11.7 4.3l1.4-1.4" stroke="currentColor" stroke-width="1.4" stroke-linecap="round"/>'],
  dark: ['dark', '<path d="M13.8 9.9A6.2 6.2 0 0 1 6.1 2.2a6.2 6.2 0 1 0 7.7 7.7z" fill="currentColor"/>'],
};
const themeButton = document.getElementById('theme');
function setTheme(theme) {
  const names = Object.keys(THEMES);
  const next = names[(names.indexOf(theme) + 1) % names.length];
  document.documentElement.dataset.theme = theme;
  if (theme) localStorage.setItem('theme', theme);
  else localStorage.removeItem('theme');
  const text = `Theme: ${THEMES[theme][0]}. Click for ${THEMES[next][0]}.`;
  themeButton.title = text;
  themeButton.setAttribute('aria-label', text);
  themeButton.innerHTML = `<svg viewBox="0 0 16 16" width="22" height="22" aria-hidden="true">${THEMES[theme][1]}</svg>`;
  themeButton.onclick = () => setTheme(next);
}
const saved = localStorage.getItem('theme') ?? '';
setTheme(saved in THEMES ? saved : '');

const id = new URLSearchParams(location.search).get('game');
(id ? showGame(id) : showGames()).catch(error => main.replaceChildren(
  el('h1', {}, 'This page could not be loaded'), el('p', {}, String(error.message)),
  el('p', {}, el('a', { href: './' }, 'All tables'))));
