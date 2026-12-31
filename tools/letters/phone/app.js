// The page itself. Runs again, in the same page, each time this file, decoder.js or ofdm.js changes (shell.html)
const SLOTS=[.12,.09,.06,.04,.03,.02,.015,.01,.005,.01,.005],FIRST_STREAM=9,RATES=SLOTS.map((s,i)=>1/s/(i<FIRST_STREAM?12:5)),LOWEST=18187.5,AHEAD=.15,S=K.save
// The places after the letters: a text goes as frames of ofdm.js, in the mode of this number. None while the server does not give that file yet
const FRAMES=typeof Ofdm==='undefined'?[]:Ofdm.MODES.map((_,i)=>i),LAST=SLOTS.length-1,modeOf=pace=>FRAMES[pace-SLOTS.length],FRAME=1000,utf8=t=>new TextEncoder().encode(t)
const PICTURE=255,PICTURE_BYTES=4000,PART=494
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
const set={text:'',volume:0,lowest:LOWEST,pace:2}; for(const k in set) S[k]??=set[k]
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
.now{background:var(--accent);color:var(--on);border-radius:3px} .next,.own{color:var(--quiet)} .bad{color:var(--warn)} .tag{font:.85rem/1.4 system-ui,sans-serif;color:var(--quiet)}
#got{border:1px solid var(--line);border-radius:8px;padding:.5rem .7rem;height:9rem;box-sizing:border-box;overflow:auto}
#state{height:4.35em;line-height:1.45;overflow:hidden;font-variant-numeric:tabular-nums} #state span{display:block;white-space:nowrap;overflow:hidden;text-overflow:ellipsis} #state .long{white-space:normal}
#sent{height:2.1rem;overflow:hidden;white-space:nowrap}
#got img{display:block;max-width:100%;max-height:7rem}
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
const tell=o=>fetch('log',{method:'POST',body:JSON.stringify(o)}).catch(()=>{})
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
let decoder,frames,water,peak=0,longest=0
function attach(){
  decoder=new Decoder(K.ac.sampleRate); water=new Waterfall(K.ac.sampleRate); frames=FRAMES.length?new Ofdm.Receiver(K.ac.sampleRate,{budget:4}):null; longest=0
  K.ear.port.onmessage=({data})=>{for(const x of data) peak=Math.max(peak,Math.abs(x))
    water.add(data); const began=performance.now(),found=frames?.add(data)??[]; longest=Math.max(longest,performance.now()-began); for(const f of found) framed(f)
    for(const h of decoder.add(data)){h.own=K.ac.currentTime<K.until+.4; h.at=performance.now(); K.heard.push(h); K.heard=K.heard.slice(-400); got(); tell({heard:{letter:h.letter,lowest:h.lowest,slot:h.slot,stream:h.stream,above:h.above,own:h.own}})}}}
if(K.ear) attach()
/** A frame, right or damaged, goes to the same box as the letters */
function framed(f){
  if(f.right&&f.bytes[0]===PICTURE) return part(f)
  const text=f.right?new TextDecoder().decode(f.bytes):null,own=K.ac.currentTime<K.until+.4,h={text,mode:f.name,lowest:f.lowest,net:f.mode===null?null:netOf(f.bytes.length,f.mode),snr:Math.round(10*f.snr)/10,bytes:f.bytes.length,corrected:f.corrected,coded:f.coded,own}
  // What sounded like a letter in a wide frame, which fills the letters' frequencies too
  if(Ofdm.MODES[f.mode]?.wide){const from=performance.now()-1000*Ofdm.duration(f.bytes.length,f.mode)-400; K.heard=K.heard.filter(l=>!(l.at>from))}
  K.heard.push({frame:h}); K.heard=K.heard.slice(-400); got(); tell({frame:{...h,text:text&&[...text].slice(0,300).join(''),ppm:Math.round(f.ppm),right:f.right,ms:Math.round(10*f.ms)/10,longest:Math.round(10*longest)/10}}); longest=0}      // ms: its decoding; longest: the longest call since the frame before
