"""ofdm.js and frame.py understand each other. Needs numpy and node:  $PY tools/modem/test_frame.py"""
import json,os,subprocess,sys
HERE=os.path.dirname(os.path.abspath(__file__)); sys.path.insert(0,HERE)
import numpy as np,frame
OFDM=HERE+'/../letters/phone/ofdm.js'; TEXT='Ça marche ? 0123456789 '
SEND="const O=require(require('path').resolve(process.argv[1])),b=new TextEncoder().encode(process.argv[2].repeat(+process.argv[4])),x=O.encode(b,+process.argv[5],{mode:+process.argv[3]}); process.stdout.write(Buffer.from(x.buffer))"
HEAR="const O=require(require('path').resolve(process.argv[1])),d=require('fs').readFileSync(0),x=new Float32Array(d.buffer.slice(d.byteOffset,d.byteOffset+d.length)); console.log(JSON.stringify(new O.Receiver(+process.argv[2]).add(x).map(f=>({...f,bytes:[...f.bytes]}))))"
node=lambda *a,**k:subprocess.run(['node','-e',*a],check=True,capture_output=True,**k).stdout
def air(x,g):
    y=np.zeros(len(x)+24000); y[9600:9600+len(x)]+=x; y[9632:9632+len(x)]-=.5*x; y[10160:10160+len(x)]+=.16*x; return y+g.normal(size=len(y))*np.sqrt((x**2).mean()/10**1.6*24000/3500)     # 16 dB
g=np.random.default_rng(3)
for mode in range(3):
    for times in (1,12):
        data=(TEXT*times).encode()
        for rate in (48000,44100):
            x=np.frombuffer(node(SEND,OFDM,TEXT,str(mode),str(times),str(rate*1.0001)),'<f4').astype(float); r=frame.decode(air(x,g),rate); assert r and r['bytes']==data and r['mode']==mode and abs(r['ppm']-100)<15,(mode,times,rate,r)
        r=json.loads(node(HEAR,OFDM,'48000',input=air(frame.encode(data,mode),g).astype('<f4').tobytes())); assert len(r)==1 and r[0]['right'] and bytes(r[0]['bytes'])==data and r[0]['mode']==mode,(mode,times,r)
assert frame.decode(g.normal(size=48000),48000) is None
print('PASS')
