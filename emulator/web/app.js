const $ = (id) => document.getElementById(id);
const worker = new Worker("worker.js", { type: "module" });
const panels = ["screen", "projection"].map((id) => $(id).getContext("2d"));   // both get the same pictures
let on = false, audio = null, playAt = 0;

// A screen reader says the messages, but not the time that passes
const say = (text, live = "polite") => { $("state").ariaLive = live; $("state").textContent = text; };
// The messages follow the last one, also when their box changes size, unless they have been scrolled back
let follow = true;
const toLast = () => { if (follow) $("log").scrollTop = $("log").scrollHeight; };
$("log").onscroll = ({ target: e }) => { follow = e.scrollTop + e.clientHeight > e.scrollHeight - 20; };
new ResizeObserver(toLast).observe($("log"));

const show = {
  error: (m) => say(m.error),
  on(m) {
    on = m.on;
    $("stage").classList.toggle("off", !on);
    show.lights({ lights: 0 });
    $("power").textContent = on ? "Switch off" : "Switch on";
    if (on) {
      $("log").textContent = "";
      say("Starting…");
    } else {
      say(m.stopped ? "Stopped: see the end of the messages" : "Off");
      for (const p of panels) p.clearRect(0, 0, 320, 240);
    }
  },
  picture(m) {
    const d = new ImageData(new Uint8ClampedArray(m.picture.buffer), 320, 240);
    for (const p of panels) p.putImageData(d, 0, 0);
  },
  lights({ lights }) {
    $("stage").classList.toggle("projecting", (lights & 2) !== 0);
    ["screen", "projection"].forEach((id, i) => {
      const lit = (lights >> i & 1) !== 0;
      $(id).classList.toggle("unlit", !lit);
      $(id + "-state").textContent = lit ? "on" : "off";
    });
    const led = lights >> 2;   // bit 0 blue, bit 1 red
    document.querySelector(".skin").dataset.led = ["dark", "blue", "red", "purple"][led];
    $("led-state").textContent = ["dark", "blue (on)", "red (charging)", "purple (on, charging)"][led];
  },
  log(m) {
    $("log").textContent = ($("log").textContent + m.log.replaceAll("\r", "")).slice(-60000);
    toLast();
  },
  app(m) {
    if (m.failed) {
      $("app").textContent = `${m.app} cannot run: see the end of the messages`;
      return;
    }
    $("app").textContent = m.app ?? "Stock firmware";
    $("stage").classList.toggle("app", m.app !== null);
  },
  seconds: (m) => say(`On for ${m.seconds.toFixed(1)} s · ${Math.round(m.speed * 100)}% of the camera's speed`, "off"),
  sound(m) {
    if (!sounding()) return;   // dropped, so that the sound does not lag later
    const rate = Math.min(Math.max(m.rate, 8000), 96000);   // what every browser takes
    const s = new Int16Array(m.sound.buffer), b = audio.createBuffer(1, s.length, rate), to = b.getChannelData(0);
    for (let i = 0; i < s.length; i++) to[i] = s[i] / 32768;
    const from = audio.createBufferSource();
    from.buffer = b;
    from.connect(audio.destination);
    if (playAt < audio.currentTime) playAt = audio.currentTime + 0.05;
    from.start(playAt);
    playAt += b.duration;
  },
  image(m) {
    if (!m.image.length) return;
    const a = document.createElement("a");
    // The image ends after the part of the card in use, a few MiB; zeros complete its last cluster
    const MIB = 1 << 20, zeros = new Uint8Array(MIB - m.image.length % MIB);
    a.href = URL.createObjectURL(new Blob([m.image, zeros]));
    a.download = "h92-card.img";
    a.click();
    setTimeout(() => URL.revokeObjectURL(a.href), 10000);
  },
};
worker.onmessage = ({ data }) => { for (const k in show) if (k in data) return show[k](data); };
worker.onerror = (e) => say(`Error: ${e.message}`);

