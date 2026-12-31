// The page itself. Runs again, in the same page, each time this file, decoder.js or ofdm.js changes (shell.html)
const SLOTS=[.12,.09,.06,.04,.03,.02,.015,.01,.005,.01,.005],FIRST_STREAM=9,RATES=SLOTS.map((s,i)=>1/s/(i<FIRST_STREAM?12:5)),LOWEST=18187.5,AHEAD=.15,S=K.save
// The places after the letters: a text goes as frames of ofdm.js, in the mode of this number. None while the server does not give that file yet
const FRAMES=typeof Ofdm==='undefined'?[]:Ofdm.MODES.map((_,i)=>i),LAST=SLOTS.length-1,modeOf=pace=>FRAMES[pace-SLOTS.length],FRAME=1000,utf8=t=>new TextEncoder().encode(t)
const PICTURE_BYTES=4000,PICTURE_SECONDS=6,PART=500
const netOf=(bytes,mode)=>Math.round(8*bytes/Ofdm.duration(bytes,mode))
const TALES=["The house martins came back on the ninth of April, two days later than last year.",
  "The cat watched all of it from the garden wall and did nothing.",
  "In the evening it rained, and the pond filled up again.",
  "I often miss the right door after a walk to the baker.",
  "My neighbour grows tomatoes on the roof and gives most of them away.",
  "The last bus leaves at 23:40, and it is never on time.",
  "Somebody left a red umbrella on the platform three weeks ago.",
  "A bat can hear a moth walk on a leaf.",
  "The clock in the kitchen is seven minutes fast, and we all know it.",
  "Nobody has found the other blue sock.",
  "The lighthouse keeper read the same novel every winter.",
  "There was snow on the hills this morning, but none in town.",
  "My aunt plays the accordion, mostly at night.",
  "The bakery sells out of walnut bread before nine.",
  "We counted 14 boats from the end of the pier.",
  "The dog next door barks at the moon, but only when it is full.",
  "An octopus has three hearts and no patience.",
  "The piano has been out of tune since the move.",
  "It took four people and a rope to bring the sofa up the stairs.",
  "The train stopped in a field for an hour, and nobody complained.",
  "He keeps every ticket from every film that he has seen.",
  "The old bridge hums when the wind comes from the west.",
  "Two crows have learned to open the bin behind the school.",
  "She wrote the recipe on the back of an envelope and lost it.",
  "The library smells of dust, paper and a little of coffee.",
  "On Sundays the whole street smells of roast chicken.",
  "The river was so low that we could see the old road.",
  "Our teacher could draw a perfect circle without a compass.",
  "The lift is broken again, so the cat takes the stairs with us.",
  "A whale's song can cross half an ocean."]
/** Sentences in a new order each time, as many as make 500 bytes exactly */
function tale(){for(;;){const left=[...TALES]; let t=''; while(t.length<500){const next=left.splice(Math.floor(Math.random()*left.length),1)[0]; t+=(t&&' ')+next} if(t.length===500) return t}}
const set={text:'',volume:0,lowest:LOWEST,pace:SLOTS.length-1}; for(const k in set) S[k]??=set[k]
S.pace=Math.min(S.pace,LAST+FRAMES.length)
if(!K.full){K.full=true; S.volume=0}      // pages that were open when the slider ended at -10
const LINES=['THE CAT IS ON THE KEYBOARD','DOLPHINS DO THIS ALL DAY','CAN YOU HEAR ME NOW?','THIS LINE TRAVELS BY AIR','BATS WOULD LOVE THIS','TEA IS READY, COME DOWN',
  'NO CABLE, NO WI-FI, NO PROBLEM','THE MOON IS 384400 KM AWAY','ONE SMALL BEEP FOR A PHONE','WHO ATE THE LAST COOKIE?','MEET ME AT 7:30 BY THE CLOCK','IT WORKS ON MY MACHINE',
  'KEEP CALM AND WHISTLE','2 + 2 = 4, MOST DAYS','THE DOG HEARD THAT ONE','PACK MY BOX WITH FIVE JUGS','LE CHAT DORT SUR LE CLAVIER','UN ANGE PASSE, SANS BRUIT','QUI A MANGE LE FROMAGE ?',
  'IL PLEUT SUR LA VILLE','RENDEZ-VOUS A 8 H AU CAFE','LES CHAUVES-SOURIS ADORENT','ENCORE UN PETIT MESSAGE','LE TRAIN DE 9:42 EST PARTI']
