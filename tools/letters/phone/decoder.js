// Letters by sound: the code of sdk/h92/examples/letters/code.rs, which describes it, with floating-point numbers
const LETTERS=' ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789.,:;!?\'"-+*/=()@#%&_<>$[]|\n',MARK=[2,5,7,0,4,3],STEP=187.5
const SHIFTS=21,BLOCKS=[2,4,6,8,12,16,24,36,48,2,4]  // places of the lowest tone, 750 Hz apart from 3187.5 Hz; blocks of 2.5 ms in a slot
// The last two kinds are streams: one mark, another one, for a whole line; then 5 tones for each letter without a pause, up to the new line
const STREAMS=9,MARK2=[6,1,3,5,0,2],markOf=k=>k<STREAMS?MARK:MARK2
// For so long after a letter the mark of a slower kind may still show that it was a part of a slower letter. It then becomes `lost`
const HOLD=6*48,PER=400,KEPT=64,RING=256,WINDOW=BLOCKS.map(b=>Math.round(b*5/6))   // blocks a second; the part of a slot that counts. The camera follows slots of 30 ms and more
function times(a,b){let p=a*(b&1)^(a<<1)*(b>>1&1)^(a<<2)*(b>>2&1); for(const bit of [4,3]) if(p>>bit&1) p^=0b1011<<bit-3; return p}
const VALUES=[...LETTERS].map((_,n)=>[0,1,2,3,4].map(i=>((n>>3^times(n&7,i))+3*i)%8))
function samples(letter,lowest,rate,slot){
  const n=Math.round(slot*rate),fade=Math.round(.01*Math.min(1,slot/.06)*rate),r=new Float32Array(12*n)
  ;[...MARK,...VALUES[LETTERS.indexOf(letter)]].forEach((v,s)=>{const w=2*Math.PI*(lowest+STEP*(2*v+s%2))/rate
    for(let i=0;i<n;i++) r[s*n+i]=(1-Math.cos(Math.PI*Math.min(i,n-1-i,fade)/fade))/2*Math.sin(w*i)})
  return r}
/** The next letter of a stream, whose first slot has this number in its line; the first one brings the mark, the new line a silence */
function streamed(letter,number,lowest,rate,slot){
  const n=Math.round(slot*rate),fade=Math.round(.01*slot/.06*rate),values=VALUES[LETTERS.indexOf(letter)].map((v,i)=>[v,number+i])
  if(!number) values.forEach(v=>v[1]+=6),values.unshift(...MARK2.map((v,i)=>[v,i]))
  const r=new Float32Array((values.length+(letter==='\n'?4:0))*n)
  values.forEach(([v,at],s)=>{const w=2*Math.PI*(lowest+STEP*(2*v+at%2))/rate; for(let i=0;i<n;i++) r[s*n+i]=(1-Math.cos(Math.PI*Math.min(i,n-1-i,fade)/fade))/2*Math.sin(w*i)})
  return r}
/** A text in lines of up to 30 letters, cut at a space where there is one: a stream that breaks off then costs one of them, and none is over the 300 that a stream may have */
function lines(text){
  const r=[]; for(let rest of text.split('\n')){while(rest.length>30){const at=rest.lastIndexOf(' ',30); r.push(rest.slice(0,at>0?at:30)); rest=rest.slice(at>0?at+1:30)} r.push(rest)}
  return r.join('\n')}
