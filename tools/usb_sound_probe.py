"""Looks at the camera's USB endpoint 7, meant for sound, while the app usb_sound_probe (sdk/h92/examples) runs on it.
    .venv/bin/python tools/usb_sound_probe.py          all tests, then back to the stock firmware's disk
    .venv/bin/python tools/usb_sound_probe.py stay     the same, but the app goes on for 20 s more
    .venv/bin/python tools/usb_sound_probe.py leave    only back to the disk
Nothing is recorded: the bytes that the camera sends are numbers."""
import array,struct,sys,time
import usb.core
import usb.backend.libusb1 as libusb
BASE=0xD1100000; SIZE=256; LENGTHS=(44,46,44,128)
NAMES={0x8:'EP7DMA',0xc:'EP7DA',0x174:'EPIFALTIF',0x1c0:'EP7CTL',0x1c4:'EP7RPTR',0x1c8:'EP7WPTR',0x1d0:'EP7VB',0x3b8:'UDC_STATUS',0x400:'DLCIF',0x404:'DLCIE'}
class Lengths(libusb._IsoTransferHandler):
    """Keeps the length of each packet, which pyusb adds up and forgets."""
    last=[]
    def submit(s,ctx=None):
        n=super().submit(ctx)
        Lengths.last=[(p.actual_length,p.status) for p in libusb._get_iso_packet_list(s.transfer.contents)]
        return n
libusb._IsoTransferHandler=Lengths
class Probe:
    def __init__(s,wait=20):
        t=time.time()
        while not (d:=usb.core.find(idVendor=0x1209,idProduct=1)):
            if time.time()-t>wait: sys.exit('no probe on USB')
            time.sleep(.2)
        s.d=d; d.set_configuration()
        if d.product!='H92 sound probe': sys.exit(f'another app: {d.product}')
    def read(s,o): return struct.unpack('<I',s.d.ctrl_transfer(0xC0,1,BASE>>16,o,4))[0]
    def write(s,o,v): s.d.ctrl_transfer(0x40,1,BASE>>16,o,struct.pack('<I',v))
    def counts(s): return dict(zip(('given','sent','dma done','last ms'),struct.unpack('<4I',s.d.ctrl_transfer(0xC0,2,0,0,16))))
    def ask(s,what,value=0): s.d.ctrl_transfer(0x40,what,value,0,b'')
    def registers(s): return ' '.join(f'{n}={s.read(o):#x}' for o,n in NAMES.items())
    def packets(s,n):
        """What comes in n frames: a list of packets, empty ones included."""
        b=array.array('B',bytes(n*SIZE)); s.d._ctx.managed_claim_interface(s.d,3)
        s.d._ctx.backend.iso_read(s.d._ctx.handle,0x87,3,b,2000)
        bad=[p for p in Lengths.last if p[1]]
        if bad: print(f'    {len(bad)} packets with an error, first {bad[0]}')
        return [b[i*SIZE:i*SIZE+l].tobytes() for i,(l,_) in enumerate(Lengths.last)]
def held(p):
    """Do the registers hold what is written? Not so where there is no endpoint."""
    good=True
    for o,v in ((0xc,0x20012340),(0x1d0,0xf),(0x1c0,1),(0x1c0,0)):
        p.write(o,v); r=p.read(o); good&=r==v; print(f'  {NAMES[o]}: wrote {v:#x}, reads {r:#x}')
    return good
def stream(p):
    p.ask(5,1); got=p.packets(200); c=p.counts(); p.ask(5,0)
    full=[g for g in got if g]; right=0; numbers=[]
    for g in full:
        if len(g)>=4 and g[0]==0xA5:
            n=struct.unpack_from('<H',g,2)[0]; numbers.append(n)
            right+=len(g)==g[1]==LENGTHS[n%4] and g[4:]==bytes(range(4,len(g)))
    missing=sum(b-a-1 for a,b in zip(numbers,numbers[1:]))
    print(f'  {len(full)} packets in {len(got)} frames, {right} right, {missing} missing between; lengths {sorted(set(map(len,full)))}; camera: {c}')
    if full and right<len(full): print('    first:',full[0][:24].hex(' '))
    return right
def dma(p,n):
    p.ask(6,n); got=p.packets(60); d=b''.join(got); want=b''.join(struct.pack('<I',0x5A000000|i) for i in range(n//4))
    print(f'  DMA of {n}: {len(d)} bytes, {"right" if d==want else "WRONG"}; lengths {[len(g) for g in got if g]}; camera: {p.counts()}')
def other_order(p):
    """The data first, then the endpoint on: the order of the interrupt endpoints"""
    for v in (0x80,0): p.write(0x1c0,v)
    p.write(0x1d0,0xf); a=p.read(0x1c8)
    for i in range(8): p.write(0x1cc,0x33221100+0x44444444*i&0xffffffff)
    print(f'  write pointer {a:#x}, after 32 bytes {p.read(0x1c8):#x}'); p.write(0x1c0,9)
    got=[g for g in p.packets(20) if g]; print(f'  data before the switch: {len(got)} packets, lengths {[len(g) for g in got]}; {got[0].hex(" ") if got else ""}')
def main(a):
    p=Probe()
    if a[:1]==['leave']: return p.ask(4)
    print('registers at rest:\n ',p.registers()); print('do they hold?'); ok=held(p); results=[]
    for setting in (1,5):
        print(f'interface 3, setting {setting}')
        try:
            p.d.set_interface_altsetting(3,setting); print(' ',p.registers())
            results.append(stream(p)); print(' ',p.registers()); other_order(p)
            for n in (64,1024): dma(p,n)
        except usb.core.USBError as e: print('  FAILED',e); results.append(0)
        try: p.ask(5,0); p.d.set_interface_altsetting(3,0)
        except usb.core.USBError as e: print('  FAILED',e)
    print(f'RESULT: registers {"hold" if ok else "DO NOT HOLD"}; right packets with setting 1: {results[0]}, with setting 5: {results[1]}')
    if a[:1]!=['stay']: p.ask(4)
if __name__=='__main__': main(sys.argv[1:])