K.heard??=[]; K.pictures??=new Map(); K.queue??=[]; K.playing??=[]; K.until??=0
document.getElementById('app').innerHTML=`<style>
:root{color-scheme:light dark;--text:light-dark(#1b1b1f,#ececf1);--quiet:light-dark(#62626c,#a0a0ac);--line:light-dark(#d5d5dc,#3c3c46);--accent:light-dark(#1f66d6,#6da3ff);--on:light-dark(#fff,#10131a);--warn:light-dark(#9a4a00,#ffb163);--back:light-dark(#fff,#17171b)}
body{font:17px/1.45 system-ui,sans-serif;color:var(--text);background:var(--back);max-width:34rem;margin:1.2rem auto;padding:0 1.1rem}
h2{font-size:1.05rem;margin:1.6rem 0 .5rem} form{display:flex;gap:.5rem}
input[type=text]{flex:1;min-width:0;font:inherit;padding:.6rem .7rem;border:1px solid var(--line);border-radius:8px;background:transparent;color:inherit}
button{font:inherit;padding:.6rem .9rem;border:1px solid var(--line);border-radius:8px;background:transparent;color:inherit;touch-action:manipulation}
button.main{background:var(--accent);border-color:var(--accent);color:var(--on)} button:disabled{opacity:.45}
.letters{font:1.5rem/1.35 ui-monospace,monospace;min-height:2.1rem;overflow-wrap:anywhere;white-space:pre-wrap;margin:.4rem 0}
.now{background:var(--accent);color:var(--on);border-radius:3px} .next,.own{color:var(--quiet)} .bad{color:var(--warn)} .tag{font:.75rem/1.4 system-ui,sans-serif;color:var(--quiet)}
#got{font-size:.95rem;border:1px solid var(--line);border-radius:8px;padding:.5rem .7rem;height:9rem;box-sizing:border-box;overflow:auto}
#state{height:4.35em;line-height:1.45;overflow:hidden;font-variant-numeric:tabular-nums} #state span{display:block;white-space:nowrap;overflow:hidden;text-overflow:ellipsis} #state .long{white-space:normal}
#sent{height:2.1rem;overflow:hidden;white-space:nowrap}
#got .picture{display:block;width:auto;height:7rem;max-width:100%;object-fit:contain;margin:0;border-radius:0;image-rendering:auto;background:repeating-linear-gradient(45deg,#8883 0 6px,#8881 6px 12px)}
canvas{width:100%;height:170px;display:block;margin-top:.6rem;border-radius:6px 6px 0 0;background:#0b1020;image-rendering:pixelated}
#scale{position:relative;height:1.3rem;font-size:.8rem;color:var(--quiet)} #scale span{position:absolute;transform:translateX(-50%)} label{display:flex;justify-content:space-between;margin-top:1rem} output{font-variant-numeric:tabular-nums}
input[type=range]{width:100%;accent-color:var(--accent);margin:.3rem 0} p{color:var(--quiet);margin:.2rem 0;font-size:.95rem} .warn{color:var(--warn)}
</style>
<h2>Receive</h2>
<div style="display:flex;gap:.5rem"><button id="mic"></button><button id="clear">Clear</button></div>
<div id="got" class="letters"></div><canvas id="fall" width="960" height="400"></canvas><div id="scale"></div><p id="state"></p>
<h2>Send</h2>
<form id="form"><input type="text" id="text" aria-label="Text to send" placeholder="Text to send" autocomplete="off" autocapitalize="characters" enterkeyhint="send">
<button class="main">Send</button><button type="button" id="stop">Stop</button></form>
<div style="display:flex;gap:.5rem;margin-top:.5rem"><button id="random" style="flex:1">Send random line</button><button id="long" style="flex:1">Send 500 bytes</button></div>
<div style="display:flex;gap:.5rem;margin-top:.5rem"><button id="picture" style="flex:1">Send random picture</button><button id="choose">Choose…</button></div><input type="file" id="file" accept="image/*" hidden>
<div id="sent" class="letters"></div>
<label for="volume">Volume <output id="volumeIs"></output></label><input type="range" id="volume" min="-80" max="0">
<button id="find" style="width:100%">Find the loudest clean volume</button><p id="found" style="height:2.9em;overflow:hidden"></p>
<label for="lowest">Frequency <output id="lowestIs"></output></label><input type="range" id="lowest" min="3187.5" max="18187.5" step="750">
<label for="pace">Speed <output id="paceIs"></output></label><input type="range" id="pace" min="0" max="${LAST+FRAMES.length}">
<p id="hint" style="min-height:5.8em"></p>`
const $=id=>document.getElementById(id),every=(f,ms)=>{const t=setInterval(f,ms); K.stop.push(()=>clearInterval(t))}
// Only the server on the Mac (serve.py) sets K.log. The page on the web sends nothing
const tell=o=>{if(K.log) fetch('log',{method:'POST',body:JSON.stringify(o)}).catch(()=>{})}
const level=()=>10**(S.volume/20)
const span=(t,c)=>{const s=document.createElement('span'); s.className=c; s.textContent=t; return s}
/** One audio for all, made by a tap and kept */
async function audio(){
  // With the microphone off too: in 'playback' an iPhone's tones of 18 kHz and more came out some 50 dB weaker
  if(navigator.audioSession) navigator.audioSession.type='play-and-record'
  if(!K.ac){K.ac=new(window.AudioContext||webkitAudioContext)({sampleRate:48000}); K.gain=K.ac.createGain(); K.gain.gain.value=level(); K.gain.connect(K.ac.destination)}
  if(K.ac.state!=='running') await K.ac.resume(); return K.ac}
