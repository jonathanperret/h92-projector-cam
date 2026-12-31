// Data by sound: OFDM with differential PSK in 3.5 kHz, at one of 21 places from 3 to 21.5 kHz, for a page and for node. No other file is needed.
//   encode(bytes, rate, {mode, lowest}) gives the samples of one frame, peak 1.   new Receiver(rate).add(samples) gives the frames found
// A frame: a chirp upwards of 40 ms; a reference symbol; a header symbol; the payload's symbols. A symbol is 32 ms after a cyclic prefix of 8 ms:
// 111 carriers, 31.25 Hz apart. Each carrier's phase against the symbol before is the data, so no channel estimate is needed. Convolutional code
// K=7 (171, 133), interleaved over the whole payload, decoded by a soft Viterbi decoder. Header: DBPSK, mode, length, CRC-10. Payload: CRC-32
// A wide mode has the same chirp, reference and header; then a reference and the payload on 591 carriers from 3 to 21.5 kHz, whatever the place
(function(){
const BASE=6000,F0=19750,USEFUL=.032,PREFIX=.008,SYMBOL=USEFUL+PREFIX,CHIRP=.04,RAMP=.001,EARLY=.0015,N=BASE*USEFUL,FIRST=577,CARRIERS=111   // 577 x 31.25 = 18031 Hz to 21469, at the highest place
// The places, 750 Hz or 24 carriers apart, named by their lowest tone for letters (decoder.js): the band begins 187.5 Hz below. `down` is what is taken from every frequency
const LOWEST=18187.5,STEP=750,PLACES=Array.from({length:21},(_,i)=>{const down=i*STEP; return {i,down,lowest:LOWEST-down,mid:F0-down,hz:Float64Array.from({length:CARRIERS},(_,k)=>(FIRST+k)/USEFUL-down)}})
/** The place of a lowest tone, to the nearest */
const placeOf=lowest=>PLACES[Math.max(0,Math.min(PLACES.length-1,Math.round((LOWEST-lowest)/STEP)))]
const WIDE=Float64Array.from({length:591},(_,k)=>(97+k)/USEFUL),FINE=2048      // points of a wide symbol, 64000 a second
const band=(lowest,mode)=>{const hz=MODES[mode]?.wide?WIDE:placeOf(lowest).hz; return [hz[0]-.5/USEFUL,hz[hz.length-1]+.5/USEFUL]}
const MODES=[{name:'DBPSK 1/2',bits:1,keep:[1,1]},{name:'DQPSK 1/2',bits:2,keep:[1,1]},{name:'DQPSK 3/4',bits:2,keep:[1,1,0,1,1,0]},{name:'D8PSK 3/4',bits:3,keep:[1,1,0,1,1,0]},
  {name:'DQPSK 1/2 wide',bits:2,keep:[1,1],wide:true},{name:'DQPSK 3/4 wide',bits:2,keep:[1,1,0,1,1,0],wide:true}],MOST=2047,FOLLOW=3
// The turn of a carrier, in eighths, for the bits that it carries: neighbours differ in one bit
const TURNS=[,[0,4],[0,2,6,4],[0,1,3,2,7,6,4,5]],COS=Float64Array.from({length:8},(_,i)=>[1,Math.SQRT1_2,0,-Math.SQRT1_2,-1,-Math.SQRT1_2,0,Math.SQRT1_2][i]),SIN=COS.map((_,i)=>COS[i+6&7])
// Repeatable random numbers: xorshift
function random(seed){let s=seed; return ()=>{s^=s<<13; s^=s>>>17; s^=s<<5; return s>>>0}}
const permutation=(n,seed)=>{const r=random(seed),p=Uint32Array.from({length:n},(_,i)=>i); for(let i=n-1;i>0;i--){const j=r()%(i+1),t=p[i]; p[i]=p[j]; p[j]=t} return p}
const REFERENCE=(()=>{const r=random(12345); return Uint8Array.from({length:CARRIERS},()=>2*(r()>>>7&3))})(),WIDE_REFERENCE=(()=>{const r=random(54321); return Uint8Array.from({length:WIDE.length},()=>2*(r()>>>7&3))})()     // eighths of a turn, as all that follow
const CRC32=Uint32Array.from({length:256},(_,n)=>{for(let i=0;i<8;i++) n=n&1?n>>>1^0xEDB88320:n>>>1; return n>>>0})
const crc32=b=>{let c=~0; for(const x of b) c=c>>>8^CRC32[(c^x)&255]; return ~c>>>0}
const crc10=(v,bits)=>{let c=v<<10; for(let i=bits+9;i>=10;i--) if(c>>>i&1) c^=0x633<<i-10; return c&1023}
const parity=v=>{v^=v>>4; v^=v>>2; return (v^v>>1)&1}
const OUT=Uint8Array.from({length:128},(_,s)=>parity(s&0o171)<<1|parity(s&0o133))       // the newest bit is the highest of the seven
function code(bits,keep){let s=0,i=0; const out=[]; for(const b of [...bits,0,0,0,0,0,0]){const o=OUT[s|b<<6]; s=(s|b<<6)>>1; for(const x of [o>>1,o&1]) if(keep[i++%keep.length]) out.push(x)} return out}
/** soft: positive for 0. Gives n bits */
function* viterbiParts(soft,n,keep){
  const m=n+6,back=new Uint8Array(m*64); let a=new Float64Array(64).fill(-1e30),b=new Float64Array(64),at=0,i=0; a[0]=0
  for(let t=0;t<m;t++){if(t%1000===999) yield; const x=keep[i++%keep.length]?soft[at++]:0,y=keep[i++%keep.length]?soft[at++]:0,g=[x+y,x-y,y-x,-x-y]
    for(let s=0;s<64;s++){const bit=s>>5<<6,p=s<<1&63,u=a[p]+g[OUT[p|bit]],v=a[p|1]+g[OUT[p|1|bit]]; if(v>u){b[s]=v; back[t*64+s]=1} else b[s]=u}
    [a,b]=[b,a]}
  const out=new Uint8Array(m); for(let t=m-1,s=0;t>=0;t--){out[t]=s>>5; s=s<<1&63|back[t*64+s]} return out.subarray(0,n)}
const viterbi=(...a)=>{for(const v=viterbiParts(...a);;){const {done,value}=v.next(); if(done) return value}}
const HEADER={keep:[1,1],order:permutation(CARRIERS,99)}
/** What the length and the mode mean for the payload */
function plan(length,mode){const {bits,keep,wide}=MODES[mode],each=bits*(wide?WIDE.length:CARRIERS),n=8*length+32,per=keep.reduce((a,b)=>a+b); let coded=Math.floor(2*(n+6)/keep.length)*per; for(let i=0;i<2*(n+6)%keep.length;i++) coded+=keep[i]
  const symbols=Math.ceil(coded/each); return {bits,keep,n,coded,symbols,room:symbols*each,first:wide?2:1}}      // first: the symbol before the payload, its reference
const duration=(length,mode)=>{const {first,symbols}=plan(length,mode); return CHIRP+(1+first+symbols)*SYMBOL}
const toBits=b=>{const r=[]; for(const x of b) for(let i=7;i>=0;i--) r.push(x>>i&1); return r}
/** The turns for each symbol after the reference */
function symbols(bytes,mode){
  const v=mode<<11|bytes.length,word=v<<10|crc10(v,14),head=code(Array.from({length:24},(_,i)=>word>>23-i&1),HEADER.keep),first=new Uint8Array(CARRIERS); HEADER.order.forEach((p,i)=>first[p]=4*head[i%head.length])
  const {bits,keep,symbols,room,coded,first:wide}=plan(bytes.length,mode),each=room/symbols/bits,c=crc32(bytes),white=random(777),b=code(toBits([...bytes,c>>>24,c>>>16&255,c>>>8&255,c&255]).map(x=>x^(white()>>>9&1)),keep)
  // What is left of the last symbol: noise, or in a wide mode the code once more
  while(b.length<room) b.push(wide>1?b[b.length-coded]:white()>>>9&1)
  const air=new Uint8Array(room); permutation(room,4242).forEach((p,i)=>air[p]=b[i]); const out=[first]
  for(let s=0;s<symbols;s++) out.push(Uint8Array.from({length:each},(_,k)=>{const i=(s*each+k)*bits; let v=0; for(let j=0;j<bits;j++) v=v<<1|air[i+j]; return TURNS[bits][v]}))
  return out}
/** The same clipping by Fourier transforms, in place; gives the highest value of the envelope that is left */
function clipWide(re,im,level){const M=4096,turn=clipWide.turn??=fourier(M),x=new Float64Array(M),y=new Float64Array(M),K=re.length
  for(let round=0;;round++){x.fill(0); y.fill(0); x.set(re); y.set(im); turn(x,y,1); let most=0
    for(let i=0;i<M;i++){const a=Math.hypot(x[i],y[i]),o=a>level?(a-level)/a/M:0; most=Math.max(most,a); x[i]*=o; y[i]*=o}
    if(round===3||most<=level) return most; turn(x,y,-1); for(let k=0;k<K;k++){re[k]-=x[k]; im[k]-=y[k]}}}
/** peaks: what the envelope's peaks are clipped to, in dB above its RMS, before the signal is limited to its carriers again */
function encode(bytes,rate,{mode=1,peaks=5,lowest=LOWEST}={}){
  if(!(bytes.length<=MOST)||!MODES[mode]) throw new Error('too long, or no such mode')
  const {hz:NARROW,down}=placeOf(lowest),{wide}=MODES[mode],turns=symbols(bytes,mode); let now=Uint8Array.from(REFERENCE); const all=[Uint8Array.from(now)]; for(const t of turns){if(t.length!==now.length){now=Uint8Array.from(WIDE_REFERENCE); all.push(Uint8Array.from(now))} t.forEach((q,k)=>now[k]=now[k]+q&7); all.push(Uint8Array.from(now))}
  const M=4*Math.ceil(CARRIERS/2)*2,mid=CARRIERS>>1,cos=Float64Array.from({length:M},(_,i)=>Math.cos(2*Math.PI*i/M)),sin=Float64Array.from({length:M},(_,i)=>Math.sin(2*Math.PI*i/M)),level=Math.sqrt(CARRIERS)*10**(peaks/20)
  const ramp=Math.round(RAMP*rate),length=Math.ceil(duration(bytes.length,mode)*rate)+ramp,out=new Float32Array(length); let highest=0
  all.forEach((q,s)=>{
    const HZ=q.length===CARRIERS?NARROW:WIDE,count=q.length,step=HZ.map(f=>2*Math.PI*f/rate)
    const re=Float64Array.from(q,v=>COS[v]),im=Float64Array.from(q,v=>SIN[v])
    if(count>CARRIERS) highest=Math.max(highest,clipWide(re,im,Math.sqrt(count)*10**(peaks/20)))
    else for(let round=0;round<4;round++){const er=new Float64Array(CARRIERS),ei=new Float64Array(CARRIERS); let most=0
      for(let i=0;i<M;i++){let x=0,y=0; for(let k=0;k<CARRIERS;k++){const p=((k-mid)*i%M+M)%M; x+=re[k]*cos[p]-im[k]*sin[p]; y+=re[k]*sin[p]+im[k]*cos[p]}
        const a=Math.hypot(x,y); most=Math.max(most,a); if(a>level){const over=(a-level)/a/M; for(let k=0;k<CARRIERS;k++){const p=((k-mid)*i%M+M)%M; er[k]+=over*(x*cos[p]+y*sin[p]); ei[k]+=over*(y*cos[p]-x*sin[p])}}}
      if(round===3||most<=level){if(wide){const g=Math.sqrt(WIDE.length/CARRIERS); most*=g; for(let k=0;k<CARRIERS;k++){re[k]*=g; im[k]*=g}} highest=Math.max(highest,most); break}       // the header as strong as the wide symbols
      for(let k=0;k<CARRIERS;k++){re[k]-=er[k]; im[k]-=ei[k]}}
    // The useful part begins at t0; prefix before, ramps that overlap with the neighbours'
    const t0=CHIRP+s*SYMBOL+PREFIX,from=Math.ceil((t0-PREFIX)*rate),to=Math.min(length,Math.ceil((t0+USEFUL)*rate)+ramp),sum=new Float64Array(to-from)
    for(let k=0;k<count;k++){let p=2*Math.PI*HZ[k]*(from/rate-t0),x=re[k]*Math.cos(p)-im[k]*Math.sin(p),y=re[k]*Math.sin(p)+im[k]*Math.cos(p); const c=Math.cos(step[k]),d=Math.sin(step[k])
      for(let i=0;i<sum.length;i++){sum[i]+=x; const z=x*c-y*d; y=x*d+y*c; x=z}}
    for(let i=0;i<sum.length;i++){const e=Math.min(i+.5,sum.length-i-.5)/ramp; out[from+i]+=sum[i]*(e<1?Math.sin(Math.PI/2*e)**2:1)}})
  chirp(rate,down).forEach((v,i)=>out[i]+=.95*highest*v)
  // The envelope's peak, which may be between two samples
  let most=highest; for(const v of out) most=Math.max(most,Math.abs(v)); return out.map(v=>v/most)}
const sweep=(t,down)=>2*Math.PI*((18100-down)*t+3300*t*t/2/CHIRP)
const chirp=(rate,down)=>{const n=Math.floor(CHIRP*rate); return Float64Array.from({length:n},(_,i)=>{const e=Math.min(i+.5,n-i-.5)/(.005*rate); return (e<1?Math.sin(Math.PI/2*e)**2:1)*Math.sin(sweep(i/rate,down))})}
/** A Fourier transform of n points, in place; n is a power of 2 */
function fourier(n){
  const bits=Math.log2(n),swap=Uint32Array.from({length:n},(_,i)=>{let r=0; for(let b=0;b<bits;b++) r|=(i>>b&1)<<bits-1-b; return r}),cos=Float64Array.from({length:n/2},(_,i)=>Math.cos(2*Math.PI*i/n)),sin=Float64Array.from({length:n/2},(_,i)=>Math.sin(2*Math.PI*i/n))
  return (re,im,sign)=>{for(let i=0;i<n;i++){const j=swap[i]; if(j>i){let t=re[i]; re[i]=re[j]; re[j]=t; t=im[i]; im[i]=im[j]; im[j]=t}}
    for(let half=1,by=n/2;half<n;half*=2,by/=2) for(let k=0,w=0;k<half;k++,w+=by){const c=cos[w],d=sign*sin[w]
      for(let i=k;i<n;i+=2*half){const j=i+half,x=re[j]*c-im[j]*d,y=re[j]*d+im[j]*c; re[j]=re[i]-x; im[j]=im[i]-y; re[i]+=x; im[i]+=y}}}}

/** The chirps in a sound, at all places: one spectrum of each block, of which each place takes its part and turns it back, once times the chirp's */
class Search{
  constructor(rate){
    const size=this.size=rate>64000?8192:4096,M=this.M=512; this.rate=rate; this.every=size/M; this.hop=size/2; this.whole=fourier(size); this.part=fourier(M)
    this.n=Math.floor(CHIRP*rate/this.every); this.re=new Float64Array(size); this.im=new Float64Array(size); this.a=new Float64Array(M); this.b=new Float64Array(M); this.c=new Float64Array(M); this.d=new Float64Array(M)
    this.places=PLACES.map(place=>{const re=new Float64Array(size),im=new Float64Array(size); re.set(chirp(rate,place.down)); this.whole(re,im,-1)
      const bin=rate/size,from=Math.ceil((place.mid-1800)/bin),count=Math.floor((place.mid+1800)/bin)-from+1; let power=0; for(let i=from;i<from+count;i++) power+=re[i]**2+im[i]**2
      return {place,from,count,re:re.slice(from,from+count),im:im.slice(from,from+count),power:power/M,best:null}})}
  /** A block of `size` samples, of which the first is number `start`: gives the chirps {place, at: seconds}, each once it is sure that no stronger one follows it closely */
  block(input,offset,start){
    const {size,every,n,re,im,a,b,c,d}=this,found=[],long=.05*this.rate; for(let i=0;i<size;i++){re[i]=input[offset+i]; im[i]=0} this.whole(re,im,-1)
    for(const q of this.places){
      a.fill(0); b.fill(0); c.fill(0); d.fill(0)
      for(let i=0;i<q.count;i++){const x=re[q.from+i],y=im[q.from+i],u=q.re[i],v=q.im[i]; a[i]=x; b[i]=y; c[i]=x*u+y*v; d[i]=y*u-x*v}
      this.part(a,b,1); this.part(c,d,1); let energy=0; for(let i=0;i<n;i++) energy+=a[i]*a[i]+b[i]*b[i]
      for(let i=0;i<this.hop/every;i++){
        const share=(c[i]*c[i]+d[i]*d[i])/(q.power*energy+1e-30),at=start+i*every
        if(share>.1&&energy>1e-9&&(!q.best||share>q.best.share)) q.best={share,at}
        else if(q.best&&at>q.best.at+long){found.push({place:q.place,at:q.best.at/this.rate}); q.best=null}
        energy+=a[i+n]*a[i+n]+b[i+n]*b[i+n]-a[i]*a[i]-b[i]*b[i]}}
    return found}}

class Receiver{
  /** budget: milliseconds after which add() leaves the rest of the work to its next call; it does at least one piece, of a few ms */
  constructor(rate,{budget=Infinity}={}){
    this.budget=budget;
    this.rate=rate; const gcd=(a,b)=>b?gcd(b,a%b):a; this.L=BASE/gcd(rate,BASE); this.half=Math.ceil(.0011*rate); this.filters=[]
    this.search=new Search(rate); this.searched=0; this.input=new Float32Array(rate); this.have=0; this.gone=0; this.waiting=[]}      // samples kept, samples dropped before them
  /** A low-pass filter of 2.2 ms, flat to 1.8 kHz and closed from 4.1 kHz on, turned to the middle of a place; one for each position between two samples */
  filter(place){
    const {rate,L,half}=this,beta=8,i0=x=>{let s=1,t=1; for(let k=1;k<30;k++){t*=(x/2/k)**2; s+=t} return s}
    return this.filters[place.i]??=Array.from({length:L},(_,l)=>{const f=l*rate/BASE%1,h=new Float64Array(4*half); for(let i=0;i<2*half;i++){const t=i-half+1-f,w=1-(t/half)**2,x=2*2950/rate*t,g=w<=0?0:2*2*2950/rate*(x?Math.sin(Math.PI*x)/(Math.PI*x):1)*i0(beta*Math.sqrt(w))/i0(beta),p=-2*Math.PI*place.mid*t/rate; h[2*i]=g*Math.cos(p); h[2*i+1]=g*Math.sin(p)} return h})}
  /** The frames that end in these samples: {bytes, mode, right (its CRC), lowest: its place, snr in dB, corrected, coded, ppm, ms: time for its decoding, end: seconds of sound since the start}.
   *  Of a frame whose header is damaged only the place and the SNR are known: mode is null */
  add(samples){const out=[],{search}=this,began=performance.now()
    for(let at=0;at<samples.length;){const part=samples.subarray(at,at+4096); at+=part.length
      if(this.have+part.length>this.input.length){
        // A chirp can be 0.2 s old when it is given
        const from=Math.min(this.searched-.2*this.rate,...this.waiting.map(w=>w.from??(w.kept+w.made)*this.rate/BASE-this.half-2)),drop=Math.max(0,Math.floor(from)-this.gone); this.input.copyWithin(0,drop,this.have); this.have-=drop; this.gone+=drop
        if(this.have+part.length>this.input.length){const more=new Float32Array(2*this.input.length); more.set(this.input); this.input=more}}
      this.input.set(part,this.have); this.have+=part.length
      while(this.searched+search.size<=this.gone+this.have){
        for(const {place,at:t} of search.block(this.input,this.searched-this.gone,this.searched)){const a=Math.round(t*BASE); this.waiting.push({place,at:a,kept:a-10,made:0,need:a+Math.ceil((CHIRP+2*SYMBOL)*BASE)+8,re:new Float64Array(0),im:new Float64Array(0),ms:0})}
        this.searched+=search.hop}
      this.work(out,began)}
    return out}
  /** What can be done with the sound that is there, a piece at a time, until the time is up */
  work(out,began){
    for(let again=true;again;){again=false
      for(const w of [...this.waiting]) if(this.waiting.includes(w)){const t=performance.now(); if(!this.down(w)) continue
        const f=this.attempt(w); w.ms+=performance.now()-t; if(f) out.push({...f,ms:w.ms}); again=true; if(performance.now()-began>this.budget) return}}}
  /** The sound around the place's middle, as far as the frame needs it: true when all is there */
  down(w){
    if(w.last) return this.gone+this.have>=w.last        // a wide symbol is taken from the sound itself
    const {half,input,L,rate}=this,filters=this.filter(w.place),count=w.need-w.kept,last=this.gone+this.have
    if(w.re.length<count) for(const a of ['re','im']){const b=new Float64Array(Math.max(count,2*w.re.length)); b.set(w[a]); w[a]=b}
    for(;w.made<count;w.made++){const n=w.kept+w.made,at=Math.floor(n*rate/BASE+1e-9),from=at-half+1-this.gone; if(from+2*half>last-this.gone) return false
      const h=filters[(n%L+L)%L]; let x=0,y=0; for(let i=Math.max(0,-from);i<2*half;i++){const v=input[from+i]; x+=v*h[2*i]; y+=v*h[2*i+1]}
      const p=-2*Math.PI*(w.place.mid/BASE*n%1),c=Math.cos(p),d=Math.sin(p); w.re[w.made]=x*c-y*d; w.im[w.made]=x*d+y*c}
    return true}
  drop(w){this.waiting=this.waiting.filter(q=>q!==w)}
  /** The carriers of symbol s after the chirp, for a clock that is off by `off`: the window turns with it, and moves with it */
  carriers(w,s,off){
    const {at,place:{mid,hz}}=w,t=at/BASE+(CHIRP+s*SYMBOL+PREFIX-EARLY)*(1+off),i0=Math.round(t*BASE),late=i0/BASE-t,yr=new Float64Array(CARRIERS),yi=new Float64Array(CARRIERS),zr=new Float64Array(N),zi=new Float64Array(N)
    for(let i=0;i<N;i++){const p=2*Math.PI*mid*off*(i0+i-at)/BASE,c=Math.cos(p),d=Math.sin(p),x=w.re[i0+i-w.kept],y=w.im[i0+i-w.kept]; zr[i]=x*c-y*d; zi[i]=x*d+y*c}
    for(let k=0;k<CARRIERS;k++){const u=2*Math.PI*(hz[k]-mid)/BASE,c=Math.cos(u),d=-Math.sin(u); let x=1,y=0,a=0,b=0
      for(let i=0;i<N;i++){a+=zr[i]*x-zi[i]*y; b+=zr[i]*y+zi[i]*x; const z=x*c-y*d; y=x*d+y*c; x=z}
      // The start of the window, against the start of the symbol, in the band's own frequency
      const p=-2*Math.PI*((hz[k]-mid)*late-mid*s*SYMBOL%1),e=Math.cos(p),f=Math.sin(p); yr[k]=a*e-b*f; yi[k]=a*f+b*e}
    return [yr,yi]}
  /** The same for a wide symbol: its window at 64000 samples a second of the sender's clock, then a Fourier transform. What the short filter lets through above 32 kHz falls beside the carriers */
  wide(w,s,off){
    const {rate,input}=this,T=16,P=512,turn=this.turn??=fourier(FINE),K=WIDE.length,x=new Float64Array(FINE),y=new Float64Array(FINE),i0=x=>{let s=1,t=1; for(let k=1;k<20;k++){t*=(x/2/k)**2; s+=t} return s}
    const h=this.between??=Float64Array.from({length:T*(P+1)},(_,i)=>{const t=i%T-T/2+1-Math.floor(i/T)/P,v=1-(t/(T/2))**2,u=2*30000/rate*t; return v<0?0:2*30000/rate*(u?Math.sin(Math.PI*u)/(Math.PI*u):1)*i0(6*Math.sqrt(v))/i0(6)})
    const start=(w.at/BASE+(CHIRP+s*SYMBOL+PREFIX-EARLY)*(1+off))*rate-this.gone,step=(1+off)*rate*USEFUL/FINE
    for(let i=0;i<FINE;i++){const t=start+i*step,j=Math.floor(t),q=Math.round((t-j)*P)*T,o=j-T/2+1; let v=0; for(let k=0;k<T;k++) v+=h[q+k]*input[o+k]; x[i]=v}
    turn(x,y,-1); const from=Math.round(WIDE[0]*USEFUL); return [x.slice(from,from+K),y.slice(from,from+K)]}
  /** 1 if the first symbol is the reference: without its phases, neighbouring carriers differ little. 0.1 or so for any other sound */
  likeness(w){const [x,y]=this.carriers(w,0,0); let re=0,im=0,u=0,v=0
    for(let k=0;k<CARRIERS;k++){const q=REFERENCE[k],c=COS[q],d=SIN[q],r=Math.hypot(x[k],y[k])+1e-30,a=(x[k]*c+y[k]*d)/r,b=(y[k]*c-x[k]*d)/r; if(k){re+=a*u+b*v; im+=b*u-a*v} u=a; v=b}
    return Math.hypot(re,im)/(CARRIERS-1)}
  /** Clock offset from the phases between symbols, of which the data are removed by a power: 2 for DBPSK, 4 for DQPSK, 8 for D8PSK */
  offset(hz,pairs,power,most){let best=0,top=-1; const x=new Float64Array(hz.length),y=new Float64Array(hz.length); for(const p of pairs) this.raised(p,power,x,y)
    const score=e=>{let v=0; for(let k=0;k<hz.length;k++){const p=2*Math.PI*hz[k]*SYMBOL*power*e; v+=x[k]*Math.cos(p)+y[k]*Math.sin(p)} return v}
    for(let i=-40;i<=40;i++){const v=score(i/40*most); if(v>top){top=v; best=i/40*most}} let d=most/40; for(let i=0;i<12;i++){d/=2; for(const e of [best-d,best+d]){const v=score(e); if(v>top){top=v; best=e}}} return best}
  /** Adds the turns between two symbols, times `power`, to x and y */
  raised([a,b],power,x,y){for(let k=0;k<x.length;k++){const u=b[0][k]*a[0][k]+b[1][k]*a[1][k],v=b[1][k]*a[0][k]-b[0][k]*a[1][k],r=Math.sqrt(Math.hypot(u,v)),p=Math.atan2(v,u)*power; x[k]+=r*Math.cos(p); y[k]+=r*Math.sin(p)}}
  /** What is left of the offset at each symbol, from the few around it: a device that is moved, by 1 cm/s for 29 ppm, does not keep one. Followed from `e` on, as it is only known up to a turn of the data */
  follow(hz,pairs,power,most,e){
    const K=hz.length,sums=pairs.map(p=>{const x=new Float64Array(K),y=new Float64Array(K); this.raised(p,power,x,y); return [x,y]}),out=new Float64Array(pairs.length)
    for(let s=0;s<pairs.length;s++){const x=new Float64Array(K),y=new Float64Array(K); for(let i=Math.max(0,s-FOLLOW);i<=Math.min(pairs.length-1,s+FOLLOW);i++) for(let k=0;k<K;k++){x[k]+=sums[i][0][k]; y[k]+=sums[i][1][k]}
      // Newton's method for the phase that fits best, from where the last symbol was
      for(let round=0;round<3;round++){let g=0,h=1e-30; for(let k=0;k<K;k++){const w=2*Math.PI*hz[k]*SYMBOL*power,p=w*e,c=Math.cos(p),d=Math.sin(p); g+=w*(y[k]*c-x[k]*d); h+=w*w*(x[k]*c+y[k]*d)} e+=h>1?Math.max(-most,Math.min(most,g/h)):0}
      out[s]=e}
    return out}
  /** Soft bits, positive for 0, of the differences between symbols, turned back by each one's `offs`; noise of each carrier from the distance to the decisions, and from its neighbours' */
  soften(all,bits,hz,offs){const K=hz.length,pairs=all.length-1,z=[],noise=new Float64Array(K),power=new Float64Array(K),turns=TURNS[bits]; let total=0,signal=0
    for(let s=1;s<=pairs;s++){const [a,b]=[all[s-1],all[s]],u=new Float64Array(K),v=new Float64Array(K),off=offs?offs[s-1]:0; z.push([u,v])
      for(let k=0;k<K;k++){const p=off&&2*Math.PI*hz[k]*SYMBOL*off,c=Math.cos(p),d=Math.sin(p),x=b[0][k]*c+b[1][k]*d,y=b[1][k]*c-b[0][k]*d; u[k]=x*a[0][k]+y*a[1][k]; v[k]=y*a[0][k]-x*a[1][k]
        let q=0,most=-Infinity; for(const t of turns){const m=u[k]*COS[t]+v[k]*SIN[t]; if(m>most){most=m; q=t}}
        const C=COS[q],S=SIN[q],ex=x-(a[0][k]*C-a[1][k]*S),ey=y-(a[0][k]*S+a[1][k]*C)
        noise[k]+=(ex*ex+ey*ey)/2; power[k]+=(x*x+y*y+a[0][k]**2+a[1][k]**2)/2}}
    for(let k=0;k<K;k++) total+=noise[k]/pairs/K
    const soft=new Float64Array(pairs*bits*K),near=new Float64Array(6); let good=0
    for(let k=0;k<K;k++){let around=total; if(K>CARRIERS){around=0; const from=Math.max(0,Math.min(K-25,k-12)); for(let i=from;i<from+25;i++) around+=noise[i]/pairs/25}
      const n=(noise[k]+4*around)/(pairs+4)+1e-30,h=Math.max(.05*n,power[k]/pairs-n),g=1/(n+n*n/2/h),clear=Math.max(0,power[k]/pairs-noise[k]/pairs); signal+=clear; good+=Math.log2(1+clear/n)/K
      for(let s=0;s<pairs;s++){near.fill(-Infinity); turns.forEach((t,v)=>{const m=z[s][0][k]*COS[t]+z[s][1][k]*SIN[t]; for(let j=0;j<bits;j++){const i=2*j+(v>>bits-1-j&1); if(m>near[i]) near[i]=m}})
        for(let j=0;j<bits;j++) soft[(s*K+k)*bits+j]=g*(near[2*j]-near[2*j+1])}}
    // In a wide band the strongest carriers would hide the others: there the SNR is the one that, on all of them, could carry as much
    return {soft,snr:K>CARRIERS?10*Math.log10(2**good-1+1e-3):10*Math.log10(signal/K/(total+1e-30)+1e-3)}}
  /** The next piece of work for a chirp of which the sound is there: gives the frame when it is ready */
  attempt(w){
    if(w.job){const {done,value}=w.job.next(); return done?value:null}
    const {hz,mid,lowest}=w.place,less=F0/mid,like=this.likeness(w); if(like<.25) return this.drop(w)        // less: the phases tell a clock's offset less exactly at a lower place
    let off=0,a,b; for(let i=0;i<3;i++){a=this.carriers(w,0,off); b=this.carriers(w,1,off); off-=this.offset(hz,[[a,b]],2,i?Math.min(3e-4,6e-5*less):3e-4)}
    const {soft,snr}=this.soften([this.carriers(w,0,off),this.carriers(w,1,off)],1,hz),sum=new Float64Array(60); HEADER.order.forEach((p,i)=>sum[i%60]+=soft[p])
    const word=viterbi(sum,24,HEADER.keep).reduce((r,x)=>r<<1|x,0),v=word>>>10,mode=v>>>11,length=v&2047
    if((word&1023)!==crc10(v,14)||!MODES[mode]){this.drop(w); return like>.35?{bytes:new Uint8Array(0),mode:null,name:null,right:false,lowest,snr,corrected:0,coded:0,ppm:off*1e6,end:w.need/BASE}:null}
    w.job=this.payload(w,length,mode,off,less)}
  /** Reads the payload symbol by symbol, as they come, and decodes it. Each yield ends a piece of work, and waits for the sound that it asked for */
  *payload(w,length,mode,off,less){
    const {bits,keep,n,coded,symbols,first}=plan(length,mode),wide=first>1,hz=wide?WIDE:w.place.hz,{rate}=this,pairs=l=>l.slice(1).map((b,i)=>[l[i],b])
    const ask=s=>{w.need=w.at+Math.ceil((CHIRP+(s+1)*SYMBOL)*(1+3e-4)*BASE)+8; if(wide){w.last=Math.ceil(w.need/BASE*rate)+16; w.from=Math.floor((w.at/BASE+CHIRP+s*SYMBOL)*rate)-16}}
    let all=[],start=0
    if(wide){for(let s=first;s<=first+symbols;s++){ask(s); yield; all.push(this.wide(w,s,off))} start=this.offset(hz,pairs(all.slice(0,7)),1<<bits,Math.min(1.5e-4,5e-5*less))}
    else{
      // The first symbols tell the clock better than the header alone; from there it is followed
      const some=Math.min(symbols,6)+2,l=[]; for(let s=0;s<some;s++){ask(s); yield; l.push(this.carriers(w,s,off))} off-=this.offset(hz,pairs(l).slice(bits===1?0:1),1<<bits,Math.min(3e-4,5e-5*less))
      for(let s=1;s<symbols+2;s++){if(s>=some) ask(s); yield; all.push(this.carriers(w,s,off))}}
    yield; const offs=this.follow(hz,pairs(all),1<<bits,1e-5*less,start); yield; const {soft,snr}=this.soften(all,bits,hz,offs)
    yield; const order=permutation(soft.length,4242),line=new Float64Array(coded); for(let i=0;i<(wide?soft.length:coded);i++) line[i%coded]+=soft[order[i]]
    yield; const got=yield* viterbiParts(line,n,keep); yield
    const again=code(got,keep),white=random(777),bytes=new Uint8Array(n/8); let corrected=0; again.forEach((x,i)=>corrected+=x!==+(line[i]<0)); got.forEach((x,i)=>bytes[i>>3]|=(x^(white()>>>9&1))<<7-i%8)
    const body=bytes.slice(0,length),right=crc32(body)===(bytes[length]<<24|bytes[length+1]<<16|bytes[length+2]<<8|bytes[length+3])>>>0
    // What looked like a chirp within a good frame, there or at a place that overlaps with it
    const within=(place,at)=>right&&(wide||Math.abs(place.i-w.place.i)<5)&&at<w.need-60; this.waiting=this.waiting.filter(q=>q!==w&&!within(q.place,q.at)); for(const q of this.search.places) if(q.best&&within(q.place,q.best.at/rate*BASE)) q.best=null
    return {bytes:body,mode,name:MODES[mode].name,right,lowest:w.place.lowest,snr,corrected,coded,ppm:(off-offs.reduce((a,b)=>a+b,0)/symbols)*1e6,end:w.need/BASE}}}
const api={encode,Receiver,MODES,duration,band}
if(typeof module!=='undefined') module.exports=api; else globalThis.Ofdm=api
})()
