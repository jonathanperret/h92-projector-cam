// Keeps the picture sharp: where it costs little size, the camera is drawn at a width that gives each of the screen's
// pixels the same whole number of the monitor's; elsewhere the browser smooths the picture.
const skin = document.querySelector(".skin");
const SCREEN = 404 / 1040;   // part of the drawing's width
function fit() {
  const room = skin.parentElement.clientWidth, dots = devicePixelRatio / 320;
  const times = Math.floor(room * SCREEN * dots + 0.01), width = times / dots / SCREEN;
  const whole = times > 0 && width > room * 0.85;
  skin.classList.toggle("whole", whole);
  skin.style.width = whole ? `${width}px` : "";
}
new ResizeObserver(fit).observe(skin.parentElement);
addEventListener("resize", fit);   // the zoom changes devicePixelRatio
skin.addEventListener("contextmenu", (e) => e.preventDefault());   // a long touch holds the button
