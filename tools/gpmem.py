"""Read the camera's memory through the broker, with Generalplus's vendor commands (docs/notes/bootrom.md, docs/notes/firmware.md). As a program it only reads.
    python3 tools/gpmem.py OUT ADDR LEN          one 32-bit word at a time (FD28)
    python3 tools/gpmem.py OUT ADDR LEN CHUNK    blocks of CHUNK bytes, a multiple of 512 (FF28): BootROM only
OUT `-` prints a hex dump instead of writing a file."""
import os,struct,sys
sys.path.insert(0,os.path.dirname(os.path.abspath(__file__)))
import gpbroker
class Cam:
    def __init__(s):
        s.c=gpbroker.Client(); s.c.k.settimeout(20); s.tag=0x2000
        d=s.c.call('open'); print(d); s.rom=d['id']=='1b3f:8006'
        rnd=os.urandom(7); d=s.xfer(b'\xf0\xf0'+rnd.ljust(12,b'\0')+b'GP',2)
        if d!=(sum(rnd)^0x4750).to_bytes(2,'big'): raise SystemExit(f'handshake {d.hex()}')
    def xfer(s,cdb,n):
        s.tag+=1
        s.c.out.write(struct.pack('<4sIIBBB',b'USBC',s.tag,n,0x80,0,len(cdb))+cdb.ljust(16,b'\0'))
        data=b''
        for _ in range(4+n//512):
            try: r=s.c.inp.read(max(512,(n+511)//512*512))
            except OSError as x:
                if x.errno==32: s.c.inp.clear_halt(); print('(stall on the data stage, cleared)'); continue
                raise OSError(f'after {len(data)} bytes: {x}')
            if len(r)==13 and r[:4]==b'USBS':
                if r[12] or r[4:8]!=struct.pack('<I',s.tag): raise OSError('status '+r.hex(' ')+f' after {len(data)} bytes {data[:16].hex(" ")}')
                return data
            data+=r
        raise OSError('no status')
    def data(s,cdb,n):
        """For a command that the camera may not survive: its data only, one packet. If it goes on, `status` reads the rest."""
        s.tag+=1
        s.c.out.write(struct.pack('<4sIIBBB',b'USBC',s.tag,n,0x80,0,16)+cdb)
        return s.c.inp.read(512)
    def status(s): return s.c.inp.read(512)
    def sense(s): return s.xfer(b'\x03\x00\x00\x00\x12\x00',18)
    def word(s,a):
        d=s.xfer(b'\xfd\x28'+struct.pack('>I',a).ljust(12,b'\0')+b'GP',4)
        if len(d)!=4: raise OSError(f'{len(d)} of 4 bytes at {a:#x}')
        return d[::-1]    # sent most significant byte first; given back here in memory order
    def read(s,a,n):
        if a%4 or n%4: raise ValueError('address and length: multiples of 4')
        return b''.join(s.word(a+i) for i in range(0,n,4))
    def send(s,cdb,b):
        s.tag+=1
        s.c.out.write(struct.pack('<4sIIBBB',b'USBC',s.tag,len(b),0,0,16)+cdb)
        s.c.out.write(b)
        r=s.c.inp.read(512)
        if len(r)!=13 or r[:8]!=b'USBS'+struct.pack('<I',s.tag) or r[12]: raise OSError('status '+r.hex(' '))
    def write_word(s,a,b):
        """b: 4 bytes in memory order. BootROM, or disk mode with the patched firmware; the broker passes only a few addresses."""
        if a%4 or len(b)!=4: raise ValueError('one aligned word')
        s.send(b'\xfd\x2a'+struct.pack('>I',a).ljust(12,b'\0')+b'GP',b[::-1])
    def write_block(s,a,b):
        """512 bytes (FF2A). BootROM only; the broker passes one address."""
        if len(b)!=512: raise ValueError('one block of 512 bytes')
        s.send(b'\xff\x2a'+struct.pack('>IBH',a,3,1).ljust(12,b'\0')+b'GP',b)
    def block(s,a,n):
        d=s.xfer(b'\xff\x28'+struct.pack('>IBH',a,3,n//512).ljust(12,b'\0')+b'GP',n)
        if len(d)!=n: raise OSError(f'{len(d)} of {n} bytes at {a:#x}')
        return d
if __name__=='__main__':
    out,a,n=sys.argv[1],int(sys.argv[2],0),int(sys.argv[3],0); k=int(sys.argv[4],0) if len(sys.argv)>4 else 0
    if a%4 or n%4 or k%512: raise SystemExit('address and length: multiples of 4; chunk: a multiple of 512')
    m=Cam(); got=b''
    try:
        while len(got)<n: got+=m.block(a+len(got),min(k,n-len(got))) if k else m.word(a+len(got))
    except Exception as x:
        print('stopped at',hex(a+len(got)),x)
        try: print('sense',m.sense().hex(' '))
        except Exception as y: print('sense:',y)
    finally:
        if out=='-':
            for i in range(0,len(got),16): print(f'{a+i:08x}  {got[i:i+16].hex(" ")}')
        else: open(out,'wb').write(got); print(out,len(got),'bytes')
        m.c.close()
