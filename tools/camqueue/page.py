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
USB = {0x8301: 'Connected: disk mode (1b3f:8301), its card in',
       0x2002: 'Connected: webcam mode (1b3f:2002), no card',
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
body { background: var(--paper); color: var(--ink); font: 16px/1.5 system-ui, sans-serif; padding: 20px 24px 48px; max-width: 1080px; margin: auto; overflow-wrap: anywhere; font-variant-numeric: tabular-nums }
header { display: flex; flex-wrap: wrap; justify-content: space-between; gap: 4px 24px; margin-bottom: 16px; font-size: 14px }
header b { font-weight: 600 }
#usb { color: var(--soft) }
#usb::before { content: ''; display: inline-block; width: 9px; height: 9px; border-radius: 50%; border: 1.5px solid var(--soft); margin-right: 8px }
#usb.on::before { background: var(--on); border-color: var(--on) }
h1 { font-size: 24px; line-height: 1.25; font-weight: 650; text-wrap: balance }
h2 { font-size: 14px; font-weight: 600; color: var(--soft); margin-bottom: 10px }
ol { list-style: none; padding: 0 }
.soft { color: var(--soft); font-size: 14px }
.who { font-weight: 600 }
#you, .card { background: var(--card); border: 1px solid var(--line); border-radius: 10px; padding: 18px 22px }
#you { margin-bottom: 20px }
.call #you { background: #fff3c4; border: 3px solid var(--call-ink); padding: 22px 26px }
.call h1 { font-size: 32px }
.ask { margin-top: 16px }
.ask + .ask { border-top: 1px solid var(--line); padding-top: 16px }
.steps { padding-left: 1.4em; list-style: decimal }
.steps.one { padding: 0; list-style: none }
#asks .steps { font-size: 20px; line-height: 1.4 }
#asks .steps li + li { margin-top: 8px }
#asks .soft { margin-top: 8px }
main { display: grid; grid-template-columns: minmax(0, 5fr) minmax(0, 3fr); gap: 20px; align-items: start }
#left { display: grid; gap: 20px }
#turn .who { font-size: 22px; line-height: 1.3 }
#turn .soft { margin-top: 8px }
.rows > li + li { border-top: 1px solid var(--line); margin-top: 12px; padding-top: 12px }
.head { display: flex; justify-content: space-between; gap: 16px }
.head .soft { flex: none; line-height: 24px }
.later { margin-top: 8px; padding: 8px 12px; border-radius: 6px; background: var(--paper); font-size: 15px }
.call .later { background: none; border: 1px solid var(--line) }
#load { margin-top: 14px; padding-top: 12px; border-top: 1px solid var(--line) }
code { font: 13px/1.5 ui-monospace, monospace }
#more { margin-bottom: 20px }
.stopped main, .stopped #more, .stopped #usb { opacity: .45 }
[hidden] { display: none !important }
@media (max-width: 760px) { body { padding: 16px 16px 40px } main { grid-template-columns: minmax(0, 1fr) } }
</style></head><body>
<header><b>H92 projector camera</b><span id="usb"></span></header>
<div id="you"><h1 role="status"></h1><p id="note" class="soft"></p><div id="asks"></div></div>
<section class="card" id="more" hidden><h2>The test in detail</h2><div id="detail"></div></section>
<main>
<div id="left">
<section class="card"><h2>Has the camera</h2><div id="turn"></div></section>
<section class="card" id="waiting"><h2>Next in the queue</h2><ol id="queue" class="rows"></ol></section>
<section class="card" id="others"><h2>Requests for later</h2><ol id="lasks" class="rows"></ol></section>
</div>
<section class="card" id="heavy"><h2>Builds and tests on the Mac</h2><ol id="slots" class="rows"></ol><div id="load" class="soft"></div></section>
</main>
<script>
const $ = id => document.getElementById(id), root = document.documentElement, title = document.querySelector('h1');
const el = (tag, text, cls) => { const e = document.createElement(tag); if (text) e.textContent = text; if (cls) e.className = cls; return e };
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
  say(now.length ? 'Your turn' : 'Nothing for you to do');
  note(!now.length && later.length ? 'Something will be asked of you later, when another session has the camera.' : '');
  $('asks').replaceChildren(...now.map(a => {
    const d = el('div', '', 'ask');
    d.append(steps(a), el('p', `Asked by ${a.who}, ${minutes(s.now - a.since)} ago. Answer in that session.`, 'soft'));
    return d;
  }));
  $('usb').textContent = s.usb || 'Not connected to the Mac';
  $('usb').className = s.usb ? 'on' : '';
  $('turn').replaceChildren(...(s.turn ? [el('div', s.turn.who, 'who'), el('div', s.turn.what),
    el('div', `Until ${clock(s.turn.until)} at the latest, ${minutes(s.turn.until - s.now)} from now`, 'soft')] : [el('div', 'Nobody: it is free', 'who')]));
  $('waiting').hidden = !s.queue.length;
  $('queue').replaceChildren(...s.queue.map(q => {
    const l = el('li');
    l.append(head(q.who, `about ${minutes(q.minutes * 60)}`), el('div', q.what), el('div', `Waiting for ${minutes(s.now - q.since)}`, 'soft'));
    for (const a of later.filter(a => a.who === q.who)) {
      const d = el('div', '', 'later'); d.append(el('div', 'Will ask you, when it has the camera:', 'soft'), steps(a)); l.append(d);
    }
    return l;
  }));
  $('others').hidden = !others.length;
  $('lasks').replaceChildren(...others.map(a => { const l = el('li'); l.append(el('div', a.who, 'who'), steps(a)); return l }));
  $('more').hidden = !s.detail;
  if (s.detail !== shown) $('detail').innerHTML = shown = s.detail;
  $('heavy').hidden = !s.builds;
  if (s.builds) {
    const job = (e, how) => { const l = el('li'); l.append(el('code', e.command), el('div', `${e.where}, ${how} ${minutes(s.now - e.since)}`, 'soft')); return l };
    $('slots').replaceChildren(...s.builds.slots.map(e => e ? job(e, 'running for') : el('li', 'Free slot', 'soft')), ...s.builds.waiting.map(e => job(e, 'waiting for')));
    $('load').textContent = `Load of the Mac: ${s.builds.load.toFixed(1)}, for ${s.builds.cores} cores`;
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
    last = ''; document.title = 'H92 camera (page stopped)'; root.className = 'stopped';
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
