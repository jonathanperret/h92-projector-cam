// node tools/letters/phone/test.js : the sender into the decoder, with noise, an echo, a clock error and a random start
const {LETTERS,lines,Decoder,samples,streamed,probe,Distortion,clean,PERIOD}=require('./decoder.js')
let seed=7; const random=()=>(seed=(seed*1103515245+12345)%2147483648)/2147483648
const gauss=()=>Math.sqrt(-2*Math.log(random()+1e-12))*Math.cos(2*Math.PI*random())
function run(text,lowest,slot,rate,level,clock=1,delay=.012,stream=false){
  const parts=stream?[...text].map((c,i)=>streamed(c,i&&5*i+6,lowest,rate*clock,slot)):[...text].map(c=>samples(c,lowest,rate*clock,slot)),n=parts.reduce((a,p)=>a+p.length,0),lead=Math.round(rate*(1.8+random()*.05)),x=new Float32Array(lead+n+rate*1.3|0)
  let at=lead; for(const p of parts){for(let i=0;i<p.length;i++){x[at+i]+=p[i]*level; const e=at+i+Math.round(delay*rate); if(e<x.length) x[e]+=p[i]*level*.4} at+=p.length}
  for(let i=0;i<x.length;i++) x[i]+=gauss()*.001
  const d=new Decoder(rate); let r=[]; for(let i=0;i<x.length;i+=960) r.push(...d.add(x.subarray(i,i+960))); return r.filter(h=>!h.lost)}
const all=LETTERS.replace('\n',''),started=Date.now(); let bad=0
// The level of a tone over noise of .001 a sample: dB in 40 Hz
const level=dB=>Math.sqrt(2*10**(dB/10)*.001**2*40/24000)
for(const [name,text,low,slot,rate,dB,clock] of [['every letter',all,18187.5,.03,48000,20,1],['20 ms','HELLO WORLD 123',18187.5,.02,48000,24,1],['15 ms',all,18187.5,.015,48000,27,1],['10 ms',all,18187.5,.01,48000,30,1],['5 ms',all,18187.5,.005,48000,36,1],['slowest','HELLO',18187.5,.12,48000,12,1],['lowest',"HELLO 123",3187.5,.06,48000,40,1],['44100','HELLO WORLD',18187.5,.06,44100,16,1],['clock +200 ppm','HELLO WORLD',17437.5,.04,48000,18,1.0002]]){
  const h=run(text,low,slot,rate,level(dB),clock),got=h.map(l=>l.letter??'#').join(''),right=got===text&&h.every(l=>l.lowest===low&&l.slot===slot*1000)
  bad+=!right; console.log(right?'right':'WRONG',name,`${dB} dB, heard as ${h[0]?.above} dB`,right?'':JSON.stringify(got))}
// Echoes of many delays, at each speed; and a slow text after a fast one
for(const slot of [.03,.015,.01,.005]) for(const delay of [.004,.008,.018,.03]){const h=run('THE 7 FOXES? A&B',18187.5,slot,48000,level(30+(slot<.01?6:0)),1,delay),got=h.map(l=>l.letter??'#').join('')
  if(got!=='THE 7 FOXES? A&B'){console.log('  echo',delay*1000,'ms, slots of',slot*1000,'ms:',JSON.stringify(got)); bad+=h.some((l,i)=>l.letter&&!'THE 7 FOXES? A&B'.includes(l.letter))}}
for(const slot of [.01,.005]) for(const delay of [.004,.008,.012,.018]){const text='THE 7 FOXES? A&B PACK MY BOX WITH FIVE DOZEN JUGS 0123456789\n',h=run(text,18187.5,slot,48000,level(slot<.01?36:30),1.0001,delay,true),got=h.map(l=>l.letter??'#').join(''),off=[...text].filter((c,i)=>got[i]!==c).length
  console.log(off?'  off by '+off:'right','stream,',slot*1000,'ms, echo',delay*1000,'ms',off?JSON.stringify(got):''); bad+=off>6}
// The test for distortion: a loudspeaker that is clean or not, in a silent room and with somebody talking in it
for(const band of [[18000,21500],[3000,21500]]) for(const talk of [0,1]) for(const [cube,wanted] of [[0,true],[.6,false]]){const p=probe(48000,band),d=new Distortion(p); let phase=0,verdict=null
  for(let i=0;d.count<32&&!(d.count>=8&&(verdict=clean(d.result()))!==null);){const x=new Float32Array(960); for(let j=0;j<960;j++,i++){const v=p.x[i%PERIOD]; let e=gauss()*.002; phase+=2*Math.PI*(140+30*Math.sin(i/9000))/48000
    if(talk) for(let h=1;h<12;h++) e+=Math.sin(h*phase)/h*.1*(1+Math.sin(i/4000)); x[j]=.3*(v-cube*v*v*v)+e} d.add(x)}
  const right=verdict===wanted; bad+=!right; console.log(right?'right':'WRONG',`${cube?'distorted':'clean'} loudspeaker${talk?', talk':''}, from ${band[0]/1000} kHz:`,verdict,d.count,'periods')}
// A stream that breaks off for 120 ms, just at the end of a line: the lines after it arrive
{const text=lines('THE 7 FOXES PACK MY BOX WITH FIVE DOZEN JUGS OF WATER AND GO HOME BY THE LAST TRAIN'),parts=[]; let n=0,at=0,end=0; for(const c of text+'\n'){const p=streamed(c,n,18187.5,48000,.005); parts.push(p); at+=p.length; if(c==='\n') end||=at; n=c==='\n'?0:n+(n?5:11)}
  const x=new Float32Array(at+48000*3); at=86400; for(const p of parts){x.set(p,at); at+=p.length} x.fill(0,86400+end-5760,86400+end); for(let i=0;i<x.length;i++) x[i]=x[i]*level(40)+gauss()*.001
  const d=new Decoder(48000),h=[]; for(let i=0;i<x.length;i+=960) h.push(...d.add(x.subarray(i,i+960))); const got=h.filter(l=>!l.lost).map(l=>l.letter??'#').join(''),right=text.split('\n').slice(1).every(l=>got.includes(l)); bad+=!right; console.log(right?'right':'WRONG','a stream with a gap at the end of a line:',JSON.stringify(got))}
const none=run('',18187.5,.06,48000,0).length; const d=new Decoder(48000); let n=0; const t=Date.now(); for(let i=0;i<750;i++) n+=d.add(Float32Array.from({length:960},()=>gauss()*.001)).length
bad+=n+none>0; console.log(n+none?'WRONG':'right','noise alone, 15 s:',n,'letters;',`${Date.now()-t} ms for it`); console.log(bad?'FAIL':'PASS',Date.now()-started,'ms'); process.exit(bad?1:0)