async function listen(){
  const ac=await audio()
  K.mic=await navigator.mediaDevices.getUserMedia({audio:{echoCancellation:false,noiseSuppression:false,autoGainControl:false,channelCount:1}})
  if(!K.worklet){await ac.audioWorklet.addModule('worklet.js'); K.worklet=true}
  K.source=ac.createMediaStreamSource(K.mic); K.ear=new AudioWorkletNode(ac,'ear'); const mute=ac.createGain(); mute.gain.value=0
  K.source.connect(K.ear); K.ear.connect(mute); mute.connect(ac.destination); K.decoder=null; attach()
  const {echoCancellation,noiseSuppression,autoGainControl,sampleRate}=K.mic.getAudioTracks()[0].getSettings(); K.given={echoCancellation,noiseSuppression,autoGainControl,sampleRate,audio:ac.sampleRate}; tell({microphone:K.given})}
function deaf(){K.mic?.getTracks().forEach(t=>t.stop()); K.source?.disconnect(); K.ear?.disconnect(); K.mic=K.ear=K.source=null}
let decoder,frames,water,peak=0,longest=0,heardRaw=null      // heardRaw takes the samples during find()
function attach(){
  decoder=new Decoder(K.ac.sampleRate); water=new Waterfall(K.ac.sampleRate); frames=FRAMES.length?new Ofdm.Receiver(K.ac.sampleRate,{budget:4}):null; longest=0
  K.ear.port.onmessage=({data})=>{for(const x of data) peak=Math.max(peak,Math.abs(x))
    if(K.finding){water.add(data); heardRaw?.(data); return}
    water.add(data); const began=performance.now(),found=frames?.add(data)??[]; longest=Math.max(longest,performance.now()-began); for(const f of found) framed(f)
    for(const h of decoder.add(data)){h.own=K.ac.currentTime<K.until+.4; h.at=performance.now(); keep(h); tell({heard:{letter:h.letter,lowest:h.lowest,slot:h.slot,stream:h.stream,above:h.above,own:h.own}})}}}
if(K.ear) attach()
/** Into the box, on a new line after a silence and between letters and frames. When more than LOG characters are kept, whole lines go, the oldest first */
const LOG=30000,sizeOf=h=>h.frame?(h.frame.text?.length??0)+60:1,ends=h=>!!h.frame||h.letter==='\n'
function keep(h){
  const last=K.heard.at(-1); if(last&&!ends(last)&&(h.frame||h.at-last.at>1000+24*h.slot)) K.heard.push({letter:'\n',own:last.own,at:h.at})
  K.heard.push(h); let over=K.heard.reduce((a,h)=>a+sizeOf(h),0)-LOG
  if(over>0){let n=0; while(n<K.heard.length-1&&(over>0||!ends(K.heard[n-1]))) over-=sizeOf(K.heard[n++]); for(const {frame} of K.heard.splice(0,n)) if(frame?.picture) K.pictures.delete(frame.picture)}
  got()}