/** A picture: a JPEG file in parts, each a frame of its own: PICTURE, which no UTF-8 text contains, 3 bytes of the file's hash, the part's number, how
 *  many there are, data. The same picture sent again fills in the parts that are missing */
function part({bytes:b,...f}){
  const id=b.slice(1,4).join(),number=b[4],count=b[5],p=K.pictures.get(id)??{parts:[]},own=K.ac.currentTime<K.until+.4; K.pictures.set(id,p)
  p.parts[number]=b.slice(6); let whole=0; while(p.parts[whole]) whole++
  const have=p.parts.filter(Boolean).length,h={picture:id,have,count,mode:f.name,lowest:f.lowest,net:netOf(b.length,f.mode),snr:Math.round(10*f.snr)/10,corrected:f.corrected,coded:f.coded,own}
  // Shown once it is loaded: the first part alone may be no picture yet, for which a browser has a broken one
  if(whole){const img=new Image(),url=URL.createObjectURL(new Blob(p.parts.slice(0,whole),{type:'image/jpeg'})),done=()=>URL.revokeObjectURL(url); img.onerror=done
    img.onload=()=>{done(); if(whole>=(p.shown??0)&&img.naturalWidth){p.shown=whole; p.img=img; got()}}; img.src=url}
  const e=K.heard.find(e=>e.frame?.picture===id); if(e) e.frame=h; else K.heard.push({frame:h})
  got(); tell({picture:{...h,part:number+1,ppm:Math.round(f.ppm)}})}
/** A picture made small enough for some seconds of sound: the largest of these that is not over PICTURE_BYTES */
async function small(img,wide,high){
    let blob; for(const side of [320,240,180,120]) for(const quality of [.6,.4,.25]){
      const f=Math.min(1,side/Math.max(wide,high)),c=document.createElement('canvas'); c.width=Math.max(1,Math.round(wide*f)); c.height=Math.max(1,Math.round(high*f))
      const g=c.getContext('2d'); g.fillStyle='#fff'; g.fillRect(0,0,c.width,c.height); g.imageSmoothingQuality='high'; g.drawImage(img,0,0,c.width,c.height)
      blob=await new Promise(r=>c.toBlob(r,'image/jpeg',quality)); if(blob.size<=PICTURE_BYTES) return new Uint8Array(await blob.arrayBuffer())}
    return new Uint8Array(await blob.arrayBuffer())}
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
function shown(h){const f=h.frame; if(!f) return [span(h.letter??'■',h.letter===null?'bad':h.own?'own':'')]
  if(f.picture) return [K.pictures.get(f.picture)?.img??'',span(`Picture, ${f.have} of ${f.count} parts, ${about(f)}\n`,'tag')]
  return [span((f.text??'■ damaged frame')+'\n',f.text===null?'bad':f.own?'own':''),span(about(f)+'\n','tag')]}
// What the microphone hears of the tones, for the log: one spectrum a second, while there are any
every(()=>{if(!K.mic||!water?.count) return; const all=water.spectrum(),top=Math.max(...all.slice(80)),noise=10*Math.log10(Math.max(...water.noise.slice(80))+1e-14)
  if(water.count>150&&top>noise+15) tell({spectrum:all,own:K.ac.currentTime<K.until+1.2,on:/iPhone/.test(navigator.userAgent)?'iPhone':'other'})},1000)