class Decoder{
  constructor(rate){
    const T=this.T=4*(SHIFTS-1)+16; this.rate=rate; this.now=0; this.start=0; this.a=this.b=0; this.block=[]
    this.hz=Array.from({length:T},(_,i)=>STEP*(17+i))
    this.re=Array.from({length:KEPT},()=>new Float64Array(T)); this.im=Array.from({length:KEPT},()=>new Float64Array(T))
    this.noise=new Float64Array(T); this.marks=Array.from({length:RING},()=>new Float64Array(2*SHIFTS*BLOCKS.length)); this.best=this.letter=null; this.held=[]}
  /** What is heard in the next samples, at once; look at `lost` later: [{letter, or null if damaged; lowest; slot in ms; above: dB above the noise}] */
  add(samples){const out=[]
    for(const x of samples){this.block.push(x-2*this.a+this.b); this.b=this.a; this.a=x
      if(this.start+this.block.length>=Math.floor((this.now+1)*this.rate/PER)){const n=this.held.length; this.over(); out.push(...this.held.slice(n)); while(this.held[0]?.end+HOLD<=this.now) this.held.shift(); this.start+=this.block.length; this.now++; this.block.length=0}}
    return out}
  get ready(){return this.now>=1.5*PER}
  energies(blocks){const n=this.now%KEPT,o=(this.now+KEPT-blocks)%KEPT,e=new Float64Array(this.T)
    for(let i=0;i<this.T;i++) e[i]=(this.re[n][i]-this.re[o][i])**2+(this.im[n][i]-this.im[o][i])**2
    return e}
  over(){
    const {now,T,block:s}=this,n=now%KEPT,o=(now+KEPT-1)%KEPT
    for(let t=0;t<T;t++){const f=this.hz[t]/this.rate,p=2*Math.PI*(f*this.start%1),c=Math.cos(2*Math.PI*f),d=Math.sin(2*Math.PI*f); let x=Math.cos(p),y=Math.sin(p),re=0,im=0
      for(let i=0;i<s.length;i++){re+=s[i]*x; im-=s[i]*y; const z=x*c-y*d; y=x*d+y*c; x=z}
      this.re[n][t]=this.re[o][t]+re; this.im[n][t]=this.im[o][t]+im}
    if(now<.5*PER) return
    let e=this.energies(20)
    if(now<1.5*PER){for(let t=0;t<T;t++) this.noise[t]+=e[t]/PER+1e-14; return}
    for(let t=0;t<T;t++) this.noise[t]=Math.max(1e-14,this.noise[t]*(e[t]>this.noise[t]?1.00075:.99925))
    BLOCKS.forEach((blocks,k)=>{
      const e=this.energies(WINDOW[k]); for(let t=0;t<T;t++) e[t]*=20/WINDOW[k]/this.noise[t]
      for(let h=0;h<SHIFTS;h++){const sum=[0,0]; for(let i=0;i<16;i++) sum[i%2]+=e[4*h+i]
        markOf(k).forEach((v,i)=>{const m=this.marks[(now+blocks*(5-i))%RING],at=2*(k*SHIFTS+h),x=e[4*h+2*v+i%2]; m[at]+=x/(sum[i%2]+.004); m[at+1]+=x})}
      const l=this.letter; if(l&&l.k===k&&l.end===now) this.slot(e)})
    this.look(); this.marks[now%RING].fill(0)}
  /** An echo in a slow letter can look like the mark of a fast one: of marks and letters that overlap, the one with the most energy, and the least beside it, is right */
  look(){const {now}=this,m=this.marks[now%RING]
    BLOCKS.forEach((blocks,k)=>{const begin=now-6*blocks
      for(let h=0;h<SHIFTS;h++){const share=m[2*(k*SHIFTS+h)],strength=m[2*(k*SHIFTS+h)+1],score=strength*(share/6)**3,b=this.best
        // In a stream whose last letter was damaged, the clear mark of a new one need not be stronger: the end of the line may have been missed
        const again=this.letter?.poor&&k>=STREAMS&&share>6*.58
        if(share<=6*.42||b&&score<=b.score||this.letter&&!again&&score<=this.letter.score) continue
        if(this.held.some(l=>!l.lost&&l.end>begin&&l.score>=score&&!(again&&l.letter===null))) continue
        this.best={k,h,share,strength,score,end:now,begin}}})
    const b=this.best; if(b&&now>=b.end+(BLOCKS[b.k]>>1)){this.best=null; this.letter={...b,place:0,number:0,poor:0,end:b.end+BLOCKS[b.k],sums:new Float64Array(64)}
      for(const l of this.held) if(l.end>b.begin) l.lost=true}}
  slot(e){const l=this.letter; let sum=.004; for(let v=0;v<8;v++) sum+=e[4*l.h+2*v+(l.place+l.number)%2]
    VALUES.forEach((v,n)=>l.sums[n]+=e[4*l.h+2*v[l.place]+(l.place+l.number)%2]/sum); l.end+=BLOCKS[l.k]
    if(++l.place<5) return
    let best=0; l.sums.forEach((s,i)=>{if(s>l.sums[best]) best=i})
    const clear=l.sums.every((s,i)=>i===best||l.sums[best]-s>.8),stream=l.k>=STREAMS; this.letter=null
    if(stream){l.poor=clear?0:l.poor+1; if(!(clear&&LETTERS[best]==='\n')&&l.poor<4&&l.number<5*300) this.letter={...l,place:0,number:l.number+5,sums:new Float64Array(64)}
      if(l.poor===4){for(const h of this.held.slice(-3)) h.lost=true; return}}
    if(clear||l.share>6*.58) this.held.push({letter:clear?LETTERS[best]:null,lowest:STEP*(17+4*l.h),slot:2.5*BLOCKS[l.k],stream,above:Math.round(10*Math.log10(l.strength/6)),score:l.score,end:this.now})}
}
/** For the waterfall: every 10 ms the energy of each tone in the last 20 ms, as a multiple of its noise. From the samples as they are, by a
 *  smooth (Blackman) window: the blocks of the decoder have hard edges, by which a strong tone would show at all frequencies */
