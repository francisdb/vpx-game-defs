const REPO = 'https://github.com/francisdb/vpx-game-defs';
/** Kinds in the order of the list, with their plural and color. */
const KINDS = {
  flipper: ['Flippers', '#ffffff'], slingshot: ['Slingshots', '#22d3ee'],
  bumper: ['Bumpers', '#ef4444'], target: ['Targets', '#facc15'],
  drop_target: ['Drop targets', '#eab308'], spinner: ['Spinners', '#e879f9'],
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
  const node = ['svg', 'circle', 'rect'].includes(tag)
    ? document.createElementNS('http://www.w3.org/2000/svg', tag)
    : document.createElement(tag);
  for (const [name, value] of Object.entries(attributes)) {
    if (name.startsWith('on')) node.addEventListener(name.slice(2), value);
    else if (value !== undefined && value !== false) node.setAttribute(name, value);
  }
  node.append(...children.filter(c => c !== undefined && c !== null));
  return node;
}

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

async function showGames() {
  const games = await json('index.json');
  const list = el('ul', { class: 'games' });
  const search = el('input', { type: 'search', placeholder: 'Search a table', 'aria-label': 'Search a table', oninput: draw });
  function draw() {
    const text = search.value.trim().toLowerCase();
    const found = games.filter(g => `${g.machine.name} ${g.machine.manufacturer ?? ''} ${g.machine.year ?? ''} ${g.id}`.toLowerCase().includes(text));
    list.replaceChildren(...found.map(g => el('li', {}, el('a', { href: `?game=${encodeURIComponent(g.id)}` },
      el('span', {}, el('b', {}, g.machine.name), ' ', el('span', { class: 'dim' }, about(g.machine))),
      el('span', { class: 'dim' }, `${g.parts} parts, ${g.lights} lights`)))));
    if (!found.length) list.replaceChildren(el('li', { class: 'dim' }, 'No table found.'));
  }
  main.replaceChildren(
    el('h1', {}, 'Pinball table definitions'),
    el('p', {}, 'Machine-readable data about virtual pinball tables: their parts, lights and insert colors, the place of each on the playfield, and what the table reports while you play.'),
    el('p', {}, 'Only for tables that do not use PinMAME. If a table runs a ROM in PinMAME, look in the ',
      el('a', { href: 'https://games.visualpinball.org/' }, 'PinMAME Machine Reference'), '.'),
    search, list,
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
    if (item) Object.assign(item, { name: p.label, note: p.note, object: p.object }, p.kind && { kind: p.kind });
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

async function showGame(id) {
  if (!/^[\p{L}\p{N}._-]+$/u.test(id)) throw new Error('Unknown table');
  const [game, layout] = await Promise.all([json(`games/${id}.json`), json(`layouts/${id}.json`)]);
  document.title = `${game.machine.name} - VPX game definitions`;
  const W = 1000, H = W * layout.playfield.height / layout.playfield.width;
  const items = itemsOf(game, layout);
  let selected = null;
  /** Stays open while going through the devices. */
  let showJson = false;

  // The map. Lights come first, so that parts are drawn over them.
  const svg = el('svg', { viewBox: `0 0 ${W} ${H.toFixed(0)}`, role: 'img', 'aria-label': `Playfield of ${game.machine.name}` });
  const layer = i => (LIGHTS.includes(i.kind) ? 0 : 1);
  const placed = items.filter(i => i.place);
  for (const item of [...placed].sort((a, b) => layer(a) - layer(b))) {
    const x = item.place.x * W, y = item.place.y * H;
    item.r = { bumper: 34, trigger: 8, gate: 8, light: 6, flasher: 7 }[item.kind] ?? 14;
    const fill = KINDS[item.kind][1] ?? item.color ?? '#a8a29e';
    item.node = item.kind === 'insert'
      ? el('rect', { x: x - 12, y: y - 12, width: 24, height: 24, rx: 6, fill })
      : el('circle', { cx: x, cy: y, r: item.r, fill });
    item.node.classList.add('item', item.kind);
    svg.append(item.node);
  }

  const search = el('input', { type: 'search', placeholder: 'Search a device', 'aria-label': 'Search a device', oninput: () => filter(selected && !matches(selected)) });
  const present = Object.keys(KINDS).filter(k => items.some(i => i.kind === k));
  const count = k => items.filter(i => i.kind === k).length;
  const kinds = el('select', { 'aria-label': 'Kind', onchange: () => filter(true) },
    el('option', { value: '' }, 'Everything'),
    el('option', { value: 'lights' }, 'All lights'),
    ...present.map(k => el('option', { value: k }, `${KINDS[k][0]} (${count(k)})`)));
  const list = el('div', { class: 'list' });
  const tip = el('div', { class: 'tip', role: 'status', hidden: true });
  const field = el('div', { class: 'field' }, svg, tip);

  const swatch = item => {
    const color = LIGHTS.includes(item.kind) ? item.color : KINDS[item.kind][1];
    return el('i', { class: `swatch ${item.kind === 'insert' ? 'square' : ''}`, style: color ? `background:${color}` : 'visibility:hidden' });
  };
  const labels = item => [...new Set(item.events.map(e => e.label))];
  /** What happens at a part says more than its name, unless they are the same. */
  const extra = item => {
    if (!item.place) return null;
    const plain = t => t.toLowerCase().replace(/[^a-z0-9]|hit|unhit|timer/g, '');
    const text = labels(item).filter(l => plain(l) !== plain(item.name)).join(', ');
    return text ? el('span', { class: 'dim' }, ` ${text}`) : null;
  };

  const dof = item => item.events.map(e => number(e)).join(' ');

  function details(item) {
    const part = layout.parts.find(p => p === item.place);
    const named = (game.parts ?? []).find(p => p.object === item.object);
    const data = Object.fromEntries(Object.entries({ layout: part, part: named, events: item.events, coils: item.coils })
      .filter(([, v]) => v && v.length !== 0));
    return el('div', { class: 'more' },
      item.note ? el('p', {}, item.note) : null,
      ...item.coils.map(c => el('p', {}, `Coil: ${c.label}`, c.physical ? ', ' : '', c.physical ? el('code', {}, c.physical.part_number) : '')),
      item.object ? el('p', {}, 'Name in the table: ', el('code', {}, item.object)) : null,
      ...item.events.map(e => el('p', {}, el('span', { class: 'dof' }, number(e)), ` ${e.label}`)),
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
    return el('li', { class: on ? 'on' : '' },
      el('button', { type: 'button', 'aria-expanded': on, onclick: () => {
        select(on ? null : item);
        item.button?.focus({ preventScroll: true });
      } }, swatch(item), el('span', {}, item.name, extra(item)),
        item.events.length ? el('span', { class: 'dof', title: 'DOF number' }, dof(item)) : null),
      on ? details(item) : null);
  }
  function matches(item) {
    const text = search.value.trim().toLowerCase(), kind = kinds.value;
    return (!kind || (kind === 'lights' ? LIGHTS.includes(item.kind) : item.kind === kind))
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
    }
    if (selected?.node) svg.append(selected.node);
  }

  // Small parts are hard to hit, so the nearest one near the pointer counts.
  function nearest(event, reach) {
    const box = svg.getBoundingClientRect();
    const scale = Math.min(box.width / W, box.height / H);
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

  const from = game.sources.find(s => s.original_filename === layout.file) ?? {};
  const source = `the table file${from.revision ? `, version ${from.revision}` : ''}${from.attribution ? ` by ${from.attribution}` : ''}`;
  const manuals = game.sources.filter(s => s.kind === 'manual').map(s => `${s.attribution ?? ''} ${s.locator}`.trim());
  const lights = items.filter(i => LIGHTS.includes(i.kind)).length;
  main.replaceChildren(
    el('h1', {}, game.machine.name),
    el('div', { class: 'dim' }, `${about(game.machine)}. ${placed.length - lights} parts and ${lights} lights. Read from ${source}${manuals.length ? ` and ${manuals.join(', ')}` : ''}, not checked by a person yet.`),
    el('div', { class: 'links' }, ...links(game.machine, id)),
    el('div', { class: 'game' }, field, el('div', {}, el('div', { class: 'filters' }, search, kinds, legend(items)), list)));
  const wanted = decodeURIComponent(location.hash.slice(1));
  if (wanted) {
    selected = items.find(i => i.name === wanted || i.object === wanted)
      ?? items.find(i => i.events.some(e => number(e) === wanted)) ?? null;
  }
  draw();
  if (selected) list.querySelector('.on')?.scrollIntoView({ block: 'nearest' });
}

const id = new URLSearchParams(location.search).get('game');
(id ? showGame(id) : showGames()).catch(error => main.replaceChildren(
  el('h1', {}, 'This page could not be loaded'), el('p', {}, String(error.message)),
  el('p', {}, el('a', { href: './' }, 'All tables'))));