// A letter shows at once. The few that prove to be echoes of a slower one go again
every(()=>{const n=K.heard.length; K.heard=K.heard.filter(h=>!h.lost); if(K.heard.length<n) got()},50)
function got(){$('got').replaceChildren(...K.heard.flatMap(shown)); $('got').scrollTop=1e6}
function state(){
  const on=!!K.mic,asleep=on&&(K.ac.state!=='running'||K.mic.getAudioTracks()[0].readyState!=='live')
  $('mic').textContent=!on?'Turn the microphone on':asleep?'Wake the microphone up':'Turn the microphone off'; $('mic').className=on&&!asleep?'':'main'
  const h=K.heard.at(-1),g=K.given||{},wrong=['echoCancellation','noiseSuppression','autoGainControl'].filter(k=>g[k])
const lines=!on||asleep?[]:[(decoder?.ready?'Listening':'Measuring the noise')+`, loudest ${peak?Math.round(20*Math.log10(peak)):'-∞'} dB`,
    h?.frame?`Last: ${bandOf(h.frame.lowest,Ofdm.MODES.findIndex(m=>m.name===h.frame.mode))}, ${h.frame.mode?`${h.frame.corrected} of ${h.frame.coded} bits wrong`:'unreadable header'}`:h?`Last: ${(h.lowest/1000).toFixed(1)} kHz, ${h.slot} ms${h.stream?' stream':''}, ${h.above} dB above the noise`:'',wrong.length?`Still on: ${wrong.join(', ')}`:'']
  $('state').replaceChildren(...(on?lines.map(t=>span(t,'')):[span('The sound stays in this phone. The text found in it, and how strong each tone is, are also written to a log on the Mac.','long')])); peak=0}
/** The waterfall: a column for each of the 96 tones, a line for each 10 ms, the newest on top; dark is the noise, white 47 dB above it */
const SHADES=Array.from({length:41},(_,i)=>{const at=[[0,11,16,32],[14,31,88,200],[28,130,200,255],[40,255,255,255]],j=at.findIndex(a=>i<=a[0]),b=at[j],a=at[Math.max(0,j-1)],f=b[0]===a[0]?0:(i-a[0])/(b[0]-a[0]); return `rgb(${[1,2,3].map(c=>Math.round(a[c]+f*(b[c]-a[c])))})`})
const fall=$('fall'),paint=fall.getContext('2d',{alpha:false}); paint.fillStyle=SHADES[0]; paint.fillRect(0,0,960,400)
for(const k of [4,8,12,16,20]){const s=span(k===4?'4 kHz':k,''); s.style.left=((k*1000-3187.5)/187.5+.5)/.96+'%'; $('scale').append(s)}
function flow(){
  const rows=water?.rows.splice(0); if(!rows?.length) return
  const n=Math.min(rows.length,400); paint.drawImage(fall,0,0,960,400-n,0,n,960,400-n)
  rows.slice(-n).forEach((row,i)=>row.forEach((e,t)=>{paint.fillStyle=SHADES[Math.max(0,Math.min(40,Math.round(10*Math.log10(e+1e-9))-7))]; paint.fillRect(t*10,n-1-i,10,1)}))}
/** Plays the letters' fastest tones, without a mark, so that nobody takes them for letters, in steps from -30 dB up to full scale, and stops at the
 *  first that adds something below 16 kHz: distortion and clicks, which people hear */
async function find(){
  if(!K.mic||K.finding) return void($('found').textContent=K.finding?'':'Turn the microphone on first.')
  if(K.playing.length+K.queue.length) return void($('found').textContent='After the letters have been sent.')
  K.finding=true; const ac=K.ac,wait=ms=>new Promise(r=>setTimeout(r,ms)),tried=[]; let rows=[],node; const hear=water; hear.onrow=e=>rows.push(e)
  const say=t=>$('found').textContent=t, d=[]; for(let i=0;i<28;i++) d.push(...streamed('HELLOWORLD123?'[i%14],11+5*i,LOWEST,ac.sampleRate,.005)); const buffer=ac.createBuffer(1,d.length,ac.sampleRate); buffer.getChannelData(0).set(d)
  try{
    say('Listening to the room.'); rows=[]; await wait(700); const room=measured(rows)
    for(let level=-30;level<=0;level+=3){say(`Trying ${level} dB.`); const g=ac.createGain(); g.gain.value=10**(level/20); g.connect(ac.destination); node=ac.createBufferSource(); node.buffer=buffer; node.connect(g); node.start()
      await wait(320); rows=[]; await wait(330); tried.push({level,...measured(rows)}); await wait(300); if(tried.at(-1).below-room.below>=3) break}
    const best=cleanest(room,tried),last=tried.at(-1); tell({found:best,room,tried:tried.map(t=>[t.level,Math.round(10*(t.tones-room.tones))/10,Math.round(10*(t.below-room.below))/10])})
    if(best===null) say(last.below-room.below>=3?'Already the quietest step adds sound below 16 kHz. Is the room quiet?':'The microphone does not hear the tones. Turn the volume of the device up.')
    else{S.volume=best; show(); if(K.gain) K.gain.gain.value=level(); say(best===0?'Clean up to full scale: 0 dB.':`Clean up to ${best} dB. Above, it adds sound below 16 kHz.`)}
  }catch(e){say(String(e))} finally{K.finding=false; hear.onrow=null; try{node?.stop()}catch{}}}