/** A frame, right or damaged, goes to the same box as the letters */
function framed(f){
  if(f.right&&f.bytes[0]===PICTURE) return part(f)
  const text=f.right?new TextDecoder().decode(f.bytes):null,own=K.ac.currentTime<K.until+.4,h={text,mode:f.name,lowest:f.lowest,net:f.mode===null?null:netOf(f.bytes.length,f.mode),snr:Math.round(10*f.snr)/10,bytes:f.bytes.length,corrected:f.corrected,coded:f.coded,own}
  // What sounded like a letter in a wide frame, which fills the letters' frequencies too
  if(Ofdm.MODES[f.mode]?.wide){const from=performance.now()-1000*Ofdm.duration(f.bytes.length,f.mode)-400; K.heard=K.heard.filter(l=>!(l.at>from))}
  keep({frame:h}); tell({frame:{...h,text:text&&[...text].slice(0,300).join(''),ppm:Math.round(f.ppm),right:f.right,ms:Math.round(10*f.ms)/10,longest:Math.round(10*longest)/10}}); longest=0}      // ms: its decoding; longest: the longest call since the frame before
/** A part of a picture (picture.js) is drawn where it belongs as soon as it is there; what is missing stays blank. The same picture sent again fills it in */
function part({bytes:b,...f}){
  const id='p'+b.slice(1,4).join(),number=b[4],count=b[5],across=b[6],own=K.ac.currentTime<K.until+.4; let p=K.pictures.get(id)
  if(!p){const c=document.createElement('canvas'); c.width=16*across; c.height=16*b[7]; c.className='picture'; K.pictures.set(id,p={parts:new Set(),canvas:c})}
  if(!p.parts.has(number)){p.parts.add(number); const img=new Image(),url=URL.createObjectURL(new Blob([pictureFile(b)],{type:'image/jpeg'})),first=b[9]*256+b[10],g=p.canvas.getContext('2d')
    img.onload=()=>{for(let i=0;i<b[11];i++) g.drawImage(img,16*i,0,16,16,(first+i)%across*16,Math.floor((first+i)/across)*16,16,16); URL.revokeObjectURL(url)}; img.src=url}
  const h={picture:id,have:p.parts.size,count,mode:f.name,lowest:f.lowest,net:netOf(b.length,f.mode),snr:Math.round(10*f.snr)/10,corrected:f.corrected,coded:f.coded,own}
  const e=K.heard.find(e=>e.frame?.picture===id); if(e){e.frame=h; got()} else keep({frame:h})
  tell({picture:{...h,part:number+1,ppm:Math.round(f.ppm)}})}
/** A picture made small enough for some seconds of sound: as large and as good as PICTURE_BYTES, and PICTURE_SECONDS in this mode, allow. Its sides are cut to whole units of 16 pixels */
function small(img,wide,high,mode){
  for(const side of [320,240,160,112,80]){
    const f=Math.min(1,side/Math.max(wide,high)),across=Math.max(1,Math.round(wide*f/16)),down=Math.max(1,Math.round(high*f/16)),c=document.createElement('canvas'),g=c.getContext('2d'); c.width=16*across; c.height=16*down
    const z=Math.max(c.width/wide,c.height/high); g.fillStyle='#fff'; g.fillRect(0,0,c.width,c.height); g.imageSmoothingQuality='high'; g.drawImage(img,(c.width-wide*z)/2,(c.height-high*z)/2,wide*z,high*z)
    const units=transformed(g.getImageData(0,0,c.width,c.height).data,across,down)
    for(const quality of side>160?[80,70,60,50,40,32,25]:[60,40,25,15,8]){
      const parts=pictureParts(units,across,down,quality,PART); if(parts.reduce((a,p)=>a+p.length,0)<=PICTURE_BYTES&&parts.reduce((a,p)=>a+Ofdm.duration(p.length,mode),0)<=PICTURE_SECONDS) return parts}}
  throw new Error('no size is small enough')}
