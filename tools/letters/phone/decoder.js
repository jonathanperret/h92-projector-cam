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
        if(share<=6*.42||b&&score<=b.score||this.letter&&score<=this.letter.score) continue
        if(this.held.some(l=>!l.lost&&l.end>begin&&l.score>=score)) continue
        this.best={k,h,share,strength,score,end:now,begin}}})
    const b=this.best; if(b&&now>=b.end+(BLOCKS[b.k]>>1)){this.best=null; this.letter={...b,place:0,number:0,poor:0,end:b.end+BLOCKS[b.k],sums:new Float64Array(64)}
      for(const l of this.held) if(l.end>b.begin) l.lost=true}}
  slot(e){const l=this.letter; let sum=.004; for(let v=0;v<8;v++) sum+=e[4*l.h+2*v+(l.place+l.number)%2]
    VALUES.forEach((v,n)=>l.sums[n]+=e[4*l.h+2*v[l.place]+(l.place+l.number)%2]/sum); l.end+=BLOCKS[l.k]
    if(++l.place<5) return
    let best=0; l.sums.forEach((s,i)=>{if(s>l.sums[best]) best=i})
    const clear=l.sums.every((s,i)=>i===best||l.sums[best]-s>.8),stream=l.k>=STREAMS; this.letter=null
    if(stream){l.poor=clear?0:l.poor+1; if(LETTERS[best]!=='\n'&&l.poor<4&&l.number<5*300) this.letter={...l,place:0,number:l.number+5,sums:new Float64Array(64)}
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
/** What rows of the waterfall tell of a sound that was played: the energy of the letters' tones, and of all below 16 kHz, the medians, in dB */
function measured(rows){const mid=a=>10*Math.log10(a.sort((x,y)=>x-y)[a.length>>1]+1e-14),sum=(e,a,b)=>e.subarray(a,b).reduce((x,y)=>x+y,0)
  return {tones:mid(rows.map(e=>sum(e,80,96))),below:mid(rows.map(e=>sum(e,0,69)))}}
/** The loudest of the levels tried that brings less than 3 dB to what the room has below 16 kHz; null if the microphone hears no tones */
function cleanest(room,tried){let best=null
  for(const t of tried){if(t.below-room.below>=3) break; if(t.tones-room.tones>10) best=t.level}
  return best}
if(typeof module!=='undefined') module.exports={LETTERS,Decoder,Waterfall,samples,streamed,measured,cleanest}
