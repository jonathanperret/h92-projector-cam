// A remote control by sound: a pilot tone while it is connected, and a tone for each button for as long as it is held. All are multiples of 375 Hz, so
// that a receiver can measure the noise halfway between them. Runs in shell.html, which exchanges this file when it changes and keeps the audio
const PILOT=18000,NAMES=['left','right','up','down','A','B','C','START'],TONES=[PILOT,...NAMES.map((_,i)=>18375+375*i)]
const KEYS={ArrowLeft:0,ArrowRight:1,ArrowUp:2,ArrowDown:3,KeyZ:4,KeyX:5,KeyC:6,Enter:7}
document.title='Remote control by sound'
document.getElementById('app').innerHTML=`<style>
:root{color-scheme:light dark;--text:light-dark(#1b1b1f,#ececf1);--quiet:light-dark(#62626c,#a0a0ac);--line:light-dark(#c9c9d2,#43434e);--key:light-dark(#f1f1f5,#26262d);--accent:light-dark(#1f66d6,#6da3ff);--on:light-dark(#fff,#10131a);--back:light-dark(#fff,#17171b)}
html,body{margin:0;height:100%;overflow:hidden;overscroll-behavior:none} body{font:16px/1.4 system-ui,sans-serif;color:var(--text);background:var(--back);-webkit-user-select:none;user-select:none;-webkit-touch-callout:none;-webkit-tap-highlight-color:transparent}
#pad{position:fixed;inset:env(safe-area-inset-top) env(safe-area-inset-right) env(safe-area-inset-bottom) env(safe-area-inset-left);display:flex;flex-direction:column;padding:12px 16px;box-sizing:border-box}
header{display:flex;gap:12px;align-items:center} header button{font:inherit;padding:.55rem 1rem;border-radius:8px;border:1px solid var(--accent);background:var(--accent);color:var(--on)} header button.live{background:transparent;color:var(--text);border-color:var(--line)}
#is{color:var(--quiet);font-size:.85rem;flex:1;min-width:0}
#keys{flex:1;touch-action:none;display:grid;align-content:center;justify-content:space-between;gap:24px 12px;grid-template:"move act" auto "start start" auto / auto auto}
@media(orientation:landscape){#keys{grid-template:"move start act" auto / auto auto auto;align-items:center}}
#move,#act{--k:clamp(52px,min(17vw,24vh),92px);display:grid;grid-template-columns:repeat(3,var(--k));grid-template-rows:repeat(3,var(--k))} #move{grid-area:move} #act{grid-area:act;grid-template-columns:repeat(2,var(--k));grid-template-rows:repeat(2,var(--k));gap:14px;align-self:center}
#start{grid-area:start;justify-self:center;align-self:center}
[data-b]{display:flex;align-items:center;justify-content:center;background:var(--key);border:1px solid var(--line);border-radius:12px;font-size:1.3rem;font-weight:600} #act [data-b]{border-radius:50%} #start{border-radius:99px;padding:.7rem 1.6rem;font-size:.95rem}
[data-b].held{background:var(--accent);border-color:var(--accent);color:var(--on)} [data-b] svg{width:42%;fill:currentColor}
</style><div id="pad"><header><button id="link"></button><span id="is" role="status"></span></header>
<div id="keys"><div id="move">${[[2,'2/2','M12 5l8 12H4z'],[0,'1/1','M5 12l12-8v16z'],[1,'3/3','M19 12L7 4v16z'],[3,'2/2','M12 19L4 7h16z']].map(([b,c,d],i)=>`<div data-b="${b}" role="button" aria-label="${NAMES[b]}" style="grid-column:${c[0]};grid-row:${[1,2,2,3][i]}"><svg viewBox="0 0 24 24"><path d="${d}"/></svg></div>`).join('')}</div>
<div id="start" data-b="7" role="button">START</div>
<div id="act"><div data-b="6" role="button" style="grid-column:1;grid-row:1">C</div><div data-b="5" role="button" style="grid-column:2;grid-row:1">B</div><div data-b="4" role="button" style="grid-column:2;grid-row:2">A</div></div></div></div>`
const $=id=>document.getElementById(id),tell=o=>{if(K.log) fetch('log',{method:'POST',body:JSON.stringify({remote:o})}).catch(()=>{})}
const pointers=new Map(),keys=new Set(); let held=0
function on(target,name,f,o){target.addEventListener(name,f,o); K.stop.push(()=>target.removeEventListener(name,f,o))}
/** The tones for what is held: together never above full scale */
function sound(){
  if(!K.tones) return; const now=K.ac.currentTime,live=K.linked,all=TONES.map((_,i)=>live&&(i===0||held>>i-1&1)),n=all.filter(Boolean).length
  K.tones.forEach((g,i)=>g.gain.setTargetAtTime(all[i]?1/n:0,now,.001))}