/** A landscape with somebody in it, another one each time */
function scene(){
  const c=document.createElement('canvas'),g=c.getContext('2d'),R=(a,b)=>a+Math.random()*(b-a),one=a=>a[Math.floor(Math.random()*a.length)]; c.width=320; c.height=240
  const [high,low,ground]=one([['#2f7fd8','#cfe9ff',110],['#38246b','#ff9a5c',265],['#0b1436','#35508f',215],['#f0709a','#ffe3a8',20],['#5fb6b0','#f3f7d9',150]]),sky=g.createLinearGradient(0,0,0,190)
  sky.addColorStop(0,high); sky.addColorStop(1,low); g.fillStyle=sky; g.fillRect(0,0,320,240)
  g.fillStyle='#fff6c8'; g.beginPath(); g.arc(R(40,280),R(35,85),R(14,28),0,7); g.fill()
  for(let i=0;i<3;i++){const a=R(8,24),l=R(35,80),p=R(0,6),y=125+i*32; g.fillStyle=`hsl(${ground} 45% ${52-i*13}%)`; g.beginPath(); g.moveTo(0,240); for(let x=0;x<=320;x+=4) g.lineTo(x,y+a*Math.sin(x/l+p)); g.lineTo(320,240); g.fill()}
  g.textAlign='center'; const put=(t,x,y,size)=>{g.font=`${size}px system-ui`; g.fillText(t,x,y)}
  for(let i=0;i<3;i++) put(one([...'🌲🌳🌴🌵🏠⛺🏰']),R(25,295),R(150,185),R(26,42))
  put(one([...'🎈🚁🦅🛸🦋🚀']),R(50,270),R(50,95),R(28,40)); put(one([...'🐈🐕🦊🐘🦒🐢🐧🦖🐄🦔🐙🦩🚲🚜🤖']),R(80,240),225,R(75,105)); return c}
// A frame that the page kept from before they had places was at the highest
const bandOf=(lowest,mode)=>Ofdm.band(lowest??LOWEST,mode).map(hz=>(hz/1000).toFixed(1)).join(' to ')+' kHz'
const about=f=>`${f.mode??'Unreadable header'}${f.net===null?'':`, ${f.net} bit/s net`}, SNR ${f.snr.toFixed(0)} dB`
function shown(h){const f=h.frame
  if(f.picture) return [K.pictures.get(f.picture)?.canvas??'',span(`Picture, ${f.have} of ${f.count} parts, ${about(f)}\n`,'tag')]
  return [span((f.text??'■ damaged frame')+'\n',f.text===null?'bad':f.own?'own':''),span(about(f)+'\n','tag')]}
// What the microphone hears of the tones, for the log: one spectrum a second, while there are any
every(()=>{if(!K.mic||!water?.count) return; const all=water.spectrum(),top=Math.max(...all.slice(80)),noise=10*Math.log10(Math.max(...water.noise.slice(80))+1e-14)
  if(water.count>150&&top>noise+15) tell({spectrum:all,own:K.ac.currentTime<K.until+1.2,on:/iPhone/.test(navigator.userAgent)?'iPhone':'other'})},1000)
// A letter shows at once. The few that prove to be echoes of a slower one go again
every(()=>{const n=K.heard.length; K.heard=K.heard.filter(h=>!h.lost); if(K.heard.length<n) got()},50)
/** Once for each frame of the screen at most. It stays at the end, unless somebody has scrolled up to read */
let due=false
function got(){if(!due){due=true; requestAnimationFrame(()=>{due=false; draw()})}}
function draw(){
  const box=$('got'),top=box.scrollTop,end=box.scrollHeight-top-box.clientHeight<30,all=[]; let run=null
  for(const h of K.heard){if(h.frame){all.push(...shown(h)); run=null; continue}
    const c=h.letter===null?'bad':h.own?'own':'',t=h.letter??'■'; if(run?.className===c) run.t.push(t); else{all.push(run=span('',c)); run.t=[t]}}      // letters alike share an element
  for(const e of all) if(e.t) e.textContent=e.t.join(''); box.replaceChildren(...all); box.scrollTop=end?1e6:top}
function state(){
  const on=!!K.mic,asleep=on&&(K.ac.state!=='running'||K.mic.getAudioTracks()[0].readyState!=='live')
  $('mic').textContent=!on?'Turn the microphone on':asleep?'Wake the microphone up':'Turn the microphone off'; $('mic').className=on&&!asleep?'':'main'
  const h=K.heard.at(-1),g=K.given||{},wrong=['echoCancellation','noiseSuppression','autoGainControl'].filter(k=>g[k])
const lines=!on||asleep?[]:[(decoder?.ready?'Listening':'Measuring the noise')+`, loudest ${peak?Math.round(20*Math.log10(peak)):'-∞'} dB`,
    h?.frame?`Last: ${bandOf(h.frame.lowest,Ofdm.MODES.findIndex(m=>m.name===h.frame.mode))}, ${h.frame.mode?`${h.frame.corrected} of ${h.frame.coded} bits wrong`:'unreadable header'}`:h?`Last: ${(h.lowest/1000).toFixed(1)} kHz, ${h.slot} ms${h.stream?' stream':''}, ${h.above} dB above the noise`:'',wrong.length?`Still on: ${wrong.join(', ')}`:'']
  $('state').replaceChildren(...(on?lines.map(t=>span(t,'')):[span('The sound stays in this device.'+(K.log?' The text found in it, and how strong each tone is, are also written to a log on the Mac.':' Nothing that is received or sent goes to a server.'),'long')])); peak=0}
