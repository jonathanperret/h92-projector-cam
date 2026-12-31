// The page itself. Runs again, in the same page, each time this file or decoder.js changes (shell.html)
const SLOTS=[.12,.09,.06,.04,.03],LOWEST=18187.5,AHEAD=.15,S=K.save
const set={text:'',volume:-50,lowest:LOWEST,pace:2}; for(const k in set) S[k]??=set[k]
const LINES=['THE CAT IS ON THE KEYBOARD','DOLPHINS DO THIS ALL DAY','CAN YOU HEAR ME NOW?','THIS LINE TRAVELS BY AIR','BATS WOULD LOVE THIS','TEA IS READY, COME DOWN',
  'NO CABLE, NO WI-FI, NO PROBLEM','THE MOON IS 384400 KM AWAY','ONE SMALL BEEP FOR A PHONE','WHO ATE THE LAST COOKIE?','MEET ME AT 7:30 BY THE CLOCK','IT WORKS ON MY MACHINE',
  'KEEP CALM AND WHISTLE','2 + 2 = 4, MOST DAYS','THE DOG HEARD THAT ONE','PACK MY BOX WITH FIVE JUGS','LE CHAT DORT SUR LE CLAVIER','UN ANGE PASSE, SANS BRUIT','QUI A MANGE LE FROMAGE ?',
  'IL PLEUT SUR LA VILLE','RENDEZ-VOUS A 8 H AU CAFE','LES CHAUVES-SOURIS ADORENT','ENCORE UN PETIT MESSAGE','LE TRAIN DE 9:42 EST PARTI']
K.heard??=[]; K.queue??=[]; K.playing??=[]; K.until??=0
document.getElementById('app').innerHTML=`<style>
:root{color-scheme:light dark;--text:light-dark(#1b1b1f,#ececf1);--quiet:light-dark(#62626c,#a0a0ac);--line:light-dark(#d5d5dc,#3c3c46);--accent:light-dark(#1f66d6,#6da3ff);--on:light-dark(#fff,#10131a);--warn:light-dark(#9a4a00,#ffb163);--back:light-dark(#fff,#17171b)}
body{font:17px/1.45 system-ui,sans-serif;color:var(--text);background:var(--back);max-width:34rem;margin:1.2rem auto;padding:0 1.1rem}
h2{font-size:1.05rem;margin:1.6rem 0 .5rem} form{display:flex;gap:.5rem}
input[type=text]{flex:1;min-width:0;font:inherit;padding:.6rem .7rem;border:1px solid var(--line);border-radius:8px;background:transparent;color:inherit}
button{font:inherit;padding:.6rem .9rem;border:1px solid var(--line);border-radius:8px;background:transparent;color:inherit;touch-action:manipulation}
button.main{background:var(--accent);border-color:var(--accent);color:var(--on)} button:disabled{opacity:.45}
.letters{font:1.5rem/1.35 ui-monospace,monospace;min-height:2.1rem;overflow-wrap:anywhere;white-space:pre-wrap;margin:.4rem 0}
.now{background:var(--accent);color:var(--on);border-radius:3px} .next,.own{color:var(--quiet)} .bad{color:var(--warn)}
#got{border:1px solid var(--line);border-radius:8px;padding:.5rem .7rem;height:9rem;box-sizing:border-box;overflow:auto}
#state{height:4.35em;line-height:1.45;overflow:hidden;font-variant-numeric:tabular-nums} #state span{display:block;white-space:nowrap;overflow:hidden;text-overflow:ellipsis} #state .long{white-space:normal}
#sent{height:2.1rem;overflow:hidden;white-space:nowrap}
canvas{width:100%;height:70px;display:block} label{display:flex;justify-content:space-between;margin-top:1rem} output{font-variant-numeric:tabular-nums}
input[type=range]{width:100%;accent-color:var(--accent);margin:.3rem 0} p{color:var(--quiet);margin:.2rem 0;font-size:.95rem} .warn{color:var(--warn)}
</style>
<h2>Receive</h2>
<div style="display:flex;gap:.5rem"><button id="mic"></button><button id="clear">Clear</button></div>
<div id="got" class="letters"></div><canvas id="bars" width="800" height="140"></canvas><p id="state"></p>
<h2>Send</h2>
<form id="form"><input type="text" id="text" aria-label="Text to send" placeholder="Text to send" autocomplete="off" autocapitalize="characters" enterkeyhint="send">
<button class="main">Send</button><button type="button" id="stop">Stop</button></form>
<button id="random" style="margin-top:.5rem;width:100%">Send a random line</button>
<div id="sent" class="letters"></div>
<label for="volume">Volume <output id="volumeIs"></output></label><input type="range" id="volume" min="-80" max="-10">
<label for="lowest">Frequency <output id="lowestIs"></output></label><input type="range" id="lowest" min="3187.5" max="18187.5" step="750">
<label for="pace">Speed <output id="paceIs"></output></label><input type="range" id="pace" min="0" max="4">
<p id="hint"></p>`
const $=id=>document.getElementById(id),every=(f,ms)=>{const t=setInterval(f,ms); K.stop.push(()=>clearInterval(t))}
const tell=o=>fetch('log',{method:'POST',body:JSON.stringify(o)}).catch(()=>{})
const level=()=>10**(S.volume/20)
const span=(t,c)=>{const s=document.createElement('span'); s.className=c; s.textContent=t; return s}
/** One audio for all, made by a tap and kept */
async function audio(){
  if(!K.ac){K.ac=new(window.AudioContext||webkitAudioContext)({sampleRate:48000}); K.gain=K.ac.createGain(); K.gain.gain.value=level(); K.gain.connect(K.ac.destination)}
  if(K.ac.state!=='running') await K.ac.resume(); return K.ac}