function hold(){
  let h=0; for(const b of [...pointers.values(),...keys]) if(b!==null) h|=1<<b; if(h===held) return
  held=h; sound(); for(const e of document.querySelectorAll('[data-b]')) e.classList.toggle('held',held>>e.dataset.b&1)
  tell({held:NAMES.filter((_,i)=>held>>i&1).join(' '),at:Date.now()})}
function free(){pointers.clear(); keys.clear(); hold()}
function show(text){
  $('link').textContent=K.linked?'Disconnect':'Connect'; $('link').className=K.linked?'live':''
  $('is').textContent=text??(K.linked?`Connected, near-inaudible tones. Sound delay ${Math.round(1000*((K.ac.outputLatency||0)+(K.ac.baseLatency||0)))} ms`:'Volume at maximum, silent mode off, then connect.')}
async function link(){
  try{
    if(!K.linked){
      if(navigator.audioSession) navigator.audioSession.type='play-and-record'      // in 'playback' an iPhone's tones of 18 kHz and more came out some 50 dB weaker
      K.ac??=new(window.AudioContext||webkitAudioContext)({sampleRate:48000,latencyHint:'interactive'})
      K.tones??=TONES.map(hz=>{const o=K.ac.createOscillator(),g=K.ac.createGain(); o.frequency.value=hz; g.gain.value=0; o.connect(g); g.connect(K.ac.destination); o.start(); return g})
      if(K.ac.state!=='running') await K.ac.resume(); K.awake=await navigator.wakeLock?.request('screen').catch(()=>null)
    }else{free(); K.awake?.release(); K.awake=null}
    K.linked=!K.linked; sound(); show(); tell({linked:K.linked,output:K.ac.outputLatency,base:K.ac.baseLatency,rate:K.ac.sampleRate})
  }catch(e){show(String(e)); tell({error:String(e)})}}
$('link').onclick=()=>{$('link').blur(); link()}
// A finger may slide from one button to the next
const under=e=>{const b=document.elementFromPoint(e.clientX,e.clientY)?.closest('[data-b]'); return b?+b.dataset.b:null}
$('keys').addEventListener('pointerdown',e=>{e.preventDefault(); if(e.target.hasPointerCapture?.(e.pointerId)) e.target.releasePointerCapture(e.pointerId); pointers.set(e.pointerId,under(e)); hold()})
on(window,'pointermove',e=>{if(pointers.has(e.pointerId)){pointers.set(e.pointerId,under(e)); hold()}})
for(const name of ['pointerup','pointercancel']) on(window,name,e=>{if(pointers.delete(e.pointerId)) hold()})
$('keys').addEventListener('touchstart',e=>e.preventDefault(),{passive:false}); on(document,'contextmenu',e=>e.preventDefault()); on(document,'gesturestart',e=>e.preventDefault())
on(window,'keydown',e=>{if(e.code in KEYS&&!(e.code==='Enter'&&e.target.closest?.('button'))){e.preventDefault(); keys.add(KEYS[e.code]); hold()}}); on(window,'keyup',e=>{if(keys.delete(KEYS[e.code])) hold()})
on(window,'blur',free); on(document,'visibilitychange',()=>{if(document.hidden) free(); else if(K.linked) K.ac.resume().then(()=>show())})
K.stop.push(()=>{held=0; sound()}); sound(); show(); const again=setInterval(()=>{if(K.linked) K.ac.state==='running'?show():show('The sound has stopped: disconnect and connect again.')},1000); K.stop.push(()=>clearInterval(again))
