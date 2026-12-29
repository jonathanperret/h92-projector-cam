"""Draws on the camera's screen with our own code (ram/screen.bin), run from RAM. Disk mode, patched firmware, broker running.
    python3 tools/screen.py [SECONDS]     moves the pattern for that long (default 10); the last picture stays
The code and the pointer are put back (see run_ram.py), the firmware's picture is not. Taken from the K27. Does not touch the flash."""
import struct,sys,time
import run_ram
FRAME,SIZE=0xd05001e0,240*320*2
SENDING=0xd1a5c               # not 0 while the firmware itself has a frame on its way to the panel
def draw(c,n):
    d=c.xfer(b'\xf1\xf1'+struct.pack('>I',n).ljust(12,b'\0')+b'GP',24)
    assert len(d)==24 and d[:4]==b'H92!','answer '+d.hex(' ')
    return struct.unpack('<5I',d[4:])
def show(c,seconds,wait=1):
    fb=run_ram.word(c,FRAME)
    assert run_ram.word(c,run_ram.HEAP+4)<=fb<=0x800000-SIZE and not any(a<fb+SIZE and fb<b for a,b in run_ram.gaps(c)),f'frame buffer {fb:#x} is not in a used part of the heap'
    assert run_ram.word(c,SENDING)==0,'the firmware is drawing: not touched'
    with run_ram.loaded(c,'screen.bin',wait):
        n,t=0,time.time()
        while not n or time.time()-t<seconds:
            assert draw(c,n)[1]==fb+SIZE,'the frame buffer has moved'
            n+=1
        t=time.time()-t; print(f'frame buffer {fb:#x}: {n} frames in {t:.1f} s, {n/t:.1f} frames per second')
if __name__=='__main__':
    from gpmem import Cam
    c=Cam()
    show(c,float(sys.argv[1]) if len(sys.argv)>1 else 10); c.c.close()
