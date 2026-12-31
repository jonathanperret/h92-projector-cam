// Data by sound from 18 to 21.5 kHz: OFDM with differential PSK, for a page and for node. No other file is needed.
//   encode(bytes, rate, {mode}) gives the samples of one frame, peak 1.   new Receiver(rate).add(samples) gives the frames found
// A frame: a chirp upwards of 40 ms; a reference symbol; a header symbol; the payload's symbols. A symbol is 32 ms after a cyclic prefix of 8 ms:
// 111 carriers, 31.25 Hz apart. Each carrier's phase against the symbol before is the data, so no channel estimate is needed. Convolutional code
// K=7 (171, 133), interleaved over the whole payload, decoded by a soft Viterbi decoder. Header: DBPSK, mode, length, CRC-10. Payload: CRC-32
(function(){
const BASE=6000,F0=19750,USEFUL=.032,PREFIX=.008,SYMBOL=USEFUL+PREFIX,CHIRP=.04,RAMP=.001,EARLY=.0015,N=BASE*USEFUL,FIRST=577,CARRIERS=111   // 577 x 31.25 = 18031 Hz to 21469
const HZ=Float64Array.from({length:CARRIERS},(_,k)=>(FIRST+k)/USEFUL)
const MODES=[{name:'DBPSK 1/2',bits:1,keep:[1,1]},{name:'DQPSK 1/2',bits:2,keep:[1,1]},{name:'DQPSK 3/4',bits:2,keep:[1,1,0,1,1,0]}],MOST=2047
// Repeatable random numbers: xorshift
function random(seed){let s=seed; return ()=>{s^=s<<13; s^=s>>>17; s^=s<<5; return s>>>0}}
const permutation=(n,seed)=>{const r=random(seed),p=Uint32Array.from({length:n},(_,i)=>i); for(let i=n-1;i>0;i--){const j=r()%(i+1),t=p[i]; p[i]=p[j]; p[j]=t} return p}
const REFERENCE=(()=>{const r=random(12345); return Uint8Array.from({length:CARRIERS},()=>r()>>>7&3)})()     // quarter turns
const CRC32=Uint32Array.from({length:256},(_,n)=>{for(let i=0;i<8;i++) n=n&1?n>>>1^0xEDB88320:n>>>1; return n>>>0})
const crc32=b=>{let c=~0; for(const x of b) c=c>>>8^CRC32[(c^x)&255]; return ~c>>>0}
const crc10=(v,bits)=>{let c=v<<10; for(let i=bits+9;i>=10;i--) if(c>>>i&1) c^=0x633<<i-10; return c&1023}
const parity=v=>{v^=v>>4; v^=v>>2; return (v^v>>1)&1}
const OUT=Uint8Array.from({length:128},(_,s)=>parity(s&0o171)<<1|parity(s&0o133))       // the newest bit is the highest of the seven
function code(bits,keep){let s=0,i=0; const out=[]; for(const b of [...bits,0,0,0,0,0,0]){const o=OUT[s|b<<6]; s=(s|b<<6)>>1; for(const x of [o>>1,o&1]) if(keep[i++%keep.length]) out.push(x)} return out}
/** soft: positive for 0. Gives n bits */
function viterbi(soft,n,keep){
  const m=n+6,back=new Uint8Array(m*64); let a=new Float64Array(64).fill(-1e30),b=new Float64Array(64),at=0,i=0; a[0]=0
  for(let t=0;t<m;t++){const x=keep[i++%keep.length]?soft[at++]:0,y=keep[i++%keep.length]?soft[at++]:0,g=[x+y,x-y,y-x,-x-y]
    for(let s=0;s<64;s++){const bit=s>>5<<6,p=s<<1&63,u=a[p]+g[OUT[p|bit]],v=a[p|1]+g[OUT[p|1|bit]]; if(v>u){b[s]=v; back[t*64+s]=1} else b[s]=u}
    [a,b]=[b,a]}
  const out=new Uint8Array(m); for(let t=m-1,s=0;t>=0;t--){out[t]=s>>5; s=s<<1&63|back[t*64+s]} return out.subarray(0,n)}
const HEADER={keep:[1,1],order:permutation(CARRIERS,99)}
/** What the length and the mode mean for the payload */
function plan(length,mode){const {bits,keep}=MODES[mode],n=8*length+32,per=keep.reduce((a,b)=>a+b); let coded=Math.floor(2*(n+6)/keep.length)*per; for(let i=0;i<2*(n+6)%keep.length;i++) coded+=keep[i]
  const symbols=Math.ceil(coded/(bits*CARRIERS)); return {bits,keep,n,coded,symbols,room:symbols*bits*CARRIERS}}
const duration=(length,mode)=>CHIRP+(2+plan(length,mode).symbols)*SYMBOL
const toBits=b=>{const r=[]; for(const x of b) for(let i=7;i>=0;i--) r.push(x>>i&1); return r}
/** Quarter turns for each symbol after the reference */
function symbols(bytes,mode){
  const v=mode<<11|bytes.length,word=v<<10|crc10(v,14),head=code(Array.from({length:24},(_,i)=>word>>23-i&1),HEADER.keep),first=new Uint8Array(CARRIERS); HEADER.order.forEach((p,i)=>first[p]=2*head[i%head.length])
  const {bits,keep,symbols,room}=plan(bytes.length,mode),c=crc32(bytes),white=random(777),b=code(toBits([...bytes,c>>>24,c>>>16&255,c>>>8&255,c&255]).map(x=>x^(white()>>>9&1)),keep)
  while(b.length<room) b.push(white()>>>9&1)
  const air=new Uint8Array(room); permutation(room,4242).forEach((p,i)=>air[p]=b[i]); const out=[first]
  for(let s=0;s<symbols;s++) out.push(Uint8Array.from({length:CARRIERS},(_,k)=>{const i=(s*CARRIERS+k)*bits; return bits===1?2*air[i]:[0,1,3,2][air[i]<<1|air[i+1]]}))
  return out}
/** peaks: what the envelope's peaks are clipped to, in dB above its RMS, before the signal is limited to its carriers again */
function encode(bytes,rate,{mode=1,peaks=5}={}){
  if(!(bytes.length<=MOST)||!MODES[mode]) throw new Error('too long, or no such mode')
  const turns=symbols(bytes,mode),now=Uint8Array.from(REFERENCE),all=[Uint8Array.from(now)]; for(const t of turns){t.forEach((q,k)=>now[k]=now[k]+q&3); all.push(Uint8Array.from(now))}
  const M=4*Math.ceil(CARRIERS/2)*2,mid=CARRIERS>>1,cos=Float64Array.from({length:M},(_,i)=>Math.cos(2*Math.PI*i/M)),sin=Float64Array.from({length:M},(_,i)=>Math.sin(2*Math.PI*i/M)),level=Math.sqrt(CARRIERS)*10**(peaks/20)
  const ramp=Math.round(RAMP*rate),length=Math.ceil(duration(bytes.length,mode)*rate)+ramp,out=new Float32Array(length); let highest=0
  const step=HZ.map(f=>2*Math.PI*f/rate)
  all.forEach((q,s)=>{
    const re=Float64Array.from(q,v=>[1,0,-1,0][v]),im=Float64Array.from(q,v=>[0,1,0,-1][v])
    for(let round=0;round<4;round++){const er=new Float64Array(CARRIERS),ei=new Float64Array(CARRIERS); let most=0
      for(let i=0;i<M;i++){let x=0,y=0; for(let k=0;k<CARRIERS;k++){const p=((k-mid)*i%M+M)%M; x+=re[k]*cos[p]-im[k]*sin[p]; y+=re[k]*sin[p]+im[k]*cos[p]}
        const a=Math.hypot(x,y); most=Math.max(most,a); if(a>level){const over=(a-level)/a/M; for(let k=0;k<CARRIERS;k++){const p=((k-mid)*i%M+M)%M; er[k]+=over*(x*cos[p]+y*sin[p]); ei[k]+=over*(y*cos[p]-x*sin[p])}}}
      if(round===3||most<=level){highest=Math.max(highest,most); break}
      for(let k=0;k<CARRIERS;k++){re[k]-=er[k]; im[k]-=ei[k]}}
    // The useful part begins at t0; prefix before, ramps that overlap with the neighbours'
    const t0=CHIRP+s*SYMBOL+PREFIX,from=Math.ceil((t0-PREFIX)*rate),to=Math.min(length,Math.ceil((t0+USEFUL)*rate)+ramp),sum=new Float64Array(to-from)
    for(let k=0;k<CARRIERS;k++){let p=2*Math.PI*HZ[k]*(from/rate-t0),x=re[k]*Math.cos(p)-im[k]*Math.sin(p),y=re[k]*Math.sin(p)+im[k]*Math.cos(p); const c=Math.cos(step[k]),d=Math.sin(step[k])
      for(let i=0;i<sum.length;i++){sum[i]+=x; const z=x*c-y*d; y=x*d+y*c; x=z}}
    for(let i=0;i<sum.length;i++){const e=Math.min(i+.5,sum.length-i-.5)/ramp; out[from+i]+=sum[i]*(e<1?Math.sin(Math.PI/2*e)**2:1)}})
  const n=Math.floor(CHIRP*rate); for(let i=0;i<n;i++){const e=Math.min(i+.5,n-i-.5)/(.005*rate); out[i]+=.95*highest*(e<1?Math.sin(Math.PI/2*e)**2:1)*Math.sin(sweep(i/rate))}
  // The envelope's peak, which may be between two samples
  let most=highest; for(const v of out) most=Math.max(most,Math.abs(v)); return out.map(v=>v/most)}
const sweep=t=>2*Math.PI*(18100*t+3300*t*t/2/CHIRP)

class Receiver{
  constructor(rate){
    this.rate=rate; const gcd=(a,b)=>b?gcd(b,a%b):a,L=this.L=BASE/gcd(rate,BASE),half=this.half=Math.ceil(.0011*rate),beta=8,i0=x=>{let s=1,t=1; for(let k=1;k<30;k++){t*=(x/2/k)**2; s+=t} return s}
    // A low-pass filter of 2.2 ms, flat to 1.8 kHz and closed from 4.1 kHz on, turned to the band's middle; one for each place between two samples
    this.filters=Array.from({length:L},(_,l)=>{const f=l*rate/BASE%1,h=new Float64Array(4*half); for(let i=0;i<2*half;i++){const t=i-half+1-f,w=1-(t/half)**2,x=2*2950/rate*t,g=w<=0?0:2*2*2950/rate*(x?Math.sin(Math.PI*x)/(Math.PI*x):1)*i0(beta*Math.sqrt(w))/i0(beta),p=-2*Math.PI*F0*t/rate; h[2*i]=g*Math.cos(p); h[2*i+1]=g*Math.sin(p)} return h})
    this.input=new Float32Array(4*half+rate); this.have=0; this.gone=0; this.made=0                // samples kept, samples dropped before them, baseband samples made
    this.re=new Float64Array(BASE*4); this.im=new Float64Array(BASE*4); this.kept=0; this.energy=0; this.waiting=[]; this.best=null
    const n=this.n=CHIRP*BASE; this.tr=new Float64Array(n); this.ti=new Float64Array(n); let power=0
    for(let i=0;i<n;i++){const t=i/BASE,e=Math.min(i+.5,n-i-.5)/(.005*BASE),g=e<1?Math.sin(Math.PI/2*e)**2:1,p=sweep(t)-2*Math.PI*F0*t; this.tr[i]=g*Math.cos(p); this.ti[i]=g*Math.sin(p); power+=g*g}
    this.power=power}
  /** The frames that end in these samples: {bytes, mode, right (its CRC), snr in dB, corrected, coded, ppm, end: seconds of sound since the start}.
   *  Of a frame whose header is damaged only the SNR is known: mode is null */
  add(samples){const out=[]
    for(let at=0;at<samples.length;){const part=samples.subarray(at,at+4096); at+=part.length
      if(this.have+part.length>this.input.length){const drop=Math.max(0,Math.floor(this.made*this.rate/BASE)-this.half-this.gone); this.input.copyWithin(0,drop,this.have); this.have-=drop; this.gone+=drop}
      this.input.set(part,this.have); this.have+=part.length; this.down(out)}
    return out}
  down(out){
    const {half,input}=this
    for(;;){const n=this.made,at=Math.floor(n*this.rate/BASE+1e-9),from=at-half+1-this.gone; if(from+2*half>this.have) break
      const h=this.filters[n%this.L]; let x=0,y=0; for(let i=Math.max(0,-from);i<2*half;i++){const v=input[from+i]; x+=v*h[2*i]; y+=v*h[2*i+1]}
      const p=-2*Math.PI*(F0/BASE*n%1),c=Math.cos(p),d=Math.sin(p),q=n-this.kept; if(q>=this.re.length) this.forget()
      this.re[n-this.kept]=x*c-y*d; this.im[n-this.kept]=x*d+y*c; this.made++; this.look(n); for(const w of [...this.waiting]) if(this.made>=w.need) this.attempt(w,out)}}
  /** Keeps what a frame that has begun still needs */
  forget(){const from=Math.min(this.made-2*this.n,...this.waiting.map(w=>w.at-10)),k=Math.max(0,from-this.kept),n=this.made-this.kept
    if(k<BASE){for(const a of ['re','im']){const b=new Float64Array(2*this.re.length); b.set(this[a]); this[a]=b}} else{this.re.copyWithin(0,k,n); this.im.copyWithin(0,k,n); this.kept+=k}}
  /** The chirp: how much of the power of the last 40 ms is one */
  look(now){
    const {n,re,im,tr,ti}=this,o=now-n+1-this.kept; if(o<0) return
    this.energy+=re[o+n-1]**2+im[o+n-1]**2; if(o>0) this.energy-=re[o-1]**2+im[o-1]**2; if(now%BASE===0){this.energy=0; for(let i=0;i<n;i++) this.energy+=re[o+i]**2+im[o+i]**2}
    let x=0,y=0; for(let i=0;i<n;i++){const a=re[o+i],b=im[o+i]; x+=a*tr[i]+b*ti[i]; y+=b*tr[i]-a*ti[i]}
    const share=(x*x+y*y)/(this.power*this.energy+1e-30),b=this.best
    if(share>.1&&(!b||share>b.share)) this.best={share,at:now-n+1}
    else if(b&&now>b.at+n+60){this.best=null; this.waiting.push({at:b.at,need:b.at+Math.ceil((CHIRP+2*SYMBOL)*BASE)+8,share:b.share})}}
  /** The carriers of symbol s after the chirp, for a clock that is off by `off`: the window turns with it, and moves with it */
  carriers(at,s,off){
    const t=at/BASE+(CHIRP+s*SYMBOL+PREFIX-EARLY)*(1+off),i0=Math.round(t*BASE),late=i0/BASE-t,yr=new Float64Array(CARRIERS),yi=new Float64Array(CARRIERS),zr=new Float64Array(N),zi=new Float64Array(N)
    for(let i=0;i<N;i++){const p=2*Math.PI*F0*off*(i0+i-at)/BASE,c=Math.cos(p),d=Math.sin(p),x=this.re[i0+i-this.kept],y=this.im[i0+i-this.kept]; zr[i]=x*c-y*d; zi[i]=x*d+y*c}
    for(let k=0;k<CARRIERS;k++){const w=2*Math.PI*(HZ[k]-F0)/BASE,c=Math.cos(w),d=-Math.sin(w); let x=1,y=0,a=0,b=0
      for(let i=0;i<N;i++){a+=zr[i]*x-zi[i]*y; b+=zr[i]*y+zi[i]*x; const z=x*c-y*d; y=x*d+y*c; x=z}
      // The start of the window, against the start of the symbol, in the band's own frequency
      const p=-2*Math.PI*((HZ[k]-F0)*late-F0*s*SYMBOL%1),e=Math.cos(p),f=Math.sin(p); yr[k]=a*e-b*f; yi[k]=a*f+b*e}
    return [yr,yi]}
  /** 1 if the first symbol is the reference: without its phases, neighbouring carriers differ little. 0.1 or so for any other sound */
  likeness(at){const [x,y]=this.carriers(at,0,0); let re=0,im=0,u=0,v=0
    for(let k=0;k<CARRIERS;k++){const q=REFERENCE[k],c=[1,0,-1,0][q],d=[0,1,0,-1][q],r=Math.hypot(x[k],y[k])+1e-30,a=(x[k]*c+y[k]*d)/r,b=(y[k]*c-x[k]*d)/r; if(k){re+=a*u+b*v; im+=b*u-a*v} u=a; v=b}
    return Math.hypot(re,im)/(CARRIERS-1)}
  /** Clock offset from the phases between symbols, of which the data are removed by a power: 2 for DBPSK, 4 for DQPSK */
  offset(pairs,power,most){let best=0,top=-1; const list=[]
    for(const [a,b] of pairs) for(let k=0;k<CARRIERS;k++){let x=b[0][k]*a[0][k]+b[1][k]*a[1][k],y=b[1][k]*a[0][k]-b[0][k]*a[1][k]; const r=Math.hypot(x,y)+1e-30,p=Math.atan2(y,x)*power; list.push([Math.sqrt(r)*Math.cos(p),Math.sqrt(r)*Math.sin(p),2*Math.PI*HZ[k]*SYMBOL*power])}
    const score=e=>{let x=0; for(const [a,b,w] of list) x+=a*Math.cos(w*e)+b*Math.sin(w*e); return x}
    for(let i=-40;i<=40;i++){const v=score(i/40*most); if(v>top){top=v; best=i/40*most}} let d=most/40; for(let i=0;i<12;i++){d/=2; for(const e of [best-d,best+d]){const v=score(e); if(v>top){top=v; best=e}}} return -best}
  /** Soft bits, positive for 0, of the differences between symbols; noise of each carrier from the distance to the decisions */
  soften(all,bits,off,gain){const pairs=all.length-1,z=[],noise=new Float64Array(CARRIERS),power=new Float64Array(CARRIERS); let total=0,signal=0
    for(let s=1;s<=pairs;s++){const [a,b]=[all[s-1],all[s]],u=new Float64Array(CARRIERS),v=new Float64Array(CARRIERS); z.push([u,v])
      for(let k=0;k<CARRIERS;k++){const p=2*Math.PI*HZ[k]*SYMBOL*off,c=Math.cos(p),d=Math.sin(p),x=b[0][k]*c-b[1][k]*d,y=b[0][k]*d+b[1][k]*c; u[k]=x*a[0][k]+y*a[1][k]; v[k]=y*a[0][k]-x*a[1][k]
        const q=bits===1?(u[k]>0?0:2):Math.abs(u[k])>Math.abs(v[k])?(u[k]>0?0:2):v[k]>0?1:3,C=[1,0,-1,0][q],S=[0,1,0,-1][q],ex=x-(a[0][k]*C-a[1][k]*S),ey=y-(a[0][k]*S+a[1][k]*C)
        noise[k]+=(ex*ex+ey*ey)/2; power[k]+=(x*x+y*y+a[0][k]**2+a[1][k]**2)/2}}
    for(let k=0;k<CARRIERS;k++) total+=noise[k]/pairs/CARRIERS
    const soft=new Float64Array(pairs*bits*CARRIERS)
    for(let k=0;k<CARRIERS;k++){const n=(noise[k]+4*total)/(pairs+4)+1e-30,h=Math.max(.05*n,power[k]/pairs-n),g=1/(n+n*n/2/h); signal+=Math.max(0,power[k]/pairs-noise[k]/pairs)
      for(let s=0;s<pairs;s++){const i=(s*CARRIERS+k)*bits,u=z[s][0][k]*g,v=z[s][1][k]*g; if(bits===1) soft[i]=2*u; else{soft[i]=u+v; soft[i+1]=u-v}}}
    return {soft,snr:10*Math.log10(signal/CARRIERS/(total+1e-30)+1e-3)}}
  attempt(w,out){
    if(w.length===undefined){
      const like=this.likeness(w.at); if(like<.25){this.waiting.splice(this.waiting.indexOf(w),1); return}
      let off=0,a,b; for(let i=0;i<3;i++){a=this.carriers(w.at,0,off); b=this.carriers(w.at,1,off); off+=this.offset([[a,b]],2,i?6e-5:3e-4)}
      const {soft,snr}=this.soften([this.carriers(w.at,0,off),this.carriers(w.at,1,off)],1,0),sum=new Float64Array(60); HEADER.order.forEach((p,i)=>sum[i%60]+=soft[p])
      const word=viterbi(sum,24,HEADER.keep).reduce((r,x)=>r<<1|x,0),v=word>>>10,mode=v>>>11,length=v&2047
      if((word&1023)!==crc10(v,14)||!MODES[mode]){this.waiting.splice(this.waiting.indexOf(w),1); if(like>.35) out.push({bytes:new Uint8Array(0),mode:null,name:null,right:false,snr,corrected:0,coded:0,ppm:off*1e6,end:w.need/BASE}); return}
      Object.assign(w,{length,mode,off,plan:plan(length,mode)}); w.need=w.at+Math.ceil((CHIRP+(2+w.plan.symbols)*SYMBOL)*(1+3e-4)*BASE)+8; return}
    const {bits,keep,n,coded,symbols}=w.plan; let {off}=w,all
    // Longer frames tell the clock better: the first symbols, then all
    for(const part of [Math.min(symbols,12),symbols]){all=Array.from({length:part+2},(_,s)=>this.carriers(w.at,s,off)); off+=this.offset(all.slice(1).map((b,i)=>[all[i],b]).slice(bits===1?0:1),2*bits,5e-5)}
    all=Array.from({length:symbols+1},(_,s)=>this.carriers(w.at,s+1,off)); const {soft,snr}=this.soften(all,bits,0),order=permutation(soft.length,4242),line=Float64Array.from({length:coded},(_,i)=>soft[order[i]])
    const got=viterbi(line,n,keep),again=code(got,keep),white=random(777),bytes=new Uint8Array(n/8); let corrected=0; again.forEach((x,i)=>corrected+=x!==+(line[i]<0)); got.forEach((x,i)=>bytes[i>>3]|=(x^(white()>>>9&1))<<7-i%8)
    const body=bytes.slice(0,w.length),right=crc32(body)===(bytes[w.length]<<24|bytes[w.length+1]<<16|bytes[w.length+2]<<8|bytes[w.length+3])>>>0
    this.waiting=this.waiting.filter(q=>q!==w&&!(right&&q.at<w.need-60)); if(right&&this.best?.at<w.need-60) this.best=null
    out.push({bytes:body,mode:w.mode,name:MODES[w.mode].name,right,snr,corrected,coded,ppm:off*1e6,end:w.need/BASE})}}
const api={encode,Receiver,MODES,duration}
if(typeof module!=='undefined') module.exports=api; else globalThis.Ofdm=api
})()
