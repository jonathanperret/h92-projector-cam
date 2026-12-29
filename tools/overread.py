"""Over-read probe, read-only. Send the F0F0 handshake but declare a larger USB IN transfer length than the 2-byte answer,
and show whatever comes back. If the firmware sizes its reply from the host length, bytes past offset 2 are leaked memory.
Nothing is written to the camera. Worst case is a stall (handled) or a hang needing a power cycle.
    python3 tools/overread.py [LEN ...]        default: 2 16 64 512"""
import os,struct,sys
sys.path.insert(0,os.path.dirname(os.path.abspath(__file__)))
import gpbroker
lens=[int(x,0) for x in sys.argv[1:]] or [2,16,64,512]
c=gpbroker.Client(); c.k.settimeout(20); print(c.call('open'))
tag=0x5000
def probe(n):
    global tag; tag+=1
    rnd=bytes(range(0x11,0x18))                       # fixed, so a 0x43 0x47-style answer stands out
    cdb=b'\xf0\xf0'+rnd.ljust(12,b'\0')+b'GP'         # 16 bytes
    c.out.write(struct.pack('<4sIIBBB',b'USBC',tag,n,0x80,0,len(cdb))+cdb)
    data=b''; csw=None
    for _ in range(6+n//512):
        try: r=c.inp.read(max(512,(n+511)//512*512))
        except OSError as x:
            if x.errno==32: c.inp.clear_halt(); print('   (stall, cleared)'); 
            else: print('   read:',x)
            if x.errno==32: continue
            break
        if len(r)==13 and r[:4]==b'USBS': csw=r; break
        data+=r
    exp=(sum(rnd)^0x4750).to_bytes(2,'big')
    print(f'  len={n:4d} got {len(data):4d} bytes; first2={data[:2].hex()} (answer {exp.hex()})',
          'status '+(f'{csw[12]} residue {struct.unpack("<I",csw[8:12])[0]}' if csw else '—'))
    if len(data)>2 and any(data[2:]): 
        for i in range(0,min(len(data),256),16): print(f'    +{i:03x}  {data[i:i+16].hex(" ")}')
for n in lens: probe(n)
c.close()
