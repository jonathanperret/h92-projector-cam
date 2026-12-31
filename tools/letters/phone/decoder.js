// Letters by sound: the code of sdk/h92/examples/letters/code.rs, which describes it, with floating-point numbers
const LETTERS=' ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789.,:;!?\'"-+*/=()@#%&_<>$[]|\n',MARK=[2,5,7,0,4,3],STEP=187.5
const SHIFTS=21,BLOCKS=[3,4,6,9,12]              // places of the lowest tone, 750 Hz apart from 3187.5 Hz; blocks of 10 ms in a slot
function times(a,b){let p=a*(b&1)^(a<<1)*(b>>1&1)^(a<<2)*(b>>2&1); for(const bit of [4,3]) if(p>>bit&1) p^=0b1011<<bit-3; return p}
const VALUES=[...LETTERS].map((_,n)=>[0,1,2,3,4].map(i=>((n>>3^times(n&7,i))+3*i)%8))
function samples(letter,lowest,rate,slot){
  const n=Math.round(slot*rate),fade=Math.round(.01*Math.min(1,slot/.06)*rate),r=new Float32Array(12*n)
  ;[...MARK,...VALUES[LETTERS.indexOf(letter)]].forEach((v,s)=>{const w=2*Math.PI*(lowest+STEP*(2*v+s%2))/rate
    for(let i=0;i<n;i++) r[s*n+i]=(1-Math.cos(Math.PI*Math.min(i,n-1-i,fade)/fade))/2*Math.sin(w*i)})
  return r}
class Decoder{
  constructor(rate){
    const T=this.T=4*(SHIFTS-1)+16; this.rate=rate; this.now=0; this.start=0; this.a=this.b=0; this.block=[]
    this.hz=Array.from({length:T},(_,i)=>STEP*(17+i)); this.KEPT=16
    this.re=Array.from({length:16},()=>new Float64Array(T)); this.im=Array.from({length:16},()=>new Float64Array(T))
    this.noise=new Float64Array(T); this.marks=Array.from({length:64},()=>new Float64Array(2*SHIFTS*BLOCKS.length)); this.best=this.letter=null; this.last=0}
  /** What is heard in the next samples: [{letter, or null if damaged; lowest; slot in ms; above: dB above the noise}] */
  add(samples){const out=[]
    for(const x of samples){this.block.push(x-2*this.a+this.b); this.b=this.a; this.a=x
      if(this.start+this.block.length>=Math.floor((this.now+1)*this.rate/100)){const h=this.over(); if(h) out.push(h); this.start+=this.block.length; this.now++; this.block.length=0}}
    return out}
  get ready(){return this.now>=150}
  energies(blocks){const n=this.now%16,o=(this.now+16-blocks)%16,e=new Float64Array(this.T)
    for(let i=0;i<this.T;i++) e[i]=(this.re[n][i]-this.re[o][i])**2+(this.im[n][i]-this.im[o][i])**2
    return e}
  over(){
    const {now,T,block:s}=this,n=now%16,o=(now+15)%16
    for(let t=0;t<T;t++){const f=this.hz[t]/this.rate,p=2*Math.PI*(f*this.start%1),c=Math.cos(2*Math.PI*f),d=Math.sin(2*Math.PI*f); let x=Math.cos(p),y=Math.sin(p),re=0,im=0
      for(let i=0;i<s.length;i++){re+=s[i]*x; im-=s[i]*y; const z=x*c-y*d; y=x*d+y*c; x=z}
      this.re[n][t]=this.re[o][t]+re; this.im[n][t]=this.im[o][t]+im}
    if(now<50) return
    let e=this.energies(5)
    if(now<150){for(let t=0;t<T;t++) this.noise[t]+=e[t]/100+1e-14; return}
    for(let t=0;t<T;t++) this.noise[t]=Math.max(1e-14,this.noise[t]*(e[t]>this.noise[t]?1.003:.997))
    this.tones=e; let heard
    BLOCKS.forEach((blocks,k)=>{
      const e=this.energies(blocks-1); for(let t=0;t<T;t++) e[t]*=5/(blocks-1)/this.noise[t]
      for(let h=0;h<SHIFTS;h++){const sum=[0,0]; for(let i=0;i<16;i++) sum[i%2]+=e[4*h+i]
        MARK.forEach((v,i)=>{const m=this.marks[(now+blocks*(5-i))%64],at=2*(k*SHIFTS+h),x=e[4*h+2*v+i%2]; m[at]+=x/(sum[i%2]+.004); m[at+1]+=x})}
      const l=this.letter; if(l&&l.k===k&&l.end===now) heard=this.slot(e)})
    this.look(); this.marks[now%64].fill(0); return heard}
  look(){const {now}=this,m=this.marks[now%64],least=this.letter?this.letter.share:6*.42
    BLOCKS.forEach((blocks,k)=>{if(now<this.last+6*blocks) return
      for(let h=0;h<SHIFTS;h++){const share=m[2*(k*SHIFTS+h)],strength=m[2*(k*SHIFTS+h)+1],b=this.best
        if(share>least&&(!b||(b.k===k&&b.h===h?strength>b.strength:share>b.share))) this.best={k,h,share,strength,end:now}}})
    const b=this.best; if(b&&now>=b.end+(BLOCKS[b.k]>>1)){this.best=null; this.letter={...b,place:0,end:b.end+BLOCKS[b.k],sums:new Float64Array(64)}}}
  slot(e){const l=this.letter; let sum=.004; for(let v=0;v<8;v++) sum+=e[4*l.h+2*v+l.place%2]
    VALUES.forEach((v,n)=>l.sums[n]+=e[4*l.h+2*v[l.place]+l.place%2]/sum); l.end+=BLOCKS[l.k]
    if(++l.place<5) return
    let best=0; l.sums.forEach((s,i)=>{if(s>l.sums[best]) best=i})
    const clear=l.sums.every((s,i)=>i===best||l.sums[best]-s>.8); this.letter=null
    if(clear){this.last=this.now; this.best=null}
    if(clear||l.share>6*.58) return {letter:clear?LETTERS[best]:null,lowest:STEP*(17+4*l.h),slot:10*BLOCKS[l.k],above:Math.round(10*Math.log10(l.strength/6))}}
}
if(typeof module!=='undefined') module.exports={LETTERS,Decoder,samples}
