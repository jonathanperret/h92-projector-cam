// Hands the microphone's samples to the page, 20 ms at a time; plays nothing
registerProcessor('ear',class extends AudioWorkletProcessor{
  constructor(){super(); this.part=new Float32Array(960); this.n=0}
  process([input]){const x=input[0]; if(x) for(const s of x){this.part[this.n++]=s; if(this.n===960){this.port.postMessage(this.part); this.part=new Float32Array(960); this.n=0}} return true}})