class Waterfall{
  constructor(rate){const n=this.n=Math.round(.02*rate); this.hop=Math.round(.01*rate); this.last=new Float32Array(n); this.fresh=0; this.count=0; this.rows=[]; this.T=4*(SHIFTS-1)+16; this.noise=new Float64Array(this.T); this.sum=new Float64Array(this.T); this.summed=0
    this.wave=Array.from({length:this.T},(_,t)=>{const w=new Float32Array(2*n); for(let i=0;i<n;i++){const g=.42-.5*Math.cos(2*Math.PI*(i+.5)/n)+.08*Math.cos(4*Math.PI*(i+.5)/n),p=2*Math.PI*STEP*(17+t)*i/rate; w[2*i]=g*Math.cos(p); w[2*i+1]=g*Math.sin(p)} return w})}
  add(samples){let at=0
    while(at<samples.length){const k=Math.min(this.hop-this.fresh,samples.length-at); this.last.copyWithin(0,k); this.last.set(samples.subarray(at,at+k),this.n-k); at+=k; this.fresh+=k
      if(this.fresh===this.hop){this.fresh=0; this.row()}}}
  /** The mean energy at each tone since the last call, in dB */
  spectrum(){const s=Array.from(this.sum,x=>Math.round(10*Math.log10(x/Math.max(1,this.summed)+1e-14))); this.sum.fill(0); this.summed=0; return s}
  row(){const e=new Float64Array(this.T),c=++this.count
    this.wave.forEach((w,t)=>{let re=0,im=0; for(let i=0;i<this.n;i++){re+=this.last[i]*w[2*i]; im+=this.last[i]*w[2*i+1]} e[t]=re*re+im*im}); e.forEach((x,t)=>this.sum[t]+=x); this.summed++; this.onrow?.(e.slice())
    if(c<=50) return
    if(c<=150){e.forEach((x,t)=>this.noise[t]+=x/100+1e-14); return}
    e.forEach((x,t)=>{this.noise[t]=Math.max(1e-14,this.noise[t]*(x>this.noise[t]?1.003:.997)); e[t]=x/this.noise[t]}); if(this.rows.length<400) this.rows.push(e)}
}
/** A test sound for distortion: a period of 4096 samples, peak 1, of tones with random phases in groups of 12, with gaps of 12 between the groups, as
 *  strong against its peak as a frame of ofdm.js. Played again and again, all that the loudspeaker adds has the same period and falls into the gaps and
 *  below the band, always with the same phase; the noise of the room does not, and averages out */
const PERIOD=4096
function fft(re,im){
  const n=re.length; for(let i=1,j=0;i<n;i++){let b=n>>1; for(;j&b;b>>=1) j^=b; j^=b; if(i<j){[re[i],re[j]]=[re[j],re[i]]; [im[i],im[j]]=[im[j],im[i]]}}
  for(let size=2;size<=n;size*=2){const h=size/2,a=-2*Math.PI/size; for(let k=0;k<h;k++){const c=Math.cos(a*k),s=Math.sin(a*k)
    for(let i=k;i<n;i+=size){const j=i+h,x=re[j]*c-im[j]*s,y=re[j]*s+im[j]*c; re[j]=re[i]-x; im[j]=im[i]-y; re[i]+=x; im[i]+=y}}}}
