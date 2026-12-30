"""Read the camera's memory through the broker, with Generalplus's vendor commands (docs/notes/bootrom.md, docs/notes/firmware.md). As a program it only reads.
    python3 tools/gpmem.py OUT ADDR LEN          one 32-bit word at a time (FD28)
    python3 tools/gpmem.py OUT ADDR LEN CHUNK    blocks of CHUNK bytes, a multiple of 512 (FF28): BootROM only
OUT `-` prints a hex dump instead of writing a file."""
import sys
import _h92
from h92_tools import gpmem
from h92_tools.gpmem import Cam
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
else: sys.modules[__name__]=gpmem
