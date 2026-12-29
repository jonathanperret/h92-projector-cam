const $ = (id) => document.getElementById(id);
const worker = new Worker("worker.js", { type: "module" });
const panels = ["screen", "projection"].map((id) => $(id).getContext("2d"));   // both get the same pictures
const RATE = 32000;   // samples per second: 144 MHz / 2 / (0x10000 - 0xF736), timer 4 as the firmware sets it
let on = false, audio = null, playAt = 0;

const say = (text) => { $("state").textContent = text; };
const show = {
  error: (m) => say(m.error),
  on(m) {
    on = m.on;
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
    ["screen", "projection"].forEach((id, i) => {
      const lit = (lights >> i & 1) !== 0;
      $(id).classList.toggle("unlit", !lit);
      $(id + "-state").textContent = lit ? "on" : "off";
    });
  },
  log(m) {
    const e = $("log"), follow = e.scrollTop + e.clientHeight > e.scrollHeight - 20;
    e.textContent = (e.textContent + m.log.replaceAll("\r", "")).slice(-60000);
    if (follow) e.scrollTop = e.scrollHeight;
  },
  seconds: (m) => say(`On for ${m.seconds.toFixed(1)} s · ${Math.round(m.speed * 100)}% of the camera's speed`),
  sound(m) {
    if (!sounding()) return;   // dropped, so that the sound does not lag later
    const s = new Int16Array(m.sound.buffer), b = audio.createBuffer(1, s.length, RATE), to = b.getChannelData(0);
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
    a.href = URL.createObjectURL(new Blob([m.image]));
    a.download = "h92-card.img";
    a.click();
    setTimeout(() => URL.revokeObjectURL(a.href), 10000);
  },
};
worker.onmessage = ({ data }) => { for (const k in show) if (k in data) return show[k](data); };
worker.onerror = (e) => say(`Error: ${e.message}`);

const KEYS = { ArrowLeft: 7, ArrowRight: 8, Enter: 1, c: 12, 2: 2, p: 9 };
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
  // Enter on one of the page's own controls works that control
  if (!code || e.metaKey || e.ctrlKey || e.altKey) return;
  if (e.key === "Enter" && e.target.closest?.("button:not([data-code]), input")) return;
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

$("card-empty").onclick = () => { $("card").textContent = "Empty card"; worker.postMessage({ card: [] }); };
$("card-none").onclick = () => { $("card").textContent = "No card"; worker.postMessage({ card: null }); };
$("card-save").onclick = () => worker.postMessage({ save: true });
$("card-files").onclick = () => $("files").click();
$("files").onchange = async (e) => {
  const card = await Promise.all([...e.target.files].map(async (f) => ({ name: f.name, data: await f.arrayBuffer() })));
  e.target.value = "";
  if (!card.length) return;
  $("card").textContent = `Card with ${card.map((f) => f.name).join(", ")}`;
  worker.postMessage({ card });
};

let first = null;
new EventSource("/__reload").onmessage = ({ data }) => {
  first ??= data;
  if (data !== first) location.reload();
};
