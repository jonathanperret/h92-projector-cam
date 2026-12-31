// node tools/modem/test_ofdm.js [sweep] : ofdm.js with noise, echoes, another clock, soft clipping and a dead zone; with `sweep`, the SNR that each mode needs
const path=require('path'),O=require('../letters/phone/ofdm.js')
let seed=5; const random=()=>(seed=(Math.imul(seed,1103515245)+12345)>>>0)/4294967296,gauss=()=>Math.sqrt(-2*Math.log(random()+1e-12))*Math.cos(2*Math.PI*random())
const bytes=n=>Uint8Array.from({length:n},()=>random()*256),same=(a,b)=>a.length===b.length&&a.every((x,i)=>x===b[i])
/** The air: the direct sound, one echo of -6 dB after 0.7 ms, a tail of `tail` ms (RMS) and as strong as `wet`, one of -16 dB at 11.7 ms. SNR in the 3.5 kHz of the band */
function air(x,rate,{snr=20,wet=.2,tail=3,clip=0,dead=0,lead=.3}={}){
  if(dead) x=x.map(v=>Math.sign(v)*Math.max(0,Math.abs(v)-dead)); if(clip) x=x.map(v=>clip*Math.tanh(v/clip))
  const n=Math.round((lead+.15)*rate)+x.length,y=new Float32Array(n),l=Math.round(lead*rate),paths=[[0,1],[.7,.5*(random()<.5?-1:1)],[11.7,.16]]
  for(let i=0;i<30;i++){const d=random()*tail*4; paths.push([d,Math.sqrt(wet/30*4*Math.exp(-d/tail))*gauss()])}
  for(const [ms,g] of paths){const d=l+Math.round(ms/1000*rate); for(let i=0;i<x.length&&d+i<n;i++) y[d+i]+=g*x[i]}
  let p=0; for(let i=l;i<l+x.length;i++) p+=y[i]*y[i]; const noise=Math.sqrt(p/x.length/10**(snr/10)*rate/2/3500); for(let i=0;i<n;i++) y[i]+=noise*gauss(); return y}
const run=(x,rate)=>{const R=new O.Receiver(rate),r=[]; for(let i=0;i<x.length;i+=960) r.push(...R.add(x.subarray(i,i+960))); return r}
function lost(mode,length,snr,tries,more={}){let bad=0,seen=0; for(let t=0;t<tries;t++){const b=bytes(length),r=run(air(O.encode(b,48000*(1+(more.ppm||0)*1e-6),{mode}),48000,{snr,...more}),48000).filter(f=>f.right); bad+=!(r.length===1&&same(r[0].bytes,b)); seen+=r[0]?.snr||0} return [bad/tries,seen/tries]}
if(process.argv[2]==='sweep'){
  for(const length of [30,500]) for(let mode=0;mode<O.MODES.length;mode++){const rate=8*length/O.duration(length,mode); console.log(O.MODES[mode].name,length,'bytes',O.duration(length,mode).toFixed(2),'s',Math.round(rate),'bit/s:',(length>100?[4,5,6,7,8,9,10,11,12,13]:[2,3,4,5,6,7,8,9,10,11,12,14]).map(s=>s+' dB '+Math.round(100*lost(mode,length,s,length>100?10:40,{ppm:100})[0])+' %').join(', '))}
  process.exit()}