K.stop.push(()=>{K.finding=false})
function show(){
  for(const k of ['text','volume','lowest','pace']) if($(k).value!==String(S[k])) $(k).value=S[k]
  const k=hz=>(hz/1000).toFixed(1),low=+S.lowest,slot=SLOTS[S.pace],mode=modeOf(S.pace),wide=mode!==undefined&&Ofdm.MODES[mode].wide
  $('volumeIs').value=S.volume+' dB'; $('lowestIs').value=mode!==undefined?bandOf(low,mode):`${k(low)} to ${k(low+15*STEP)} kHz`; $('paceIs').value=mode!==undefined?`${Ofdm.MODES[mode].name}${wide?'':' frames'}, up to ${netOf(FRAME,mode)} bit/s`:`${Math.round(1000*slot)} ms${S.pace>=FIRST_STREAM?' stream':''}, ${RATES[S.pace].toFixed(1)} letters a second`
  $('hint').textContent='Silent mode off, and the volume of the device itself at its maximum.'+(mode!==undefined?' The camera does not follow frames.':slot<.03?' The camera does not follow this speed: phones and browsers with this page do.':'')+(wide?' This speed is a loud hiss, whatever the frequency above.':low<15000?' You will hear these tones.':''); $('hint').className=wide||low<15000?'warn':''}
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
  K.queue.push(...readable(t)+'\n'); tell({sent:t.length+1,volume:+S.volume,lowest:+S.lowest,slot:SLOTS[S.pace],stream:+S.pace>=FIRST_STREAM}); step()}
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
  try{await audio(); const b=await small(img,wide,high); let hash=5381; for(const x of b) hash=(hash*33+x)%16777216
    // Letters cannot carry a picture: at their speeds it goes as DQPSK 1/2
    const mode=modeOf(S.pace)??1,count=Math.ceil(b.length/PART)
    for(let i=0;i<count;i++) K.queue.push({frame:Uint8Array.of(PICTURE,hash>>16,hash>>8&255,hash&255,i,count,...b.subarray(i*PART,(i+1)*PART)),label:`[picture ${i+1}/${count}] `,mode,lowest:+S.lowest})
    tell({sentPicture:b.length,frames:count,mode:Ofdm.MODES[mode].name,volume:+S.volume,lowest:+S.lowest}); step()
  }catch(e){tell({error:String(e)}); $('sent').textContent='The picture could not be sent.'}}
$('stop').onclick=()=>{K.queue.length=0; K.stream=null; const old=K.playing,g=K.gain.gain; K.playing=[]; g.setTargetAtTime(0,K.ac.currentTime,.01); setTimeout(()=>{old.forEach(p=>p.s.stop()); K.until=0; g.cancelScheduledValues(0); g.value=level()},80); sent()}
$('text').oninput=()=>S.text=$('text').value
for(const k of ['volume','lowest','pace']) $(k).oninput=()=>{S[k]=+$(k).value; show(); if(k==='volume') K.gain?.gain.setTargetAtTime(level(),K.ac.currentTime,.01)}
got(); show(); sent(); state(); every(step,30); every(flow,33); every(state,200)
