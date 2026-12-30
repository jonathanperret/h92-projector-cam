"""Sends test pictures to the app `display` (sdk/h92/examples/display.rs) and tells how far they get. Under a minute:
    .venv/bin/python tools/pictures_probe.py             pictures in one transfer, then in smaller ones; stops at the first failure
    .venv/bin/python tools/pictures_probe.py --whole     only this: the camera takes the picture in one DMA of 153600 bytes. On
                                                         2026-12-30 it took none so, and USB hung later
The program display/ must not run at the same time."""
import struct,sys,time
import usb.core
import _h92
from h92_tools import usb_link
N=153600; NAMES='begins cancels left piece filled received EP12DMA EP12_CTRL IRQ_FLAG IRQ_ENABLE UDLCIF UDLCIE'.split()
class Camera:
    def __init__(s):
        s.d=next(iter(usb.core.find(idVendor=0x1209,idProduct=1,find_all=True,backend=usb_link.backend())),None)
        if s.d is None: sys.exit('the app is not on USB')
    def begin(s,piece): s.d.ctrl_transfer(0x41,1,piece//512,0,b'',2000)
    def state(s): return dict(zip(NAMES,struct.unpack('<12I',bytes(s.d.ctrl_transfer(0xC1,2,0,0,48,2000)))))
def tell(c):
    try: s=c.state()
    except usb.core.USBError as x: print('  endpoint 0 does not answer:',x); return None
    print('  '+' '.join(f'{k}={v:#x}' for k,v in s.items()),flush=True); return s
def picture(colour): return struct.pack('<H',colour)*(N//2)
def attempt(c,piece,transfer,count):
    """`count` pictures, each in transfers of so many bytes. Whether all went through."""
    print(f'{count} pictures, DMA of {piece or N//3}, transfers of {transfer}',flush=True)
    before=tell(c)
    if before is None: return False
    sent=0; t=time.time()
    try:
        c.begin(piece)
        for i in range(count):
            p=picture((0xF800,0x07E0,0x001F,0xFFFF)[i%4])
            for o in range(0,N,transfer): sent+=c.d.write(2,p[o:o+transfer],1500)
    except usb.core.USBError as x:
        print(f'  FAILED after {sent} bytes in whole transfers: {x!r}'); s=tell(c)
        # Tells what the DMA had left at the cancel
        if s:
            print(f'  the camera had {s["filled"]} bytes of the picture, and the DMA {s["EP12DMA"]&0xFFFFFF} of {s["piece"]} left')
            try: c.begin(512); tell(c)
            except usb.core.USBError as x: print('  and no new beginning:',x)
        return False
    t=time.time()-t; time.sleep(.1); s=tell(c)
    came=s['received']-before['received'] if s else 0
    print(f'  {"ok" if came==count else "WRONG"}: {came} of {count} came whole, {count/t:.0f} a second'); return came==count
def main():
    c=Camera()
    # How far the app's main program got
    try: print(bytes(c.d.ctrl_transfer(0xC1,1,0,1,4096,2000)).decode(),end='')
    except usb.core.USBError as x: print('the link does not answer:',x)
    if '--whole' in sys.argv: good=attempt(c,N,N,4)
    else: good=all(attempt(c,0,*a) for a in ((512,1),(N//3,4),(N,4),(N,200)))
    print('all good' if good else 'stopped'); sys.exit(not good)
if __name__=='__main__': main()
