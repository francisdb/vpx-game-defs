const REPO = 'https://github.com/francisdb/vpx-game-defs';
const COLORS = {
  flipper: '#ffffff', slingshot: '#22d3ee', bumper: '#ef4444', target: '#facc15',
  drop_target: '#facc15', spinner: '#e879f9', kicker: '#60a5fa', trigger: '#86efac',
  gate: '#94a3b8', ball_release: '#60a5fa', launch: '#60a5fa', flasher: '#fb923c',
};
const OTHER = '#22d3ee';
const main = document.getElementById('main');

/** Makes an element. Text is always set as text, never as HTML. */
function el(tag, attributes = {}, ...children) {
  const svg = ['svg', 'circle', 'rect', 'title', 'g'].includes(tag);
  const node = svg
    ? document.createElementNS('http://www.w3.org/2000/svg', tag)
    : document.createElement(tag);
  for (const [name, value] of Object.entries(attributes)) {
    if (name.startsWith('on')) node.addEventListener(name.slice(2), value);
    else if (value !== undefined && value !== false) node.setAttribute(name, value);
  }
  node.append(...children.filter(c => c !== undefined && c !== null));
  return node;
}

async function json(path) {
  const response = await fetch(path);
  if (!response.ok) throw new Error(`${path}: ${response.status}`);
  return response.json();
}

const words = kind => kind.replaceAll('_', ' ');
const about = m => [
  m.kind === 'original_table' ? 'Original table' : m.manufacturer, m.year,
].filter(Boolean).join(', ');

async function showGames() {
  const games = await json('index.json');
  const list = el('ul', { class: 'games' });
  const search = el('input', { type: 'search', placeholder: 'Search a game', 'aria-label': 'Search a game', oninput: draw });
  function draw() {
    const text = search.value.trim().toLowerCase();
    const found = games.filter(g => `${g.machine.name} ${g.machine.manufacturer ?? ''} ${g.machine.year ?? ''} ${g.id}`.toLowerCase().includes(text));
    list.replaceChildren(...found.map(g => el('li', {}, el('a', { href: `?game=${encodeURIComponent(g.id)}` },
      el('span', {}, el('b', {}, g.machine.name), ' ', el('span', { class: 'dim' }, about(g.machine))),
      el('span', { class: 'dim' }, `${g.events} events, ${g.checked ? `${g.checked} checked` : 'draft'}`)))));
    if (!found.length) list.replaceChildren(el('li', { class: 'dim' }, 'No game found.'));
  }
  main.replaceChildren(
    el('h1', {}, 'What tables report to DOF'),
    el('p', {}, 'What each DOF number means, and where on the playfield it happens.'),
    el('p', {}, 'Only for tables that do not use PinMAME. If a table needs a ROM, look in the ',
      el('a', { href: 'https://games.visualpinball.org/' }, 'PinMAME Machine Reference'), ' (',
      el('a', { href: 'https://github.com/vpinball/pinmame-game-defs' }, 'pinmame-game-defs'), ').'),
    search, list,
    el('p', { class: 'dim' }, 'Is a game missing? ', el('a', { href: `${REPO}#adding-a-game` }, 'Add it'), '.'));
  draw();
}