const started=Date.now(); let failed=0
const check=(name,good,more='')=>{failed+=!good; console.log(good?'right':'WRONG',name,more)}
for(const rate of [48000,44100]) for(let mode=0;mode<3;mode++) for(const ppm of [-200,200]){const b=bytes(60),r=run(air(O.encode(b,rate*(1+ppm*1e-6),{mode}),rate,{snr:16}),rate); check(`${O.MODES[mode].name}, ${rate}, ${ppm} ppm`,r.length===1&&r[0].right&&same(r[0].bytes,b),r[0]&&`${r[0].snr.toFixed(1)} dB, ${r[0].corrected} of ${r[0].coded} corrected, ${r[0].ppm.toFixed(0)} ppm`)}
for(const [name,mode,more] of [['soft clipping',2,{clip:.5,snr:25}],['a dead zone, 15 % of the peak',1,{dead:.15,snr:25}],['long echoes, 6 ms RMS and as strong as the direct sound',0,{wet:1,tail:6,snr:20}]]){const [l,s]=lost(mode,100,more.snr,4,more); check(name,!l,`${O.MODES[mode].name}, ${s.toFixed(1)} dB in the receiver`)}
{const text='Ünïcode, 1000 bytes: '+'à la carte. '.repeat(75),b=new TextEncoder().encode(text),r=run(air(O.encode(b,48000*1.0002,{mode:2}),48000,{snr:18}),48000); check(`${b.length} bytes`,r.length===1&&r[0].right&&new TextDecoder().decode(r[0].bytes)===text)}
{const a=bytes(20),b=bytes(0),x=O.encode(a,48000),y=O.encode(b,48000,{mode:0}),z=new Float32Array(x.length+y.length); z.set(x); z.set(y,x.length); const r=run(air(z,48000,{snr:15}),48000); check('two frames without a pause, one empty',r.length===2&&same(r[0].bytes,a)&&r[1].right&&!r[1].bytes.length)}
{const r=[]; for(let i=0;i<3;i++){const b=bytes(40),x=O.encode(b,48000); for(let j=0;j<x.length/4;j++) x[x.length-1-j]=gauss()*.2; r.push(...run(air(x,48000),48000))} check('damaged frames are told',r.length===3&&r.every(f=>!f.right))}
{const x=Float32Array.from({length:480000},()=>gauss()*.001),t=process.hrtime.bigint(),r=run(x,48000),ms=Number(process.hrtime.bigint()-t)/1e6; check('10 s of noise',!r.length&&ms<1500,`${ms.toFixed(0)} ms for it`)}
{const X=new Float32Array(192000); let at=0,n=0; while(at<150000){const f=O.encode(bytes(100),48000,{mode:n++%3}); X.set(f.subarray(0,X.length-at),at); at+=f.length} const x=air(X,48000,{snr:20}),t=process.hrtime.bigint(),r=run(x,48000),ms=Number(process.hrtime.bigint()-t)/1e6; check('4 s full of frames',r.filter(f=>f.right).length>=n-1&&ms<1200,`${r.length} frames, ${ms.toFixed(0)} ms for it`)}
// Nothing audible: below 16 kHz, by a sum of Hann windows of 20 ms
{const x=O.encode(bytes(60),48000),n=960; let low=0,all=0; for(let a=0;a+n<=x.length+n;a+=n/2){for(const [from,to,add] of [[200,16000,1],[17000,22500,0]]) for(let f=from;f<to;f+=100){let re=0,im=0; for(let i=0;i<n;i++){const v=(x[a+i-n/2]||0)*(.5-.5*Math.cos(2*Math.PI*(i+.5)/n)),p=2*Math.PI*f*i/48000; if(!v) continue; re+=v*Math.cos(p); im+=v*Math.sin(p)} if(add) low=Math.max(low,re*re+im*im); else all=Math.max(all,re*re+im*im)}} check('below 16 kHz',10*Math.log10(low/all)<-55,`${(10*Math.log10(low/all)).toFixed(0)} dB at most in 50 Hz, at every 100 Hz, against the strongest in the band`)}
// Other places, found without being told; the lowest tone for letters names them
for(const [i,rate,mode,length] of [[1,48000,1,60],[7,44100,1,60],[13,48000,0,60],[20,48000,1,500],[20,44100,0,60]]){const lowest=18187.5-750*i,b=bytes(length),r=run(air(O.encode(b,rate*1.0002,{mode,lowest}),rate,{snr:16}),rate); check(`from ${O.band(lowest)[0]/1000} kHz, ${rate}`,r.length===1&&r[0].right&&same(r[0].bytes,b)&&r[0].lowest===lowest,r[0]&&`${r[0].lowest} Hz, ${r[0].ppm.toFixed(0)} ppm`)}
const file=path.join(__dirname,'../letters/phone/decoder.js')
{const L=require(path.resolve(file)); let x=[],n=0
  for(let i=0;i<4;i++) x.push(...O.encode(bytes(150),48000,{mode:i%3,lowest:18187.5-4500*i}),...new Float32Array(9600)); let y=air(Float32Array.from(x),48000,{snr:25,lead:1.7}),d=new L.Decoder(48000),r=[]; for(let i=0;i<y.length;i+=960) r.push(...d.add(y.subarray(i,i+960))); check('frames are no letters',!r.length,`${r.length} letters`)
  for(const [slot,low] of [[.06,18187.5],[.03,10687.5],[.015,3187.5],[.01,17437.5],[.005,6187.5]]){x=[]; for(const c of 'THE QUICK FOX 123') x.push(...L.samples(c,low,48000,slot)); if(slot<.02) for(const [i,c] of [...'THE QUICK FOX 123\n'].entries()) x.push(...L.streamed(c,i&&5*i+6,low,48000,slot)); n+=run(air(Float32Array.from(x),48000,{snr:25}),48000).length} check('letters are no frames',!n)}
console.log(failed?'FAIL':'PASS',Date.now()-started,'ms'); process.exit(failed?1:0)
