"""Send the K27's `F0F0` handshake to the camera in disk mode, through the broker, and print what comes back. Nothing else is sent.
    python3 tools/handshake.py
On the K27 the answer is 2 bytes: the sum of the 7 random bytes XOR 0x4750, most significant byte first."""
import os,struct,sys
sys.path.insert(0,os.path.dirname(os.path.abspath(__file__)))
import gpbroker
c=gpbroker.Client(); c.k.settimeout(20); print(c.call('open'))
rnd=os.urandom(7); tag=0x4839; cdb=b'\xf0\xf0'+rnd.ljust(12,b'\0')+b'GP'
c.out.write(struct.pack('<4sIIBBB',b'USBC',tag,2,0x80,0,len(cdb))+cdb)
print('sent',cdb.hex(' '),'expecting',(sum(rnd)^0x4750).to_bytes(2,'big').hex(' '),'if this firmware is like the K27\'s')
for _ in range(3):
    try: r=c.inp.read(512)
    except OSError as x:
        print('read:',x)
        if x.errno==32: c.inp.clear_halt(); print('(the camera stalled the data stage: cleared)'); continue
        break
    print('got',len(r),'bytes:',r.hex(' '))
    if len(r)==13 and r[:4]==b'USBS': print('status',r[12],'residue',struct.unpack('<I',r[8:12])[0]); break
c.close()
