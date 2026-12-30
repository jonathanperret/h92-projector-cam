#!/usr/bin/env python3
"""The owner's page about the camera: who has it, for what, who waits, and what the owner has to do. http://127.0.0.1:8213

    python3 tools/camqueue/page.py          serve it (camqueue.py starts it by itself)
    python3 tools/camqueue/page.py --stop   stop it

It only reads what camqueue.py writes, in which mode USB shows the camera, and who has the slots of ../heavy.py for builds and tests. The page follows by itself, changes of this file included.
"""
import json, os, plistlib, re, signal, subprocess, sys, threading, time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from xml.parsers.expat import ExpatError

import camqueue

sys.path.append(str(Path(__file__).resolve().parent.parent))
import heavy

ME = Path(__file__).resolve()
TURN = camqueue.turn_file()
VERSION = str(ME.stat().st_mtime_ns)
USB = {0x8301: 'Connected: stock firmware, disk mode (1b3f:8301), its card in',
       0x2002: 'Connected: stock firmware, webcam mode (1b3f:2002), no card',
       0x8006: 'Connected: BootROM download mode (1b3f:8006)'}
seen = [0, '']
lock = threading.Lock()


def devices(node):
    yield node
    for child in node.get('IORegistryEntryChildren', []):
        yield from devices(child)


def describe(d):
    """The K27 print camera has the same IDs, but in its normal modes it is a full-speed device (Device Speed 1); this one is high-speed (2)."""
    if d.get('idVendor') == 0x1b3f and (d.get('idProduct') == 0x8006 or d.get('Device Speed') == 2):
        return USB.get(d['idProduct'], '')
    # Every program made with the H92 SDK, the rescue program too: 1209:0001 is for anybody's tests, so the name decides
    name = str(d.get('USB Product Name', ''))
    if (d.get('idVendor'), d.get('idProduct')) == (0x1209, 0x0001) and name.startswith('H92 '):
        return 'Connected: a program of ours, "%s" (1209:0001)' % name
    return ''


def usb():
    with lock:
        if time.time() - seen[0] > 2:
            try:
                tree = subprocess.run(['ioreg', '-a', '-l', '-p', 'IOUSB', '-w0'], capture_output=True, timeout=5).stdout
                seen[1] = next(filter(None, map(describe, devices(plistlib.loads(tree)))), '')
            except (OSError, ValueError, plistlib.InvalidFileException, ExpatError, subprocess.TimeoutExpired):
                seen[1] = ''
            seen[0] = time.time()
        return seen[1]


def read(name, empty):
    try:
        return json.loads(TURN.with_name(name).read_text())
    except (OSError, ValueError):
        return empty


def builds():
    try:
        return heavy.state() | {'load': os.getloadavg()[0], 'cores': os.cpu_count()}
    except (OSError, ValueError):
        return None


def state():
    turn = read(TURN.name, None)
    if turn and turn['until'] < time.time():
        turn = None
    # what the session that has the camera wants shown about its test: a piece of HTML it writes to run/camera-detail.html
    try:
        detail = TURN.with_name('camera-detail.html')
        detail = detail.read_text() if turn and time.time() - detail.stat().st_mtime < 3600 else ''
    except OSError:
        detail = ''
    return {'version': VERSION, 'now': time.time(), 'turn': turn, 'usb': usb(), 'builds': builds(), 'detail': detail} | read('camera-board.json', {'queue': [], 'asks': []})


