// Pictures in parts that can each be drawn without the others: a run of 16 x 16 pixel units of a baseline JPEG, with where it belongs. What is the same
// in every such file is not sent. A part: PICTURE, which no UTF-8 text contains, 3 bytes of the picture's hash, the part's number, how many there are,
// the units across and down, the quality, the first unit (2 bytes), how many units, their coded data without the stuffed zeros
//   pictureParts(rgba, across, down, quality, most) gives the parts, of up to `most` bytes.   pictureFile(part) gives a JPEG file one unit high
const PICTURE=254,PART_HEAD=12
// The tables of the JPEG standard, annex K: Huffman, as in a file, and quantisation at quality 50, in zigzag order
const bytesOf=t=>Uint8Array.from(atob(t),c=>c.charCodeAt(0))
const DHT=bytesOf('AAABBQEBAQEBAQAAAAAAAAAAAQIDBAUGBwgJCgsQAAIBAwMCBAMFBQQEAAABfQECAwAEEQUSITFBBhNRYQcicRQygZGhCCNCscEVUtHwJDNicoIJChYXGBkaJSYnKCkqNDU2Nzg5OkNERUZHSElKU1RVVldYWVpjZGVmZ2hpanN0dXZ3eHl6g4SFhoeIiYqSk5SVlpeYmZqio6Slpqeoqaqys7S1tre4ubrCw8TFxsfIycrS09TV1tfY2drh4uPk5ebn6Onq8fLz9PX29/j5+gEAAwEBAQEBAQEBAQAAAAAAAAECAwQFBgcICQoLEQACAQIEBAMEBwUEBAABAncAAQIDEQQFITEGEkFRB2FxEyIygQgUQpGhscEJIzNS8BVictEKFiQ04SXxFxgZGiYnKCkqNTY3ODk6Q0RFRkdISUpTVFVWV1hZWmNkZWZnaGlqc3R1dnd4eXqCg4SFhoeIiYqSk5SVlpeYmZqio6Slpqeoqaqys7S1tre4ubrCw8TFxsfIycrS09TV1tfY2dri4+Tl5ufo6ery8/T19vf4+fo=')
const QUANT=[bytesOf('EAsMDgwKEA4NDhIREBMYKBoYFhYYMSMlHSg6Mz08OTM4N0BIXE5ARFdFNzhQbVFXX2JnaGc+TXF5cGR4XGVnYw=='),bytesOf('ERISGBUYLxoaL2NCOEJjY2NjY2NjY2NjY2NjY2NjY2NjY2NjY2NjY2NjY2NjY2NjY2NjY2NjY2NjY2NjY2NjYw==')]
const ZIGZAG=[]; for(let s=0;s<15;s++) for(let i=0;i<=s;i++){const [y,x]=s%2?[i,s-i]:[s-i,i]; if(x<8&&y<8) ZIGZAG.push(8*y+x)}
const HUFFMAN={}; for(let i=0;i<DHT.length;){const name=DHT[i],codes=HUFFMAN[name]=[]; let at=i+17,c=0; for(let bits=1;bits<=16;bits++,c*=2) for(let n=DHT[i+bits];n;n--) codes[DHT[at++]]=[c++,bits]; i=at}
const quantised=(quality,t)=>QUANT[t].map(q=>Math.max(1,Math.min(255,Math.floor((q*(quality<50?5000/quality:200-2*quality)+50)/100))))
const COSINE=Float64Array.from({length:64},(_,i)=>Math.cos((2*(i%8)+1)*(i>>3)*Math.PI/16)*(i<8?Math.SQRT1_2:1)/2)
/** The 6 blocks of each unit, 4 of brightness and 2 of colour, transformed, in zigzag order */
function transformed(rgba,across,down){
  const all=[],width=16*across; for(let u=0;u<across*down;u++){
    const parts=Array.from({length:6},()=>new Float64Array(64)); for(let y=0;y<16;y++) for(let x=0;x<16;x++){
      const p=4*((Math.floor(u/across)*16+y)*width+u%across*16+x),r=rgba[p],g=rgba[p+1],b=rgba[p+2],c=(y>>1)*8+(x>>1)
      parts[(y>>3)*2+(x>>3)][(y&7)*8+(x&7)]=.299*r+.587*g+.114*b-128; parts[4][c]+=(-.168736*r-.331264*g+.5*b)/4; parts[5][c]+=(.5*r-.418688*g-.081312*b)/4}
    all.push(parts.map(b=>{const t=new Float64Array(64),o=new Float64Array(64)
      for(let y=0;y<8;y++) for(let k=0;k<8;k++){let s=0; for(let x=0;x<8;x++) s+=b[8*y+x]*COSINE[8*k+x]; t[8*y+k]=s}
      for(let k=0;k<8;k++) for(let j=0;j<8;j++){let s=0; for(let y=0;y<8;y++) s+=t[8*y+k]*COSINE[8*j+y]; o[8*j+k]=s} return ZIGZAG.map(i=>o[i])}))}
  return all}