/** The waterfall: a column for each of the 96 tones, a line for each 10 ms, the newest on top; dark is the noise, white 47 dB above it */
const SHADES=Array.from({length:41},(_,i)=>{const at=[[0,11,16,32],[14,31,88,200],[28,130,200,255],[40,255,255,255]],j=at.findIndex(a=>i<=a[0]),b=at[j],a=at[Math.max(0,j-1)],f=b[0]===a[0]?0:(i-a[0])/(b[0]-a[0]); return `rgb(${[1,2,3].map(c=>Math.round(a[c]+f*(b[c]-a[c])))})`})
const fall=$('fall'),paint=fall.getContext('2d',{alpha:false}); paint.fillStyle=SHADES[0]; paint.fillRect(0,0,960,400)
for(const k of [4,8,12,16,20]){const s=span(k===4?'4 kHz':k,''); s.style.left=((k*1000-3187.5)/187.5+.5)/.96+'%'; $('scale').append(s)}
function flow(){
  const rows=water?.rows.splice(0); if(!rows?.length) return
  const n=Math.min(rows.length,400); paint.drawImage(fall,0,0,960,400-n,0,n,960,400-n)
  rows.slice(-n).forEach((row,i)=>row.forEach((e,t)=>{paint.fillStyle=SHADES[Math.max(0,Math.min(40,Math.round(10*Math.log10(e+1e-9))-7))]; paint.fillRect(t*10,n-1-i,10,1)}))}
/** Plays the test sound of probe() in the band in use, in steps from -24 dB up to full scale, and stops at the first where the microphone hears distortion.
 *  Noise of the room only makes a step longer */
async function find(){
  if(K.finding){K.finding=false; return}
  if(!K.mic) return void($('found').textContent='Turn the microphone on first.')
  if(K.playing.length+K.queue.length) return void($('found').textContent='After what is under way has been sent.')
  const ac=K.ac,wait=ms=>new Promise(r=>setTimeout(r,ms)),tried=[],say=t=>$('found').textContent=t,low=+S.lowest,mode=modeOf(S.pace),band=mode!==undefined?Ofdm.band(low,mode):[low-200,low+15*STEP+200]
  const sound=probe(ac.sampleRate,band),buffer=ac.createBuffer(1,PERIOD,ac.sampleRate),node=ac.createBufferSource(),g=ac.createGain(); buffer.getChannelData(0).set(sound.x); node.buffer=buffer; node.loop=true; g.gain.value=0; node.connect(g); g.connect(ac.destination)
  K.finding=true; $('find').textContent='Stop the test'; let end='',top=0
  try{
    node.start()
    for(let level=-24;level<=0&&!end&&K.finding;level+=3) for(let again=0;;again++){
      say(`Trying ${level} dB.`); g.gain.setTargetAtTime(10**(level/20),ac.currentTime,.01); await wait(450)
      const d=new Distortion(sound); let p=0,verdict=null,given=0; heardRaw=x=>{given++; d.add(x); for(const v of x) p=Math.max(p,Math.abs(v))}
      for(let last=0,idle=0;K.finding&&d.count<24;){await wait(100); idle=given===last?idle+1:0; last=given; if(idle>15||!K.mic) throw new Error('The microphone has stopped.'); if(d.count>=8&&(verdict=clean(d.result()))!==null) break}
      heardRaw=null; if(!K.finding) break
      const q=d.result(),faint=q.heard<10
      if(!faint&&(q.still<.8&&again<2||verdict===false&&!again)) continue      // moved, or a gap in the sound; or distortion, to be sure of it
      tried.push({level,inside:Math.round(q.insideDB),below:Math.round(q.belowDB),still:Math.round(100*q.still)/100,heard:Math.round(q.heard),periods:d.count,peak:Math.round(100*p)/100,verdict,faint}); top=p
      if(!faint&&q.still<.8) end='moved'; else if(!faint&&verdict===false) end='distorted'; 
      break}
    if(!K.finding) return say('Stopped.')
    const good=tried.filter(t=>!t.faint&&t.verdict&&t.still>=.8).at(-1),last=tried.at(-1),hidden=!end&&!good&&tried.some(t=>!t.faint),worst=t=>Math.min(-t.inside,-t.below); tell({found:good?.level??null,end:hidden?'noise':end,band:band.map(Math.round),tried})
    const why={distorted:`At ${last.level} dB distortion is only ${worst(last)} dB below the signal${top>.97?', but the microphone itself is overloaded':''}.`,noise:'The room is too loud to tell. Bring the microphone closer, or turn the volume of the device up.',moved:'Then the sound was cut or the device moved: keep it still.'}[hidden?'noise':end]??''
    if(good){S.volume=good.level; show(); if(K.gain) K.gain.gain.value=level(); say(`Clean up to ${good.level} dB${end?'. '+why:good!==last?'. Louder, the room hides it.':`, full scale: distortion ${worst(good)} dB below the signal.`}`)}
    else say(why||'The microphone does not hear the test sound. Turn the volume of the device up.')
  }catch(e){say(String(e.message??e))} finally{K.finding=false; heardRaw=null; $('find')&&($('find').textContent='Find the loudest clean volume'); g.gain.setTargetAtTime(0,ac.currentTime,.01); node.stop(ac.currentTime+.1)}}
