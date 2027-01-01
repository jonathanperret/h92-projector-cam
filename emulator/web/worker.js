// Runs the emulator at the camera's speed, or as fast as this computer can if that is slower.
let h, on = false, shown = 0, lights = 0, sounding = false;
const SLICE = 0.01;        // seconds of the camera
let start = 0, begun = 0;  // wall clock and camera time that belong together
let early = null;          // the app chosen before the emulator was there
let first = 0, passed = 0; // when it was first switched on, and the time that its clock has counted before this start

const give = (bytes) => {
  const p = h.h92_alloc(bytes.length);
  new Uint8Array(h.memory.buffer, p, bytes.length).set(bytes);
  return [p, bytes.length];
};
const get = (what) => {
  const p = h.h92_get(what);
  return new Uint8Array(h.memory.buffer, p, h.h92_len(what)).slice();
};
const log = () => {
  const d = get(1);
  if (d.length) postMessage({ log: new TextDecoder().decode(d) });
};
const pace = () => { start = performance.now() / 1000; begun = h.h92_seconds(); };

// Puts in a new card with these files; not 0 if it cannot
function fill(files) {
  for (const f of files) h.h92_card_file(...give(new TextEncoder().encode(f.name)), ...give(new Uint8Array(f.data)));
  return h.h92_card_new();
}

// How it went on or off
function now(state, more) {
  if (on && !state) passed += h.h92_seconds();
  on = state;
  shown = lights = 0;   // as the page takes them to be
  pace();
  log();
  postMessage({ on, ...more });
  shine();
}
const RED = 8;   // the only light of a camera that is off
function shine() {
  const lit = on ? h.h92_lights() : h.h92_lights() & RED;
  if (lit !== lights) postMessage({ lights: lights = lit });
}
// Its clock catches up with this computer's, also with what it lost by running too slowly
function sleep() {
  const due = Math.max(0, (performance.now() - first) / 1000 - passed);
  passed += due;
  const alarm = h.h92_sleep(due);
  if (alarm) now(true);
  return alarm;
}
function power(state, button = 1) {
  if (!state) return now(false);
  if (on) now(false);
  if (sleep()) return;
  now(h.h92_power_on(button) === 0);
}

const POWER_BUTTON = 9;
const actions = {
  power: (m) => power(m.power),
  button(m) {
    if (!h) return;
    h.h92_button(m.button, m.down ? 1 : 0);
    if (!on && m.down && m.button === POWER_BUTTON) power(true);
  },
  // 0 nothing, 1 a charger, 2 a computer. The cable supplies a camera that is off
  cable({ cable }) {
    if (!h) return;
    h.h92_cable(cable);
    if (cable && !on) power(true, 0);
    shine();
  },
  sound: (m) => { sounding = m.sound; },
  card(m) {
    let failed = 0;
    if (m.image) h.h92_load(3, ...give(new Uint8Array(m.image)));
    else if (m.card) failed = fill(m.card);
    else h.h92_card_none();
    log();
    if (failed) now(false); else power(true);
  },
  // An app (name, data) to run in the place of the stock firmware, or null for the stock firmware. With `card`, a list
  // of files, a new card is put in for it
  app({ app }) {
    if (!h) return void (early = app);
    let failed = h.h92_app(...give(new Uint8Array(app?.data ?? 0)));
    if (!failed && app?.card) failed = fill(app.card);
    if (!failed) power(true);
    log();
    postMessage({ app: app?.name ?? null, failed: failed !== 0 });
  },
  // A picture (width, height, data: RGBA) or null for the test picture
  scene({ scene: s }) {
    h?.h92_scene(...give(s ? new Uint8Array(s.data) : new Uint8Array(1)), s?.width ?? 0, s?.height ?? 0);
    log();
  },
  save() { postMessage({ image: get(3) }); },
};
onmessage = ({ data }) => { for (const k in actions) if (k in data) return actions[k](data); };

// Browsers make a timer that is set again and again wait 4 ms; a message does not, for when there is no time to lose
const again = new MessageChannel();
again.port1.onmessage = () => loop();

let reported = 0, last = 0;
function loop() {
  if (!on) {
    if ((performance.now() - first) / 1000 - passed > 1) sleep();
    return void setTimeout(loop, 50);
  }
  const until = performance.now() + 12;
  let due = performance.now() / 1000 - start;
  if (due - (h.h92_seconds() - begun) > 0.2) { pace(); due = SLICE; }   // too slow: do not try to catch up
  while (h.h92_seconds() - begun < due && performance.now() < until) {
    const end = h.h92_run(SLICE);
    if (end) {
      now(false, { stopped: end === 1 });
      return void setTimeout(loop, 1);
    }
  }
  const n = h.h92_pictures();
  if (n !== shown) {
    shown = n;
    const picture = get(0);
    if (picture.length === 320 * 240 * 4) postMessage({ picture }, [picture.buffer]);
  }
  shine();
  log();
  const sound = get(2);
  if (sounding && sound.length) postMessage({ sound, rate: h.h92_sound_rate() }, [sound.buffer]);
  const t = performance.now();
  if (t - reported > 500) {
    const s = h.h92_seconds();
    postMessage({ seconds: s, speed: Math.max(0, (s - last) / ((t - reported) / 1000)) });
    reported = t;
    last = s;
  }
  if (h.h92_seconds() - begun < due) again.port2.postMessage(0); else setTimeout(loop, 1);
}

async function file(name) {
  const r = await fetch(name);
  if (r.status === 404) return null;
  if (!r.ok) throw new Error(`${name}: ${r.status}`);
  return new Uint8Array(await r.arrayBuffer());
}
try {
  const [wasm, rom, flash, identity] = await Promise.all(
    ["h92.wasm", "dumps/bootrom.bin", "dumps/flash.bin", "dumps/flash-identity.bin"].map(file));
  if (!wasm) throw new Error("web/h92.wasm is missing: run emulator/build-web.sh");
  if (!rom || !flash) throw new Error("dumps/bootrom.bin or dumps/flash.bin is missing");
  h = (await WebAssembly.instantiate(wasm)).instance.exports;
  h.h92_load(0, ...give(rom));
  h.h92_load(1, ...give(flash));
  if (identity) h.h92_load(2, ...give(identity));
  h.h92_card_new();
  // The camera's clock keeps local time, and has no time zone
  h.h92_clock(Date.now() / 1000 - new Date().getTimezoneOffset() * 60);
  first = performance.now();
  if (early) actions.app({ app: early }); else now(h.h92_power_on(1) === 0);
  loop();
} catch (e) {
  postMessage({ error: String(e.message ?? e) });
}