const KEYS = { ArrowLeft: 7, ArrowRight: 8, Enter: 1, c: 12, f: 2, 2: 2, p: 9 };
const held = new Set();
function button(code, down) {
  if (held.has(code) === down) return;
  if (down) held.add(code); else held.delete(code);
  document.querySelector(`[data-code="${code}"]`).classList.toggle("down", down);
  worker.postMessage({ button: code, down });
}
for (const b of document.querySelectorAll("[data-code]")) {
  const code = Number(b.dataset.code);
  b.onpointerdown = (e) => { b.setPointerCapture(e.pointerId); button(code, true); };
  b.onpointerup = b.onpointercancel = () => button(code, false);
  b.onkeydown = (e) => { if (e.key === " ") { e.preventDefault(); button(code, true); } };
  b.onkeyup = (e) => { if (e.key === " ") button(code, false); };
}
const keyOf = (e) => KEYS[e.key.length === 1 ? e.key.toLowerCase() : e.key];
addEventListener("keydown", (e) => {
  const code = keyOf(e);
  // The page's own controls keep the keys that work them
  if (!code || e.metaKey || e.ctrlKey || e.altKey || e.target.closest?.("select")) return;
  if (e.key === "Enter" && e.target.closest?.("button:not([data-code]), input, summary")) return;
  e.preventDefault();
  button(code, true);
});
addEventListener("keyup", (e) => { const code = keyOf(e); if (code) button(code, false); });
addEventListener("blur", () => { for (const code of [...held]) button(code, false); });

$("power").onclick = () => worker.postMessage({ power: !on });

// Browsers let a page play sound only after a click or a key press on it.
const sounding = () => $("sound").checked && audio?.state === "running";
function soundChanged() {
  $("sound-wait").hidden = !$("sound").checked || sounding();
  worker.postMessage({ sound: sounding() });
}
function setSound() {
  if ($("sound").checked) {
    if (!audio) {
      audio = new AudioContext();
      audio.onstatechange = soundChanged;
    }
    audio.resume();
  } else audio?.suspend();
  soundChanged();
}
$("sound").onchange = (e) => {
  try { localStorage.setItem("sound", e.target.checked ? "on" : "off"); } catch { /* not remembered */ }
  setSound();
};
for (const type of ["pointerdown", "pointerup", "click", "keydown"]) {
  addEventListener(type, (e) => {
    // The switch itself is left to onchange, or switching off would first play a moment of sound
    if (!$("sound").checked || sounding() || $("sound").parentElement.contains(e.target)) return;
    setSound();
  }, true);
}
try { $("sound").checked = localStorage.getItem("sound") !== "off"; } catch { /* on */ }
setSound();

$("cable").onchange = (e) => worker.postMessage({ cable: Number(e.target.value) });

// The apps of the H92 SDK: apps/list.json and the files that it names, made by emulator/build-apps.py
const apps = new Map(), fetched = new Map();
let asked = 0;             // counts the choices, so that a late file of an old one is dropped
let onCard = new Set();    // the files on the card that the page itself has put in
function appFile(name) {
  if (!fetched.has(name)) {
    const file = fetch(`apps/${name}`).then((r) => {
      if (!r.ok) throw new Error(`${name}: ${r.status}`);
      return r.arrayBuffer();
    });
    file.catch(() => fetched.delete(name));   // the next choice tries again
    fetched.set(name, file);
  }
  return fetched.get(name);
}
// What is said about the choice, and the page's address, which starts the same app again
function chosen(id, text) {
  $("app-list").value = id;
  $("app-about").textContent = text;
  $("app-about").hidden = !text;
  $("app-doom").hidden = !apps.get(id)?.card?.includes("doom1.wad");
  const url = new URL(location);
  if (apps.has(id)) url.searchParams.set("app", id); else url.searchParams.delete("app");
  history.replaceState(null, "", url);
}
async function run(id) {
  const mine = ++asked, app = apps.get(id);
  if (!app) {
    chosen("", "");
    return worker.postMessage({ app: null });
  }
  const needs = app.card?.some((f) => !onCard.has(f)) ? app.card : [];
  chosen(id, app.say);
  $("app").textContent = `Loading ${app.title}…`;
  try {
    const [data, ...files] = await Promise.all([app.file, ...needs].map(appFile));
    if (mine !== asked) return;
    let card;
    if (needs.length) {
      card = files.map((d, i) => ({ name: needs[i].replace(/^.*\.elf$/, (n) => n.toUpperCase()), data: d }));
      onCard = new Set(needs);
      const others = needs.length - 1;
      $("card").textContent = `New card: ${others ? `${others} apps, ` : ""}doom1.wad`;
      $("app-about").textContent += " A new card is in; what was on the one before is lost.";
    }
    worker.postMessage({ app: { name: app.title, data, card } });
  } catch (e) {
    if (mine === asked) $("app").textContent = `${app.title} cannot be loaded (${e.message})`;
  }
}
$("app-list").onchange = (e) => {
  run(e.target.value);
  e.target.blur();   // the arrow keys are the camera's again
};
(async () => {
  const r = await fetch("apps/list.json");
  if (!r.ok) return chosen("", "The H92 SDK’s apps are not here: run emulator/build-apps.py");
  for (const { name, say = "", apps: list } of (await r.json()).groups) {
    const group = document.createElement("optgroup");
    group.label = name;
    for (const app of list) {
      apps.set(app.id, { ...app, say: `${app.say} ${say}`.trim() });
      group.append(new Option(app.title + (app.card ? " (puts in a new card)" : ""), app.id));
    }
    $("app-list").append(group);
  }
  $("app-licences").hidden = false;
  const id = new URLSearchParams(location.search).get("app");
  if (apps.has(id) && !asked) run(id);
})();
$("app-file").onclick = () => $("app-input").click();
$("app-input").onchange = async (e) => {
  const f = e.target.files[0];
  e.target.value = "";
  if (!f) return;
  asked++;
  chosen("own", "");
  try {
    worker.postMessage({ app: { name: f.name, data: await f.arrayBuffer() } });
  } catch { $("app").textContent = `${f.name} cannot be read`; }
};