PAGE = r'''<!DOCTYPE html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>H92 camera</title>
<link rel="icon" href="data:,">
<style>
:root { color-scheme: light dark; --paper: #f6f5f1; --card: #fffefb; --ink: #1d1f22; --soft: #62666d; --line: #d9d7d0; --on: #2b8a4b; --call: #ffcf3f; --call-ink: #221a00 }
@media (prefers-color-scheme: dark) { :root { --paper: #17191c; --card: #1f2226; --ink: #eceae4; --soft: #9a9ea6; --line: #33373d; --on: #5cc481 } }
/* the whole page changes colour when the owner is needed, to be noticed from across the room */
:root.call { color-scheme: light; --paper: #ffcf3f; --card: #ffdd76; --ink: #221a00; --soft: #5c4a00; --line: #22190040; --on: #1c6b38 }
* { box-sizing: border-box; margin: 0 }
body { background: var(--paper); color: var(--ink); font: 14px/1.4 system-ui, sans-serif; padding: 10px 14px 16px; max-width: 1080px; margin: auto; overflow-wrap: anywhere; font-variant-numeric: tabular-nums }
header { display: flex; flex-wrap: wrap; justify-content: space-between; gap: 2px 20px; margin-bottom: 8px; font-size: 13px }
header b { font-weight: 600 }
header b, #usb, h2, .meta { display: flex; align-items: center; gap: 6px }
.i { width: 16px; height: 16px; flex: none; fill: none; stroke: currentColor; stroke-width: 1.8; stroke-linecap: round; stroke-linejoin: round }
.meta .i { width: 13px; height: 13px }
#usb { color: var(--soft) }
#usb.on .i { color: var(--on) }
h1 { font-size: 18px; line-height: 1.25; font-weight: 650; text-wrap: balance }
h2 { font-size: 12.5px; font-weight: 600; color: var(--soft); margin-bottom: 5px }
ol { list-style: none; padding: 0 }
.soft { color: var(--soft); font-size: 12.5px }
.who { font-weight: 600 }
#you, .card { background: var(--card); border: 1px solid var(--line); border-radius: 8px; padding: 9px 13px }
#you { margin-bottom: 10px }
#top { display: flex; align-items: center; gap: 10px }
#badge { display: grid; place-items: center; flex: none; width: 30px; height: 30px; border-radius: 50%; background: var(--paper); color: var(--on) }
#badge .i { width: 18px; height: 18px }
.stopped #badge { color: var(--soft) }
.call #badge { width: 36px; height: 36px; background: var(--call-ink); color: var(--call) }
.call #badge .i { width: 22px; height: 22px }
.call #you { background: #fff3c4; border: 3px solid var(--call-ink); padding: 10px 14px }
.call h1 { font-size: 22px }
.ask { margin-top: 8px }
.ask + .ask { border-top: 1px solid var(--line); padding-top: 8px }
.steps { padding-left: 1.4em; list-style: decimal }
.steps.one { padding: 0; list-style: none }
#asks .steps { font-size: 16px }
#asks .steps li + li { margin-top: 5px }
#asks .steps:not(.one) { padding: 0; list-style: none; counter-reset: step }
#asks .steps:not(.one) li { counter-increment: step; display: flex; gap: 9px }
#asks .steps:not(.one) li::before { content: counter(step); flex: none; width: 22px; height: 22px; border-radius: 50%; background: var(--call-ink); color: #fff3c4; font-size: 13px; font-weight: 600; line-height: 22px; text-align: center }
#asks .soft { margin-top: 6px }
main { display: grid; grid-template-columns: minmax(0, 5fr) minmax(0, 3fr); gap: 10px; align-items: start }
#left { display: grid; gap: 10px }
#turn .who { font-size: 16px }
#turn .soft { margin-top: 2px }
.rows > li + li { border-top: 1px solid var(--line); margin-top: 6px; padding-top: 6px }
.head { display: flex; flex-wrap: wrap; justify-content: space-between; align-items: baseline; gap: 0 12px }
.later { margin-top: 4px; padding: 4px 9px; border-radius: 6px; background: var(--paper) }
.call .later { background: none; border: 1px solid var(--line) }
.job { display: flex; gap: 7px } .job > div { min-width: 0 } .job > .i { margin-top: 1px; color: var(--soft) } .job.run > .i { color: var(--on) }
#bar { height: 4px; margin-top: 4px; border-radius: 3px; background: var(--line); overflow: hidden }
#bar i { display: block; height: 100%; border-radius: 3px; background: var(--on) } #bar.full i { background: #d9822b }
#load { margin-top: 6px; padding-top: 6px; border-top: 1px solid var(--line) }
code { font: 12px/1.4 ui-monospace, monospace }
#more { margin-bottom: 10px }
.stopped main, .stopped #more, .stopped #usb { opacity: .45 }
[hidden] { display: none !important }
@media (max-width: 520px) { main { grid-template-columns: minmax(0, 1fr) } }
</style></head><body>
<svg hidden>
<symbol id="i-camera" viewBox="0 0 24 24"><path d="M4 8h3l1.6-2.5h6.8L17 8h3a1 1 0 0 1 1 1v9a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V9a1 1 0 0 1 1-1z"/><circle cx="12" cy="13" r="3.4"/></symbol>
<symbol id="i-hand" viewBox="0 0 24 24"><path d="M8 12.5V6a1.5 1.5 0 0 1 3 0v5m0-6.5a1.5 1.5 0 0 1 3 0V11m0-5a1.5 1.5 0 0 1 3 0v7m0-3.5a1.5 1.5 0 0 1 3 0V15a6 6 0 0 1-6 6h-1.5a6 6 0 0 1-4.7-2.3L4.3 14.5a1.5 1.5 0 0 1 2.3-1.9L8 14"/></symbol>
<symbol id="i-check" viewBox="0 0 24 24"><path d="M5 12.5l4.5 4.5L19 7.5"/></symbol>
<symbol id="i-pause" viewBox="0 0 24 24"><path d="M9 6v12M15 6v12"/></symbol>
<symbol id="i-plug" viewBox="0 0 24 24"><path d="M9 3v5M15 3v5M6 8h12v3a6 6 0 0 1-12 0zM12 17v4"/></symbol>
<symbol id="i-unplugged" viewBox="0 0 24 24"><path d="M9 3v5M15 3v5M8 8h10v3a6 6 0 0 1-.8 3M14.5 16.5A6 6 0 0 1 6 11V8M12 17v4M3 3l18 18"/></symbol>
<symbol id="i-card" viewBox="0 0 24 24"><path d="M7 3h8l4 4v13a1 1 0 0 1-1 1H7a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1zM10 6.5v3M13 6.5v3"/></symbol>
<symbol id="i-webcam" viewBox="0 0 24 24"><circle cx="12" cy="10" r="7"/><circle cx="12" cy="10" r="2.6"/><path d="M8 21h8M12 17v4"/></symbol>
<symbol id="i-chip" viewBox="0 0 24 24"><rect x="6" y="6" width="12" height="12" rx="1"/><path d="M9 3v3M15 3v3M9 18v3M15 18v3M3 9h3M3 15h3M18 9h3M18 15h3"/></symbol>
<symbol id="i-queue" viewBox="0 0 24 24"><path d="M4 6h.01M4 12h.01M4 18h.01M9 6h11M9 12h11M9 18h11"/></symbol>
<symbol id="i-calendar" viewBox="0 0 24 24"><rect x="4" y="5" width="16" height="16" rx="1.5"/><path d="M4 10h16M8 3v4M16 3v4"/></symbol>
<symbol id="i-clock" viewBox="0 0 24 24"><circle cx="12" cy="12" r="8.5"/><path d="M12 7v5l3.5 2"/></symbol>
<symbol id="i-wait" viewBox="0 0 24 24"><path d="M6 3h12M6 21h12M7 3v3.5L12 12l5-5.5V3M7 21v-3.5L12 12l5 5.5V21"/></symbol>
<symbol id="i-test" viewBox="0 0 24 24"><path d="M9 3h6M10 3v6L4.5 19a1.3 1.3 0 0 0 1.2 2h12.6a1.3 1.3 0 0 0 1.2-2L14 9V3M7.5 15h9"/></symbol>
<symbol id="i-build" viewBox="0 0 24 24"><rect x="3" y="4" width="18" height="16" rx="1.5"/><path d="M7 9l3 3-3 3M13 15h4"/></symbol>
<symbol id="i-run" viewBox="0 0 24 24"><path d="M8 5l11 7-11 7z"/></symbol>
<symbol id="i-free" viewBox="0 0 24 24"><circle cx="12" cy="12" r="7" stroke-dasharray="3 3.3"/></symbol>
</svg>
<header><b><svg class="i" aria-hidden="true"><use href="#i-camera"/></svg>H92 projector camera</b><span id="usb"></span></header>
<div id="you"><div id="top"><span id="badge"></span><div><h1 role="status"></h1><p id="note" class="soft"></p></div></div><div id="asks"></div></div>
<section class="card" id="more" hidden><h2><svg class="i" aria-hidden="true"><use href="#i-test"/></svg>The test in detail</h2><div id="detail"></div></section>
<main>
<div id="left">
<section class="card"><h2><svg class="i" aria-hidden="true"><use href="#i-camera"/></svg>Has the camera</h2><div id="turn"></div></section>
<section class="card" id="waiting"><h2><svg class="i" aria-hidden="true"><use href="#i-queue"/></svg>Next in the queue</h2><ol id="queue" class="rows"></ol></section>
<section class="card" id="others"><h2><svg class="i" aria-hidden="true"><use href="#i-calendar"/></svg>Requests for later</h2><ol id="lasks" class="rows"></ol></section>
</div>
<section class="card" id="heavy"><h2><svg class="i" aria-hidden="true"><use href="#i-build"/></svg>Builds and tests on the Mac</h2><ol id="slots" class="rows"></ol><div id="load" class="soft"><span></span><div id="bar"><i></i></div></div></section>
</main>
<script>
const $ = id => document.getElementById(id), root = document.documentElement, title = document.querySelector('h1');
const el = (tag, text, cls) => { const e = document.createElement(tag); if (text) e.textContent = text; if (cls) e.className = cls; return e };
const icon = name => {
  const e = document.createElementNS('http://www.w3.org/2000/svg', 'svg'), u = document.createElementNS(e.namespaceURI, 'use');
  e.setAttribute('class', 'i'); e.setAttribute('aria-hidden', 'true'); u.setAttribute('href', '#i-' + name); e.append(u); return e;
};
const meta = (name, text) => { const d = el('div', '', 'soft meta'); d.append(icon(name), el('span', text)); return d };
// the tab's icon and the badge beside the title: 'hand' when the owner is needed, 'check' when not, 'pause' when the page has stopped
let badge;
const sign = name => {
  if (name === badge) return;
  badge = name; $('badge').replaceChildren(icon(name));
  const [back, front] = { hand: ['#ffcf3f', '#221a00'], check: ['#2b8a4b', '#fff'], pause: ['#8a8d92', '#fff'] }[name];
  document.querySelector('link[rel=icon]').href = 'data:image/svg+xml,' + encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="-4 -4 32 32"><rect x="-4" y="-4" width="32" height="32" rx="7" fill="${back}"/><g fill="none" stroke="${front}" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round">${$('i-' + name).innerHTML}</g></svg>`);
};
const minutes = s => s < 60 ? 'less than a minute' : Math.round(s / 60) === 1 ? '1 minute' : Math.round(s / 60) + ' minutes';
const clock = t => new Date(t * 1000).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' });
const say = text => { if (title.textContent !== text) title.textContent = text };   // read aloud only when it changes
const note = text => { $('note').textContent = text; $('note').hidden = !text };
const steps = a => { const l = el('ol', '', a.steps.length === 1 ? 'steps one' : 'steps'); l.append(...a.steps.map(t => el('li', t))); return l };
const head = (who, right) => { const d = el('div', '', 'head'); d.append(el('span', who, 'who'), el('span', right, 'soft')); return d };
let version, last, shown = '';
function draw(s) {
  // while a session has the camera, only its own steps are for now; the others' stand with their place in the queue
  const mine = a => !s.turn || a.who === s.turn.who, now = s.asks.filter(mine), later = s.asks.filter(a => !mine(a));
  const queued = new Set(s.queue.map(q => q.who)), others = later.filter(a => !queued.has(a.who));
  document.title = now.length ? '\u25cf Your turn - H92 camera' : 'H92 camera';
  root.className = now.length ? 'call' : '';
  sign(now.length ? 'hand' : 'check');
  say(now.length ? 'Your turn' : 'Nothing for you to do');
  note(!now.length && later.length ? 'Something will be asked of you later, when another session has the camera.' : '');
  $('asks').replaceChildren(...now.map(a => {
    const d = el('div', '', 'ask');
    d.append(steps(a), el('p', `Asked by ${a.who}, ${minutes(s.now - a.since)} ago. Answer in that session.`, 'soft'));
    return d;
  }));
  const mode = !s.usb ? 'unplugged' : s.usb.includes('disk') ? 'card' : s.usb.includes('webcam') ? 'webcam' : s.usb.includes('BootROM') ? 'chip' : 'plug';
  $('usb').replaceChildren(icon(mode), el('span', s.usb || 'Not connected to the Mac'));
  $('usb').className = s.usb ? 'on' : '';
  $('turn').replaceChildren(...(s.turn ? [el('div', s.turn.who, 'who'), el('div', s.turn.what),
    meta('clock', `Until ${clock(s.turn.until)} at the latest, ${minutes(s.turn.until - s.now)} from now`)] : [el('div', 'Nobody: it is free', 'who')]));
  $('waiting').hidden = !s.queue.length;
  $('queue').replaceChildren(...s.queue.map(q => {
    const l = el('li');
    l.append(head(q.who, `needs about ${minutes(q.minutes * 60)}, waiting for ${minutes(s.now - q.since)}`), el('div', q.what));
    for (const a of later.filter(a => a.who === q.who)) {
      const d = el('div', '', 'later'); d.append(meta('hand', 'Will ask you, when it has the camera:'), steps(a)); l.append(d);
    }
    return l;
  }));
  $('others').hidden = !others.length;
  $('lasks').replaceChildren(...others.map(a => { const l = el('li'); l.append(el('div', a.who, 'who'), steps(a)); return l }));
  $('more').hidden = !s.detail;
  if (s.detail !== shown) $('detail').innerHTML = shown = s.detail;
  $('heavy').hidden = !s.builds;
  if (s.builds) {
    const row = (name, cls, ...what) => { const l = el('li'), d = el('div', '', 'job ' + cls), t = el('div'); t.append(...what); d.append(icon(name), t); l.append(d); return l };
    const job = (e, name, cls, how) => row(name, cls, el('div', e.session || e.where, 'who'), ...(e.agent ? [el('div', e.agent)] : []), el('code', e.command), el('div', `${how} ${minutes(s.now - e.since)}`, 'soft'));
    $('slots').replaceChildren(...s.builds.slots.map(e => e ? job(e, 'run', 'run', 'Running for') : row('free', '', el('div', 'Free slot', 'soft'))),
      ...s.builds.waiting.map(e => job(e, 'wait', '', 'Waiting for')));
    const part = s.builds.load / s.builds.cores;
    $('load').firstElementChild.textContent = `Load of the Mac: ${s.builds.load.toFixed(1)}, for ${s.builds.cores} cores`;
    $('bar').className = part > 1 ? 'full' : ''; $('bar').firstElementChild.style.width = Math.min(100, 100 * part) + '%';
  }
}
async function turn() {
  try {
    const s = await (await fetch('state', { cache: 'no-store' })).json();
    if (version && s.version !== version) return location.reload();
    version = s.version;
    const key = JSON.stringify([s.turn, s.queue, s.asks, s.usb, s.detail, s.builds && [s.builds.slots, s.builds.waiting], Math.floor(s.now / 15)]);
    if (key !== last) draw(s);
    last = key;
  } catch {
    last = ''; document.title = 'H92 camera (page stopped)'; root.className = 'stopped'; sign('pause');
    say('This page has stopped following'); note('It comes back by itself when a session next uses the camera.'); $('asks').replaceChildren();
  }
  setTimeout(turn, 1000);
}
turn();
</script></body></html>
'''


