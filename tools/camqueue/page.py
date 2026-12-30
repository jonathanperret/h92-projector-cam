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
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width"><title>H92 camera</title>
<link rel="icon" href="data:,">
<style>
:root { color-scheme: light dark; --paper: #f6f5f1; --ink: #1d1f22; --soft: #62666d; --line: #d9d7d0; --call: #ffcf3f; --call-ink: #221a00; }
@media (prefers-color-scheme: dark) { :root { --paper: #17191c; --ink: #eceae4; --soft: #9a9ea6; --line: #33373d; } }
* { box-sizing: border-box; margin: 0 }
body { background: var(--paper); color: var(--ink); font: 16px/1.5 system-ui, sans-serif; padding: 24px; max-width: 760px; margin: auto; overflow-wrap: anywhere }
body.call { background: var(--call); color: var(--call-ink); --soft: #5c4a00; --line: #22190055; --ink: #221a00; --paper: #ffcf3f }
body.call #you { background: #fff3c4; border: 3px solid var(--call-ink) }
#you { border-radius: 10px; padding: 20px 24px; border: 1px solid var(--line); margin-bottom: 32px }
#you.call { background: var(--call); color: var(--call-ink); border-color: transparent }
h1 { font-size: 26px; line-height: 1.25; font-weight: 650; text-wrap: balance }
.ask { margin-top: 16px } .ask + .ask { border-top: 1px solid #221a0033; padding-top: 16px }
.ask ol { padding-left: 1.4em; font-size: 18px } .ask ol.one { list-style: none; padding: 0 } .ask p { font-size: 14px } #later .ask ol { font-size: 16px } #later .ask { margin-top: 6px; color: var(--soft) }
h2 { font-size: 14px; font-weight: 600; color: var(--soft); margin: 0 0 4px }
section { margin-bottom: 28px } .who { font-weight: 600; font-size: 18px } .soft { color: var(--soft) }
#queue, #slots { padding-left: 1.4em } #queue li, #slots li { margin-top: 6px } #hwait div { margin-top: 6px }
code { font: 14px/1.4 ui-monospace, monospace }
</style></head><body>
<div id="you" role="status"><h1></h1><div id="asks"></div></div>
<section><h2>Using the H92 projector camera</h2><div id="turn"></div></section>
<section id="later"><h2>Later, not now: when these sessions have the camera</h2><div id="lasks"></div></section>
<section id="waiting"><h2>Waiting for it</h2><ol id="queue"></ol></section>
<section><h2>USB</h2><div id="usb"></div></section>
<section id="heavy"><h2>Builds and tests on the Mac</h2><ol id="slots"></ol><div id="hwait"></div><div id="load" class="soft"></div></section>
<section id="more" hidden><h2>The test in detail</h2><div id="detail"></div></section>
<script>
const $ = id => document.getElementById(id);
const el = (tag, text, cls) => { const e = document.createElement(tag); if (text) e.textContent = text; if (cls) e.className = cls; return e };
const minutes = s => s < 60 ? 'less than a minute' : Math.round(s / 60) === 1 ? '1 minute' : Math.round(s / 60) + ' minutes';
const clock = t => new Date(t * 1000).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' });
let version, last, shown = '';
function draw(s) {
  // while a session has the camera, only its own steps are for now
  const mine = a => !s.turn || a.who === s.turn.who, now = s.asks.filter(mine), later = s.asks.filter(a => !mine(a));
  const calls = now.length;
  document.title = calls ? '\u25cf Your turn - H92 camera' : 'H92 camera';
  $('you').className = calls ? 'call' : '';
  document.body.className = calls ? 'call' : '';
  $('you').firstElementChild.textContent = calls ? 'Your turn' : 'Nothing for you to do';
  const asked = a => {
    const d = el('div', '', 'ask'), l = el('ol', '', a.steps.length === 1 ? 'one' : '');
    l.append(...a.steps.map(t => el('li', t)));
    d.append(l, el('p', `Asked by ${a.who}, ${minutes(s.now - a.since)} ago. Answer in that session.`));
    return d;
  };
  $('asks').replaceChildren(...now.map(asked));
  $('later').hidden = !later.length;
  $('lasks').replaceChildren(...later.map(asked));
  $('turn').replaceChildren(...(s.turn ? [el('div', s.turn.who, 'who'), el('div', s.turn.what),
    el('div', `Until ${clock(s.turn.until)} at the latest, ${minutes(s.turn.until - s.now)} from now`, 'soft')] : [el('div', 'Nobody: it is free', 'who')]));
  $('more').hidden = !s.detail;
  if (s.detail !== shown) $('detail').innerHTML = shown = s.detail;
  $('waiting').hidden = !s.queue.length;
  $('queue').replaceChildren(...s.queue.map(q => {
    const l = el('li'); l.append(el('span', q.who, 'who'), el('div', q.what), el('div', `About ${minutes(q.minutes * 60)}`, 'soft')); return l;
  }));
  $('usb').textContent = s.usb || 'Not connected to the Mac';
  $('heavy').hidden = !s.builds;
  if (s.builds) {
    const job = (e, tag, how) => { const d = el(tag); d.append(el('code', e.command), el('div', `${e.where}, ${how} ${minutes(s.now - e.since)}`, 'soft')); return d };
    $('slots').replaceChildren(...s.builds.slots.map(e => e ? job(e, 'li', 'running for') : el('li', 'Free', 'soft')));
    $('hwait').replaceChildren(...s.builds.waiting.map(e => job(e, 'div', 'waiting for')));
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
    last = ''; document.title = 'H92 camera (page stopped)'; $('you').className = '';
    $('you').firstElementChild.textContent = 'This page has stopped following'; $('asks').replaceChildren(el('p', 'It comes back by itself when a session next uses the camera.'));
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