function probe(rate,[from,to]){
  const first=Math.ceil(from*PERIOD/rate),last=Math.floor(to*PERIOD/rate),tones=[],gaps=[],below=[]
  for(let k=first;k<=last;k++){const at=(k-first)%24; if(at<12) tones.push(k); else if(at>14&&at<21&&k+3<last) gaps.push(k)}
  for(let k=Math.ceil(500*PERIOD/rate);k<first-60;k++) below.push(k)
  let seed=5; const phase=tones.map(()=>2*Math.PI*((seed=(seed*1103515245+12345)%2147483648)/2147483648)); let x
  // The phases that keep the peak low: clip, take the phases of that, again
  for(let round=0;;round++){
    const re=new Float64Array(PERIOD),im=new Float64Array(PERIOD); tones.forEach((k,i)=>{re[k]=Math.cos(phase[i]); im[k]=-Math.sin(phase[i])}); fft(re,im); x=re
    const peak=x.reduce((a,v)=>Math.max(a,Math.abs(v)),0); if(round===60){x=Float32Array.from(x,v=>v/peak); break}
    const limit=1.35*Math.sqrt(tones.length/2),a=x.map(v=>Math.max(-limit,Math.min(limit,v))),b=new Float64Array(PERIOD); fft(a,b); tones.forEach((k,i)=>phase[i]=Math.atan2(b[k],a[k]))}
  return {x,tones,gaps,below}}
/** What a loudspeaker adds to that sound, from whole periods of what the microphone hears. In dB against the tones, each of them the power of a line in
 *  the gaps, `inside`, or of all below the band, `below`. `sure` is how far noise can move the power, as a share of the tones' */
class Distortion{
  constructor({tones,gaps,below}){Object.assign(this,{tones,gaps,below,left:[],count:0,re:new Float64Array(PERIOD),im:new Float64Array(PERIOD),power:new Float64Array(PERIOD)})}
  add(samples){
    for(const s of samples) this.left.push(s)
    for(;this.left.length>=2*PERIOD;this.left.splice(0,PERIOD)){      // a Hann window of two periods: the tones stay out of the gaps, even when the clock is a little off
      const a=new Float64Array(PERIOD),b=new Float64Array(PERIOD); for(let i=0;i<2*PERIOD;i++) a[i%PERIOD]+=this.left[i]*(.5-.5*Math.cos(Math.PI*i/PERIOD))
      fft(a,b); for(let k=0;k<PERIOD/2;k++){this.re[k]+=a[k]; this.im[k]+=b[k]; this.power[k]+=a[k]*a[k]+b[k]*b[k]} this.count++}}
  /** The power of a line's mean over the periods, and how much of it noise makes. Windows that overlap by half share 1/6 of their noise */
  line(k){const n=this.count,p=(this.re[k]**2+this.im[k]**2)/n/n,c=1+(n-1)/n/3; return [p,Math.max(0,this.power[k]/n-p)*c/(n-c)]}
  /** All below the band, each line counted by how quiet it is: talk and fans fill some of them, distortion all */
  quiet(){
    const all=this.below.map(k=>this.line(k)),floor=all.reduce((a,[,v])=>a+v,0)/all.length/1e3+1e-30
    let w=0,same=0,spread=0; for(let i=0;i<all.length;i+=16){      // the weight from 16 lines together, as that of one alone would favour those where chance made the noise small
      const some=all.slice(i,i+16),v=some.reduce((a,[,v])=>a+v,0)/some.length,c=1/(v+floor); for(const [p,v] of some){w+=c; same+=c*(p-v); spread+=(c*v)**2}} return {same:same/w*all.length,spread:3*Math.sqrt(spread)/w*all.length}}
  result(){
    const n=this.count,of=lines=>{let same=0,noise=0,spread=0,all=0; for(const k of lines){const [p,v]=this.line(k); same+=p-v; noise+=v; spread+=v*v; all+=this.power[k]/n} return {same,noise,all,spread:3*Math.sqrt(spread)}}
    const t=of(this.tones),i=of(this.gaps),b=this.quiet(),part=(d,share)=>({value:Math.max(0,d.same)*share/t.same,sure:d.spread*share/t.same}),dB=v=>10*Math.log10(v+1e-9)
    const inside=part(i,this.tones.length/this.gaps.length),below=this.below.length?part(b,1):{value:0,sure:0}
    return {heard:dB(t.same/(t.noise+1e-30)),still:t.same/t.all,inside,below,insideDB:dB(inside.value),belowDB:dB(below.value)}}}
/** Whether the loudspeaker is clean: true, false, or null while noise hides it. Clean is 30 dB below the tones in the gaps, where frames of 3.5 kHz need
 *  some 22 dB in all, and 40 dB below the band, where people hear it */
function clean({inside,below}){
  const bad=(p,most)=>p.value-p.sure>most,good=(p,most)=>p.value+p.sure<most
  return bad(inside,1e-3)||bad(below,1e-4)?false:good(inside,1e-3)&&good(below,1e-4)?true:null}
if(typeof module!=='undefined') module.exports={LETTERS,lines,Decoder,Waterfall,samples,streamed,probe,Distortion,clean,PERIOD}
