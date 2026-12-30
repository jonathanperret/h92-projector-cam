"""Inverts the colours of the panel, or of both if they share the bus and the chip select, with our own code (ram/invert.bin), run from RAM.
Disk mode, patched firmware, projector on, broker running.
    python3 tools/invert.py [SECONDS [TIMES]]     inverted for that long (default 2), that many times (default 1)
The normal colours come back at the end, also after an error or Ctrl-C, which waits for the end of a transfer. If they do not: switch the
camera off and on. The code and the pointer are put back (see run_ram.py). Does not touch the flash."""
import contextlib,signal,struct,sys,time
import run_ram
from screen import SENDING
INVERTED,NORMAL=0x21,0x20     # the stock firmware sends neither; the panel starts not inverted (docs/hardware/camera/screen.md)
WHY={0:'the pins or the display controller are not as expected: nothing sent',2:'a picture stays on its way: nothing sent'}
def send(c,command):
    d=c.xfer(b'\xf1\xf1'+struct.pack('>I',command).ljust(12,b'\0')+b'GP',24)
    assert len(d)==24 and d[:4]==b'H92!','answer '+d.hex(' ')
    r,a,b,before,after=struct.unpack('<5I',d[4:])
    print(f'command {command:#x}: '+('sent' if r==1 else WHY.get(r,f'result {r}'))+f'; pins {a:#x} then {b:#x}; R_TFT2_CTRL {before:#x} before, {after:#x} after')
    if r!=1: raise RuntimeError(WHY.get(r,'unknown result'))
    # bit 8, IOB0 (the read strobe), reads 0 on the camera though it is set to 1
    if (a&~0x100,b&~0x100)!=(command,0x2c): print(f'  but {command:#x} then 0x2c expected on the pins: the panel may not have got the command')
def normal(c):
    for i in range(5):
        try: return send(c,NORMAL)
        except Exception as x: print('normal colours:',x); last=x; time.sleep(.1)
    print('the colours may still be inverted: switch the camera off and on'); raise last
@contextlib.contextmanager
def interruptible():
    """Ctrl-C only between two transfers: one cut short would leave the camera waiting. Gives the function to wait with."""
    hit=[]; old={s:signal.signal(s,lambda *a:hit.append(1)) for s in(signal.SIGINT,signal.SIGTERM)}
    def wait(seconds):
        end=time.monotonic()+seconds
        while not hit and time.monotonic()<end: time.sleep(min(.05,max(0,end-time.monotonic())))
        if hit: hit.clear(); raise KeyboardInterrupt
    try: yield wait
    finally:
        for s,h in old.items(): signal.signal(s,h)
def show(c,seconds=2,times=1,wait=1):
    assert run_ram.word(c,SENDING)==0,'the stock firmware is drawing: not touched'
    with interruptible() as pause,run_ram.loaded(c,'invert.bin',wait):
        try:
            for i in range(times):
                if i: pause(seconds)
                pause(0); send(c,INVERTED); pause(seconds); send(c,NORMAL)
        finally: normal(c)
if __name__=='__main__':
    try: seconds=float(sys.argv[1]) if len(sys.argv)>1 else 2; times=int(sys.argv[2]) if len(sys.argv)>2 else 1
    except ValueError: sys.exit(__doc__)
    if len(sys.argv)>3 or not 0<=seconds<=60 or not 1<=times<=100: sys.exit(__doc__)
    from gpmem import Cam
    c=Cam()
    try: show(c,seconds,times)
    finally: c.c.close()