for (const id of ["card-empty", "card-none"]) $(id).addEventListener("click", () => onCard.clear());
$("card-empty").onclick = () => { $("card").textContent = "Empty card"; worker.postMessage({ card: [] }); };
$("card-none").onclick = () => { $("card").textContent = "No card"; worker.postMessage({ card: null }); };
$("card-save").onclick = () => worker.postMessage({ save: true });
$("card-files").onclick = () => $("files").click();
$("files").onchange = async (e) => {
  const card = await Promise.all([...e.target.files].map(async (f) => ({ name: f.name, data: await f.arrayBuffer() })));
  e.target.value = "";
  if (!card.length) return;
  onCard.clear();
  const [one] = card;
  if (card.length === 1 && /\.img$/i.test(one.name)) {
    $("card").textContent = `Card image ${one.name}`;
    return worker.postMessage({ card: [], image: one.data });
  }
  $("card").textContent = `Card with ${card.map((f) => f.name).join(", ")}`;
  worker.postMessage({ card });
};

// What the emulated sensor sees. Pictures go from here to the worker, and nowhere else.
const MAX_WIDTH = 1280, LIVE_WIDTH = 640, LIVE_EVERY = 66;   // pixels, pixels, milliseconds
const sketch = document.createElement("canvas").getContext("2d", { willReadFrequently: true });
let choice = 0;   // counts the choices, so that a late answer to an old one is dropped
function see(source, width, height, most) {
  const k = Math.min(1, most / width);
  const c = sketch.canvas;
  c.width = Math.max(1, Math.round(width * k));
  c.height = Math.max(1, Math.round(height * k));
  sketch.drawImage(source, 0, 0, c.width, c.height);
  const { data } = sketch.getImageData(0, 0, c.width, c.height);
  worker.postMessage({ scene: { width: c.width, height: c.height, data: data.buffer } }, [data.buffer]);
}
function choose(name) {
  $("scene").textContent = name;
  $("live").srcObject?.getTracks().forEach((t) => t.stop());
  $("live").srcObject = null;
  return ++choice;
}
$("scene-test").onclick = () => { choose("Test picture"); worker.postMessage({ scene: null }); };
$("scene-file").onclick = () => $("picture").click();
$("picture").onchange = async (e) => {
  const f = e.target.files[0];
  e.target.value = "";
  if (!f) return;
  const mine = choose(f.name);
  try {
    const b = await createImageBitmap(f);
    if (mine === choice) see(b, b.width, b.height, MAX_WIDTH);
  } catch { $("scene").textContent = `${f.name} cannot be read as a picture`; }
};
$("scene-live").onclick = async () => {
  const mine = choose("Waiting for this computer’s camera"), video = $("live");
  try {
    const stream = await navigator.mediaDevices.getUserMedia({ video: { width: { ideal: 1280 } }, audio: false });
    if (mine !== choice) return stream.getTracks().forEach((t) => t.stop());
    video.srcObject = stream;
    await video.play();
    if (mine === choice) $("scene").textContent = "This computer’s camera";
  } catch (e) {
    if (mine === choice) choose(`This computer’s camera cannot be used (${e.message ?? e})`);
    return;
  }
  const next = () => {
    if (mine !== choice) return;
    if (video.videoWidth) see(video, video.videoWidth, video.videoHeight, LIVE_WIDTH);
    setTimeout(next, LIVE_EVERY);
  };
  next();
};

if (["127.0.0.1", "localhost"].includes(location.hostname)) {   // serve.py only
  let first = null;
  new EventSource("/__reload").onmessage = ({ data }) => {
    first ??= data;
    if (data !== first) location.reload();
  };
}