class Handler(BaseHTTPRequestHandler):
    def do_GET(self):
        kind, body = {'/': ('text/html; charset=utf-8', lambda: PAGE), '/state': ('application/json', lambda: json.dumps(state())),
                      '/pid': ('text/plain', lambda: f'camqueue {os.getpid()}')}.get(self.path.split('?')[0], (None, None))
        if not kind:
            return self.send_error(404)
        data = body().encode()
        self.send_response(200)
        for k, v in (('Content-Type', kind), ('Content-Length', str(len(data))), ('Cache-Control', 'no-store')):
            self.send_header(k, v)
        self.end_headers()
        self.wfile.write(data)

    def log_message(self, *a):
        pass


def follow():
    """Starts afresh when this file changes, once it compiles; goes on as it is if the file is gone (a removed worktree)."""
    tried = VERSION
    while True:
        time.sleep(1)
        try:
            now = str(ME.stat().st_mtime_ns)
            if now != tried:
                tried = now
                compile(ME.read_text(), str(ME), 'exec')
                os.execv(sys.executable, [sys.executable, str(ME)])
        except (OSError, SyntaxError):
            pass


def main():
    if sys.argv[1:] == ['--stop']:
        from urllib.request import urlopen
        try:
            told = re.fullmatch(r'\w+ (\d+)', urlopen(f'http://127.0.0.1:{camqueue.PORT}/pid', timeout=2).read().decode())
        except OSError:
            sys.exit('not running')
        os.kill(int(told[1]), signal.SIGTERM)
        return
    ThreadingHTTPServer.allow_reuse_address = True
    try:
        server = ThreadingHTTPServer(('127.0.0.1', camqueue.PORT), Handler)
    except OSError as e:
        sys.exit(f'port {camqueue.PORT}: {e}')
    threading.Thread(target=follow, daemon=True).start()
    print(f'http://127.0.0.1:{camqueue.PORT}')
    server.serve_forever()


if __name__ == '__main__':
    main()