async function showGame(id) {
  if (!/^[\p{L}\p{N}._-]+$/u.test(id)) throw new Error('Unknown game');
  const [game, layout] = await Promise.all([json(`games/${id}.json`), json(`layouts/${id}.json`)]);
  document.title = `${game.machine.name} - VPX game definitions`;
  const W = 1000, H = W / layout.aspect;
  const selected = new Set();
  let place = null;

  const svg = el('svg', { viewBox: `0 0 ${W} ${H.toFixed(0)}`, role: 'group', 'aria-label': 'Playfield' });
  for (const p of layout.parts.filter(p => p.kind === 'light')) {
    const x = p.x * W, y = p.y * H;
    svg.append(p.insert
      ? el('rect', { class: 'light', x: x - 11, y: y - 11, width: 22, height: 22, rx: 6, fill: p.color }, el('title', {}, p.name))
      : el('circle', { class: 'light', cx: x, cy: y, r: 4, fill: '#77705f' }));
  }
  // Events at the same part share one mark.
  const marks = new Map();
  for (const e of game.events) for (const p of e.placements ?? []) {
    if (!marks.has(p.object)) marks.set(p.object, { p, events: [] });
    marks.get(p.object).events.push(e);
  }
  for (const [name, m] of marks) {
    const kind = m.events[0].kind;
    const text = m.events.map(e => `E${e.binding.device} ${e.label}`).join('\n');
    const choose = () => {
      selected.clear();
      m.events.forEach(e => selected.add(e.binding.device));
      place = name; search.value = ''; kinds.value = ''; draw(true);
    };
    m.node = el('circle', {
      class: 'mark', cx: m.p.x * W, cy: m.p.y * H, r: kind === 'bumper' ? 34 : 15,
      fill: COLORS[kind] ?? OTHER, tabindex: 0, role: 'button', 'aria-label': text,
      onclick: choose, onkeydown: k => { if (k.key === 'Enter' || k.key === ' ') { k.preventDefault(); choose(); } },
    }, el('title', {}, text));
    svg.append(m.node);
  }

  const search = el('input', { type: 'search', placeholder: 'Search an event or a number', 'aria-label': 'Search an event', oninput: () => draw() });
  const kinds = el('select', { 'aria-label': 'Kind', onchange: () => draw() }, el('option', { value: '' }, 'All kinds'),
    ...[...new Set(game.events.map(e => e.kind))].sort().map(k => el('option', { value: k }, words(k))));
  const list = el('ul', { class: 'events' });

  function details(e) {
    const calls = [...new Set((e.calls ?? []).map(c => c.key ? `${c.routine}, ${c.key}` : c.routine).filter(Boolean))];
    return el('div', { class: 'more' },
      el('p', {}, e.signal === 'hold' ? 'Stays on until the script turns it off.' : 'A short signal.'),
      e.author_text && e.author_text.toLowerCase() !== e.label.toLowerCase() ? el('p', {}, `The author calls it: ${e.author_text}`) : null,
      e.placements?.length ? el('p', {}, `Parts: ${e.placements.map(p => p.object).join(', ')}`) : el('p', {}, 'No place on the playfield known.'),
      calls.length ? el('p', {}, 'Sent by ', el('code', {}, calls.join('; '))) : null,
      el('p', {}, el('a', { href: `${REPO}/edit/main/games/${id}.json` }, 'Improve this on GitHub')));
  }
  function draw(scroll = false) {
    const text = search.value.trim().toLowerCase();
    const found = game.events.filter(e => (!kinds.value || e.kind === kinds.value)
      && (!text || `e${e.binding.device} ${e.label} ${words(e.kind)}`.toLowerCase().includes(text)));
    list.replaceChildren(...found.map(e => {
      const n = e.binding.device, on = selected.has(n);
      return el('li', { class: on ? 'on' : '', id: `E${n}` },
        el('button', { type: 'button', 'aria-expanded': on, onclick: () => {
          const only = on && selected.size === 1;
          selected.clear(); place = null;
          if (!only) selected.add(n);
          history.replaceState(null, '', only ? location.pathname + location.search : `#E${n}`);
          draw(); document.querySelector(`#E${n} button`)?.focus({ preventScroll: true });
        } }, el('span', { class: 'num' }, `E${n}`), el('span', {}, e.label), el('span', { class: 'dim' }, words(e.kind))),
        on ? details(e) : null);
    }));
    if (!found.length) list.replaceChildren(el('li', { class: 'dim' }, 'No event found.'));
    // Only what matches the filter keeps its color on the playfield.
    const matching = new Set(found);
    svg.classList.toggle('filtered', found.length < game.events.length);
    for (const [name, m] of marks) {
      const match = m.events.find(e => matching.has(e));
      m.node.classList.toggle('off', !match);
      m.node.setAttribute('fill', COLORS[(match ?? m.events[0]).kind] ?? OTHER);
      m.node.classList.toggle('on', place ? name === place : m.events.some(e => selected.has(e.binding.device)));
    }
    if (scroll) list.querySelector('.on')?.scrollIntoView({ block: 'center' });
  }

  const placed = game.events.filter(e => e.placements?.length).length;
  const checked = game.events.filter(e => e.status === 'checked').length;
  const key = [['bumper'], ['target'], ['trigger'], ['kicker'], ['spinner'], ['flasher']]
    .filter(([k]) => game.events.some(e => e.kind === k && e.placements?.length))
    .map(([k]) => el('span', {}, el('i', { style: `background:${COLORS[k]}` }), words(k)));
  if (layout.parts.some(p => p.insert)) key.push(el('span', {}, el('i', { class: 'sq', style: 'background:#a855f7' }), 'insert, in its own color'));
  main.replaceChildren(
    el('h1', {}, game.machine.name),
    el('div', { class: 'dim' }, `${about(game.machine)}. DOF name `, el('code', {}, game.game_name),
      `. ${game.events.length} events, ${placed} with a place, ${checked ? `${checked} checked` : 'none checked by a person yet'}.`),
    el('div', { class: 'game' },
      el('div', { class: 'field' }, svg, el('p', { class: 'key' }, ...key)),
      el('div', {}, el('div', { class: 'filters' }, search, kinds), list)));
  const wanted = Number(/^#E(\d+)$/.exec(location.hash)?.[1]);
  if (wanted) selected.add(wanted);
  draw(Boolean(wanted));
}

const id = new URLSearchParams(location.search).get('game');
(id ? showGame(id) : showGames()).catch(error => main.replaceChildren(
  el('h1', {}, 'This page could not be loaded'), el('p', {}, String(error.message)),
  el('p', {}, el('a', { href: './' }, 'All games'))));