function pictureParts(units,across,down,quality,most){
  const tables=[quantised(quality,0),quantised(quality,1)],parts=[]; let open=null
  const coded=(unit,before)=>{const out=[],after=[...before],size=v=>32-Math.clz32(Math.abs(v)),value=(v,n)=>n&&out.push([v<0?v+2**n-1:v,n])
    unit.forEach((block,i)=>{const t=i<4?0:1,plane=i<4?0:i-3,q=block.map((v,k)=>Math.round(v/tables[t][k])),step=q[0]-after[plane]; after[plane]=q[0]; let n=size(step),run=0; out.push(HUFFMAN[t][n]); value(step,n)
      for(let k=1;k<64;k++){const v=q[k]; if(!v){run++; continue} for(;run>15;run-=16) out.push(HUFFMAN[16+t][240]); n=size(v); out.push(HUFFMAN[16+t][run*16+n]); value(v,n); run=0}
      if(run) out.push(HUFFMAN[16+t][0])}); return {out,after,bits:out.reduce((a,[,n])=>a+n,0)}}
  units.forEach((unit,u)=>{let c=open&&coded(unit,open.after); if(!open||open.bits+c.bits>8*(most-PART_HEAD)||open.count===255){c=coded(unit,[0,0,0]); parts.push(open={first:u,count:0,bits:0,out:[]})}
    open.out.push(...c.out); open.bits+=c.bits; open.after=c.after; open.count++})
  const files=parts.map(p=>{const b=new Uint8Array(PART_HEAD+Math.ceil(p.bits/8)).fill(255,PART_HEAD); let at=8*PART_HEAD      // the last byte is filled with ones
    for(const [v,n] of p.out) for(let i=n-1;i>=0;i--,at++) if(!(v>>i&1)) b[at>>3]&=~(128>>(at&7)); b.set([PICTURE,0,0,0,0,0,across,down,quality,p.first>>8,p.first&255,p.count]); return b})
  let hash=5381; for(const b of files) for(const x of b) hash=(hash*33+x)%16777216
  files.forEach((b,i)=>b.set([hash>>16,hash>>8&255,hash&255,i,files.length],1)); return files}
function pictureFile(part){
  const wide=16*part[11],segment=(kind,...b)=>[255,kind,b.length+2>>8,b.length+2&255,...b],data=[]; for(const x of part.subarray(PART_HEAD)){data.push(x); if(x===255) data.push(0)}
  return Uint8Array.from([255,216,...segment(219,0,...quantised(part[8],0),1,...quantised(part[8],1)),...segment(192,8,0,16,wide>>8,wide&255,3,1,34,0,2,17,1,3,17,1),...segment(196,...DHT),...segment(218,3,1,0,2,17,3,17,0,63,0),...data,255,217])}