K.stop.push(()=>{K.finding=false})
function show(){
  for(const k of ['text','volume','lowest','pace']) if($(k).value!==String(S[k])) $(k).value=S[k]
  const k=hz=>(hz/1000).toFixed(1),low=+S.lowest,slot=SLOTS[S.pace],mode=modeOf(S.pace),wide=mode!==undefined&&Ofdm.MODES[mode].wide
  $('picture').disabled=$('choose').disabled=mode===undefined; $('picture').textContent=mode===undefined?'Too slow for a picture':'Send random picture'
  $('volumeIs').value=S.volume+' dB'; $('lowestIs').value=mode!==undefined?bandOf(low,mode):`${k(low)} to ${k(low+15*STEP)} kHz`; $('paceIs').value=mode!==undefined?`${Ofdm.MODES[mode].name}${wide?'':' frames'}, up to ${netOf(FRAME,mode)} bit/s`:`${Math.round(1000*slot)} ms${S.pace>=FIRST_STREAM?' stream':''}, ${RATES[S.pace].toFixed(1)} letters a second`
  $('hint').textContent='Silent mode off, and the volume of the device itself at its maximum.'+(mode!==undefined?' The cameras do not follow frames.':slot<.03&&low<LOWEST?' The cameras follow this speed only at the highest frequency.':'')+(wide?' This speed is a loud hiss, whatever the frequency above.':low<15000?' You will hear these tones.':''); $('hint').className=wide||low<15000?'warn':''}
function sent(){
  const now=K.ac?.currentTime??0; K.playing=K.playing.filter(p=>p.end>now); const nl=t=>t.replaceAll('\n','↵')
  $('sent').replaceChildren(span(nl(K.playing[0]?.c??''),'now'),span(nl(K.playing.slice(1).map(p=>p.c).join('')+K.queue.map(e=>e.label??e.frame??e).join('')),'next')); $('stop').disabled=!(K.playing.length+K.queue.length)}
function step(){
  while(K.queue.length&&!K.finding&&K.ac?.state==='running'&&K.until<K.ac.currentTime+AHEAD){
    const e=K.queue.shift(),c=e.label??e.frame??e,pace=Math.min(S.pace,LAST); let d      // letters that wait when the slider goes on to the frames go as the fastest
    if(e.frame!==undefined) d=Ofdm.encode(typeof e.frame==='string'?utf8(e.frame):e.frame,K.ac.sampleRate,{mode:e.mode,lowest:e.lowest})      // its peak is 1, as that of a letter: no clipping at 0 dB
    // A line that has begun as a stream goes on as it began
    else if(K.stream||pace>=FIRST_STREAM){const l=K.stream??={number:0,lowest:+S.lowest,slot:SLOTS[pace]}; d=streamed(c,l.number,l.lowest,K.ac.sampleRate,l.slot); l.number+=l.number?5:11; if(c==='\n') K.stream=null}
    else d=samples(c,+S.lowest,K.ac.sampleRate,SLOTS[pace])
    const b=K.ac.createBuffer(1,d.length,K.ac.sampleRate); b.getChannelData(0).set(d)
    const s=K.ac.createBufferSource(); s.buffer=b; s.connect(K.gain); const at=Math.max(K.until,K.ac.currentTime+.05); s.start(at); K.until=at+b.duration; K.playing.push({c,s,end:K.until})}
  sent()}