async function listen(){
  if(navigator.audioSession) navigator.audioSession.type='play-and-record'
  const ac=await audio()
  K.mic=await navigator.mediaDevices.getUserMedia({audio:{echoCancellation:false,noiseSuppression:false,autoGainControl:false,channelCount:1}})
  if(!K.worklet){await ac.audioWorklet.addModule('worklet.js'); K.worklet=true}
  K.source=ac.createMediaStreamSource(K.mic); K.ear=new AudioWorkletNode(ac,'ear'); const mute=ac.createGain(); mute.gain.value=0
  K.source.connect(K.ear); K.ear.connect(mute); mute.connect(ac.destination); K.decoder=null; attach()
  const {echoCancellation,noiseSuppression,autoGainControl,sampleRate}=K.mic.getAudioTracks()[0].getSettings(); K.given={echoCancellation,noiseSuppression,autoGainControl,sampleRate,audio:ac.sampleRate}; tell({microphone:K.given})}
function deaf(){K.mic?.getTracks().forEach(t=>t.stop()); K.source?.disconnect(); K.ear?.disconnect(); K.mic=K.ear=K.source=null; if(navigator.audioSession) navigator.audioSession.type='playback'}
let decoder,peak=0
function attach(){
  decoder=new Decoder(K.ac.sampleRate)
  K.ear.port.onmessage=({data})=>{for(const x of data) peak=Math.max(peak,Math.abs(x))
    for(const h of decoder.add(data)){h.own=K.ac.currentTime<K.until+.4; K.heard.push(h); K.heard=K.heard.slice(-400); got(); tell({heard:h})}}}
if(K.ear) attach()
function got(){$('got').replaceChildren(...K.heard.map(h=>span(h.letter??'■',h.letter===null?'bad':h.own?'own':''))); $('got').scrollTop=1e6}
function state(){
  const on=!!K.mic,asleep=on&&(K.ac.state!=='running'||K.mic.getAudioTracks()[0].readyState!=='live')
  $('mic').textContent=!on?'Turn the microphone on':asleep?'Wake the microphone up':'Turn the microphone off'; $('mic').className=on&&!asleep?'':'main'
  const h=K.heard.at(-1),g=K.given||{},wrong=['echoCancellation','noiseSuppression','autoGainControl'].filter(k=>g[k])
const lines=!on||asleep?[]:[(decoder.ready?'Listening':'Measuring the noise')+`, loudest ${peak?Math.round(20*Math.log10(peak)):'-∞'} dB`,
    h?`Last: ${(h.lowest/1000).toFixed(1)} kHz, ${h.slot} ms, ${h.above} dB above the noise`:'',wrong.length?`Still on: ${wrong.join(', ')}`:'']
  $('state').replaceChildren(...(on?lines.map(t=>span(t,'')):[span('The sound stays in this phone. The letters found in it are also written to a log on the Mac.','long')])); peak=0
  bars(on&&!asleep)}
