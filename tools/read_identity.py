"""Reads the flash chip's unique number and security registers into dumps/flash-identity.bin, for the emulator.
    python3 tools/read_identity.py          disk mode, patched firmware, broker running; take the camera first
Runs ram/identity.s from the camera's RAM (run_ram.py: it puts everything back). Does not write the flash. The numbers are read twice.
The file: 16 bytes, unique number, then 3 x 256, security registers 1 to 3."""
import os,struct
from run_ram import loaded,word
UNIQUE,REGISTER=20,260
def split(raw):
    regs=[raw[UNIQUE+i*REGISTER:][:REGISTER] for i in range(3)]
    return raw[4:UNIQUE]+b''.join(r[1:257] for r in regs)
def fetch(c):
    d=c.xfer(b'\xf1\xf1'.ljust(14,b'\0')+b'GP',12)
    assert len(d)==12 and d[:4]==b'H92I','answer '+d.hex(' ')
    at,cpsr=struct.unpack('<2I',d[4:]); print(f'buffers at {at:#x}, cpsr {cpsr:#x}')
    return split(c.read(at,UNIQUE+3*REGISTER))
def main():
    from gpmem import Cam
    c=Cam()
    try:
        print(f"drawn objects allowed, 0xB36C0: {word(c,0xb36c0)}; check passed, 0xB39C4: {word(c,0xb39c4)}")
        with loaded(c,'identity.bin'): a=fetch(c); b=fetch(c)
    finally: c.c.close()
    assert a==b,'two reads differ: nothing kept'
    for i,n in ((0,16),(16,256),(272,256),(528,256)): print(i,len(set(a[i:i+n])),'different values')
    out=os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))),'dumps','flash-identity.bin')
    open(out,'xb').write(a); print(out,len(a),'bytes')
if __name__=='__main__': main()
