// node tools/letters/phone/test.js : the sender into the decoder, with noise, an echo, a clock error and a random start
const {LETTERS,Decoder,samples}=require('./decoder.js')
let seed=7; const random=()=>(seed=(seed*1103515245+12345)%2147483648)/2147483648
const gauss=()=>Math.sqrt(-2*Math.log(random()+1e-12))*Math.cos(2*Math.PI*random())
function run(text,lowest,slot,rate,level,clock=1){
  const parts=[...text].map(c=>samples(c,lowest,rate*clock,slot)),n=parts.reduce((a,p)=>a+p.length,0),lead=Math.round(rate*(1.8+random()*.05)),x=new Float32Array(lead+n+rate/2|0)
  let at=lead; for(const p of parts){for(let i=0;i<p.length;i++){x[at+i]+=p[i]*level; const e=at+i+Math.round(.012*rate); if(e<x.length) x[e]+=p[i]*level*.4} at+=p.length}
  for(let i=0;i<x.length;i++) x[i]+=gauss()*.001
  const d=new Decoder(rate); let r=[]; for(let i=0;i<x.length;i+=960) r.push(...d.add(x.subarray(i,i+960))); return r}
const all=LETTERS.replace('\n',''),started=Date.now(); let bad=0
// The level of a tone over noise of .001 a sample: dB in 40 Hz
const level=dB=>Math.sqrt(2*10**(dB/10)*.001**2*40/24000)
for(const [name,text,low,slot,rate,dB,clock] of [['every letter',all,18187.5,.06,48000,16,1],['fastest',all,18187.5,.03,48000,20,1],['slowest','HELLO',18187.5,.12,48000,12,1],['lowest',"HELLO 123",3187.5,.06,48000,40,1],['44100','HELLO WORLD',18187.5,.06,44100,16,1],['clock +200 ppm','HELLO WORLD',17437.5,.04,48000,18,1.0002]]){
  const h=run(text,low,slot,rate,level(dB),clock),got=h.map(l=>l.letter??'#').join(''),right=got===text&&h.every(l=>l.lowest===low&&l.slot===slot*1000)
  bad+=!right; console.log(right?'right':'WRONG',name,`${dB} dB, heard as ${h[0]?.above} dB`,right?'':JSON.stringify(got))}
const none=run('',18187.5,.06,48000,0).length; const d=new Decoder(48000); let n=0; const t=Date.now(); for(let i=0;i<1500;i++) n+=d.add(Float32Array.from({length:960},()=>gauss()*.001)).length
bad+=n+none>0; console.log(n+none?'WRONG':'right','noise alone, 30 s:',n,'letters;',`${Date.now()-t} ms for it`); console.log(bad?'FAIL':'PASS',Date.now()-started,'ms'); process.exit(bad?1:0)