/** Each of the 96 tones: how far it is above the noise, 0 to 40 dB */
function bars(on){const c=$('bars'),g=c.getContext('2d'); g.clearRect(0,0,800,140); if(!on||!decoder.tones) return
  const css=getComputedStyle(document.documentElement); g.fillStyle=css.getPropertyValue('--accent').trim()&&matchMedia('(prefers-color-scheme:dark)').matches?'#6da3ff':'#1f66d6'
  decoder.tones.forEach((e,i)=>{const dB=Math.max(0,Math.min(40,10*Math.log10(e/decoder.noise[i]+1e-9))); g.fillRect(i*8.33,112-dB*2.7,6.5,dB*2.7+1)})
  g.fillStyle='#888'; g.font='20px system-ui'; for(const k of [3.2,8,13,18.2]) g.fillText(k+(k===3.2?' kHz':''),(k*1000-3187.5)/187.5*8.33,136)}
function show(){
  for(const k of ['text','volume','lowest','pace']) if($(k).value!==String(S[k])) $(k).value=S[k]
  const k=hz=>(hz/1000).toFixed(1),low=+S.lowest,slot=SLOTS[S.pace]
  $('volumeIs').value=S.volume+' dB'; $('lowestIs').value=`${k(low)} to ${k(low+15*STEP)} kHz`; $('paceIs').value=(1/12/slot).toFixed(1)+' letters a second'
  $('hint').textContent='Silent mode off, volume of the phone up.'+(low<15000?' You will hear these tones.':''); $('hint').className=low<15000?'warn':''}
function sent(){
  const now=K.ac?.currentTime??0; K.playing=K.playing.filter(p=>p.end>now); const nl=t=>t.replaceAll('\n','↵')
  $('sent').replaceChildren(span(nl(K.playing[0]?.c??''),'now'),span(nl(K.playing.slice(1).map(p=>p.c).join('')+K.queue.join('')),'next')); $('stop').disabled=!(K.playing.length+K.queue.length)}
function step(){
  while(K.queue.length&&K.ac?.state==='running'&&K.until<K.ac.currentTime+AHEAD){
    const c=K.queue.shift(),d=samples(c,+S.lowest,K.ac.sampleRate,SLOTS[S.pace]),b=K.ac.createBuffer(1,d.length,K.ac.sampleRate); b.getChannelData(0).set(d)
    const s=K.ac.createBufferSource(); s.buffer=b; s.connect(K.gain); const at=Math.max(K.until,K.ac.currentTime+.05); s.start(at); K.until=at+b.duration; K.playing.push({c,s,end:K.until})}
  sent()}
const readable=t=>[...t.replaceAll('’',"'").normalize('NFKD').replace(/\p{M}/gu,'').toUpperCase()].map(c=>LETTERS.includes(c)?c:'?').join('')
$('mic').onclick=async()=>{try{if(K.mic&&K.ac.state!=='running') await K.ac.resume(); else if(K.mic&&K.mic.getAudioTracks()[0].readyState==='live') deaf(); else{deaf(); await listen()}}catch(e){deaf(); tell({error:String(e)}); $('state').textContent=String(e); return} state()}
$('clear').onclick=()=>{K.heard=[]; got()}
async function send(t){try{await audio()}catch(x){tell({error:String(x)})}
  K.queue.push(...readable(t)+'\n'); tell({sent:t.length+1,volume:+S.volume,lowest:+S.lowest,slot:SLOTS[S.pace]}); step()}
$('form').onsubmit=e=>{e.preventDefault(); const t=$('text').value; if(!t) return; S.text=$('text').value=''; send(t)}
$('random').onclick=()=>{let t; do t=LINES[Math.floor(Math.random()*LINES.length)]; while(t===K.line); send(K.line=t)}
$('stop').onclick=()=>{K.queue.length=0; const old=K.playing,g=K.gain.gain; K.playing=[]; g.setTargetAtTime(0,K.ac.currentTime,.01); setTimeout(()=>{old.forEach(p=>p.s.stop()); K.until=0; g.cancelScheduledValues(0); g.value=level()},80); sent()}
$('text').oninput=()=>S.text=$('text').value
for(const k of ['volume','lowest','pace']) $(k).oninput=()=>{S[k]=+$(k).value; show(); if(k==='volume') K.gain?.gain.setTargetAtTime(level(),K.ac.currentTime,.01)}
got(); show(); sent(); state(); every(step,30); every(state,200)
