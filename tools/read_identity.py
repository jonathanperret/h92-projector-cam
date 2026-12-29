"""Reads the flash chip's unique number and security registers into OUT (dumps/flash-identity.bin, for the emulator); shows its status registers.
    python3 tools/read_identity.py OUT      a new file; disk mode, patched firmware, broker running; take the camera first
Runs ram/identity.s from the camera's RAM (run_ram.py: it puts everything back). Does not write the flash. The numbers are read twice.
The file: 16 bytes, unique number, then 3 x 1024, security registers 1 to 3."""
import struct,sys
from run_ram import loaded,word
STATUS,UNIQUE,READS,READ=8,20,12,260
def split(raw):
    """The two status registers, then the contents of the file, without the dummy bytes."""
    s,u,r=raw[:STATUS],raw[STATUS:][:UNIQUE],raw[STATUS+UNIQUE:]
    return s,u[4:]+b''.join(r[i*READ+1:][:256] for i in range(READS))
def fetch(c):
    d=c.xfer(b'\xf1\xf1'.ljust(14,b'\0')+b'GP',12)
    assert len(d)==12 and d[:4]==b'H92I','answer '+d.hex(' ')
    at,cpsr=struct.unpack('<2I',d[4:]); print(f'buffers at {at:#x}, cpsr {cpsr:#x}')
    return split(c.read(at,STATUS+UNIQUE+READS*READ))
def main(out):
    from gpmem import Cam
    c=Cam()
    try:
        print(f"drawn objects allowed, 0xB36C0: {word(c,0xb36c0)}; check passed, 0xB39C4: {word(c,0xb39c4)}")
        with loaded(c,'identity.bin'): a=fetch(c); b=fetch(c)
    finally: c.c.close()
    assert a==b,'two reads differ: nothing kept'
    s,a=a; print('status registers 0 and 1, each read 4 times:',s.hex(' '))
    assert s==s[:1]*4+s[4:5]*4 and 0xa5 not in s,'the status registers were not read'
    for i in(1,2,3): print(f'security register {i}:','locked for good' if s[4]>>(2+i)&1 else 'not locked')
    for i in range(16,len(a),256): print(f'{i:#x}: {len(set(a[i:i+256]))} different values')
    open(out,'xb').write(a); print(out,len(a),'bytes')
if __name__=='__main__':
    if len(sys.argv)!=2: sys.exit(__doc__)
    main(sys.argv[1])