const readable=t=>[...t.replaceAll('’',"'").normalize('NFKD').replace(/\p{M}/gu,'').toUpperCase()].map(c=>LETTERS.includes(c)?c:'?').join('')
/** A text in parts of up to FRAME bytes, cut between two characters */
function pieces(t){const r=['']; let n=0; for(const c of t){const k=utf8(c).length; if(n+k>FRAME){r.push(''); n=0} r[r.length-1]+=c; n+=k} return r}
$('mic').onclick=async()=>{try{if(K.mic&&K.ac.state!=='running') await K.ac.resume(); else if(K.mic&&K.mic.getAudioTracks()[0].readyState==='live') deaf(); else{deaf(); await listen()}}catch(e){deaf(); tell({error:String(e)}); $('state').textContent=String(e); return} state()}
$('find').onclick=find
$('clear').onclick=()=>{K.heard=[]; K.pictures.clear(); got()}
async function send(t){try{await audio()}catch(x){tell({error:String(x)})}
  const mode=modeOf(S.pace)
  if(mode!==undefined){const parts=pieces(t); K.queue.push(...parts.map(frame=>({frame,mode,lowest:+S.lowest}))); tell({sent:utf8(t).length,frames:parts.length,mode:Ofdm.MODES[mode].name,volume:+S.volume,lowest:+S.lowest}); return step()}
  const text=readable(t); K.queue.push(...(S.pace>=FIRST_STREAM?lines(text):text)+'\n'); tell({sent:t.length+1,volume:+S.volume,lowest:+S.lowest,slot:SLOTS[S.pace],stream:+S.pace>=FIRST_STREAM}); step()}
$('form').onsubmit=e=>{e.preventDefault(); const t=$('text').value; if(!t) return; send(t)}
$('random').onclick=()=>{let t; do t=LINES[Math.floor(Math.random()*LINES.length)]; while(t===K.line); send(K.line=t)}
$('long').onclick=()=>send(tale())
// The audio starts at the tap: a browser may refuse it once the picture has been chosen
$('choose').onclick=()=>{audio().catch(()=>{}); $('file').value=''; $('file').click()}
$('picture').onclick=()=>picture(scene(),320,240)
$('file').onchange=async()=>{const file=$('file').files[0]; if(!file) return
  const img=new Image(),url=URL.createObjectURL(file); img.src=url
  try{await img.decode(); await picture(img,img.naturalWidth,img.naturalHeight)}catch(e){tell({error:String(e)}); $('sent').textContent='This picture could not be read.'}finally{URL.revokeObjectURL(url)}}
async function picture(img,wide,high){
  const mode=modeOf(S.pace); if(mode===undefined) return      // as letters it would take minutes
  try{await audio(); const parts=small(img,wide,high,mode)
    parts.forEach((frame,i)=>K.queue.push({frame,label:`[picture ${i+1}/${parts.length}] `,mode,lowest:+S.lowest}))
    tell({sentPicture:parts.reduce((a,p)=>a+p.length,0),quality:parts[0][8],frames:parts.length,mode:Ofdm.MODES[mode].name,volume:+S.volume,lowest:+S.lowest}); step()
  }catch(e){tell({error:String(e)}); $('sent').textContent='The picture could not be sent.'}}
$('stop').onclick=()=>{K.queue.length=0; K.stream=null; const old=K.playing,g=K.gain.gain; K.playing=[]; g.setTargetAtTime(0,K.ac.currentTime,.01); setTimeout(()=>{old.forEach(p=>p.s.stop()); K.until=0; g.cancelScheduledValues(0); g.value=level()},80); sent()}
$('text').oninput=()=>S.text=$('text').value
for(const k of ['volume','lowest','pace']) $(k).oninput=()=>{S[k]=+$(k).value; show(); if(k==='volume') K.gain?.gain.setTargetAtTime(level(),K.ac.currentTime,.01)}
got(); show(); sent(); state(); every(step,30); every(flow,33); every(state,200)
