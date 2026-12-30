"""Puts our own code in the camera's RAM beside the stock firmware, and puts everything back. Disk mode, patched firmware, broker running.
The code goes near the top of the largest free gap of the firmware's heap, checked first. The pointer to the USB command dispatcher then
leads to it. Does not touch the flash; unplugging USB or switching off also puts the pointer back."""
import contextlib,struct,time
from .gpbroker import CODE,HOOK,STOCK
HEAP=0xB52AC                  # +0 first block, +4 and +8 bounds; a block starts with the next one's address and its own end
CACHE=0x1000                  # one way of the cache; it has 4 (read in the firmware: docs/hardware/soc/overview.md)
def word(c,a): return struct.unpack('<I',c.read(a,4))[0]
def gaps(c):
    b,low,high=struct.unpack('<3I',c.read(HEAP,12)); r=[]
    assert 0x100000<=low<high<=0x800000,f'heap bounds {low:#x} {high:#x}'
    for _ in range(2000):
        assert low<=b<high and b%4==0,f'heap block {b:#x}'
        nxt,end=struct.unpack('<2I',c.read(b,8))
        if not nxt: return r
        assert b<=end<=nxt,f'heap block {b:#x}: next {nxt:#x}, end {end:#x}'
        r.append((end+4,nxt)); b=nxt
    raise SystemExit('the heap list does not end')
def place(c,n):
    a,b=max(gaps(c),key=lambda g:g[1]-g[0]); at=CODE.start
    assert a+0x10000<=at and at+n<=min(b,CODE.stop),f'the code does not fit in the largest gap, {a:#x} to {b:#x}'
    print(f'largest free gap {a:#x} to {b:#x}; code at {at:#x}'); return at
def flush(c,at,n):
    """Reads other addresses that use the same cache lines, so that the code is in RAM and not only in the cache.
    Each twice in a row: a line filled by a read is replaced by the next fill, until a second read hits it."""
    for a in range(at&~15,at+n,16):
        for k in range(1,9): c.read(a-k*CACHE,4); c.read(a-k*CACHE,4)
def write(c,a,b):
    for i in range(0,len(b),4): c.write_word(a+i,b[i:i+4])
def put_back(c,at,old): write(c,at,old); assert c.read(at,len(old))==old; print('pointer and memory put back')
class Started(Exception):
    """Raised in `loaded`: the code has taken the camera over, and there is nothing left to put back."""
@contextlib.contextmanager
def loaded(c,path,wait=1,look=False):
    """Puts the code in RAM and the pointer on it; puts both back at the end. Gives the code's address."""
    started=False
    code=open(path,'rb').read(); n=len(code)
    if word(c,HOOK)==CODE.start and c.read(CODE.start,256)==code[:256]:
        # Left by a load that lost the camera half way: our own code; its variables, at the end, have changed
        c.write_word(HOOK,struct.pack('<I',STOCK)); print('the pointer of an interrupted load put back')
    assert word(c,HOOK)==STOCK,'the dispatcher pointer is not the stock one: nothing written'
    at=place(c,n); old=c.read(at,n); print(f'cache control {word(c,0xff000000):#x}')
    time.sleep(wait); assert c.read(at,n)==old,'this memory is in use: nothing written'
    if look: yield at; return
    try:
        write(c,at,code); flush(c,at,n); assert c.read(at,n)==code,'code read back wrong'
        assert place(c,n)==at,'the heap has changed'
        try: c.write_word(HOOK,struct.pack('<I',at)); yield at
        except Started: started=True
        finally:
            if not started: c.write_word(HOOK,struct.pack('<I',STOCK))
        if started: return
        assert word(c,HOOK)==STOCK
    except BaseException:
        try:
            if word(c,HOOK)==STOCK: put_back(c,at,old)    # not while the pointer leads there
        except Exception as x: print('memory not put back:',x)
        print('failed: if the camera no longer answers, unplug it and switch it off'); raise
    put_back(c,at,old)
