"""Runs our own code (ram/hello.bin) from the camera's RAM, then puts everything back. Disk mode, patched firmware, broker running.
    python3 tools/run_ram.py             load, run, put back
    python3 tools/run_ram.py --look      only reads: the state of the camera and where the code would go
The code goes near the top of the largest free gap of the firmware's heap, checked first. The pointer to the USB command dispatcher then leads to it.
Does not touch the flash; unplugging USB or switching off also puts the pointer back."""
import os,struct,sys
import _h92
from h92_tools import run_ram
from h92_tools.gpbroker import CODE,HOOK,STOCK
from h92_tools.run_ram import CACHE,HEAP,Started,flush,gaps,place,put_back,word,write
DIR=os.path.join(os.path.dirname(os.path.abspath(__file__)),'ram')
def loaded(c,name,wait=1,look=False):
    """Code of ram/ in the camera's RAM, by the name of its file: h92_tools.run_ram.loaded"""
    return run_ram.loaded(c,os.path.join(DIR,name),wait,look)
def call(c,x):
    d=c.xfer(b'\xf1\xf1'+struct.pack('>I',x).ljust(12,b'\0')+b'GP',24)
    assert len(d)==24 and d[:4]==b'H92!','answer '+d.hex(' ')
    n,y,pc,cpsr,sp=struct.unpack('<5I',d[4:]); print(f'F1F1 {x:#x}: call {n}, result {y:#x}, code at {pc:#x}, cpsr {cpsr:#x}, sp {sp:#x}')
    assert y==(x*x+92)&0xffffffff,'wrong result'
    return n,pc
def run(c,look=False,wait=1):
    with loaded(c,'hello.bin',wait,look) as at:
        if look: return
        for i,x in enumerate((5,0x1234,0xdeadbeef)): assert call(c,x)==(i+1,at)
        assert word(c,HOOK)==at; print('stock commands still answer through our code')
    print('PASS')
if __name__=='__main__':
    if set(sys.argv[1:])-{'--look'}: sys.exit(__doc__)
    from gpmem import Cam
    c=Cam()
    run(c,'--look' in sys.argv); c.c.close()
