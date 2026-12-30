"""What makes the camera's USB endpoint 7, meant for sound, send? With the app usb_sound_probe (sdk/h92/examples) on the camera.
    .venv/bin/python tools/usb_sound_probe.py          all tries at full speed, then at high speed, then the stock firmware's disk
    .venv/bin/python tools/usb_sound_probe.py full     at full speed only
    .venv/bin/python tools/usb_sound_probe.py leave    only back to the disk
Each try is two lists of register accesses: one for the start, one for each packet that has gone. Endpoint 5 is tried first, in the
order of the stock firmware's webcam: its packets show that the computer's side works. Nothing is recorded: the data are numbers."""
import array,struct,sys,time
from collections import Counter
import usb.core
import usb.backend.libusb1 as libusb
BASE=0xD1100000; SIZE=256; FRAMES=24
CTL,RPTR,WPTR,FIFO,VB=0x1c0,0x1c4,0x1c8,0x1cc,0x1d0
DMA,DA,DLCIF,DLCIE=0x8,0xc,0x400,0x404
SENT,DONE5,DONE7=1<<23,1<<24,1<<25
class Lengths(libusb._IsoTransferHandler):
    """Keeps the length and status of each packet, which pyusb adds up and forgets."""
    last=[]
    def submit(s,ctx=None):
        try: return super().submit(ctx)
        finally: Lengths.last=[(p.actual_length,p.status) for p in libusb._get_iso_packet_list(s.transfer.contents)]
libusb._IsoTransferHandler=Lengths
# Steps of a list
def wr(o,v): return (o,v)
def on(o,v): return (1<<16|o,v)
def off(o,v): return (2<<16|o,v)
def until0(o,v): return (3<<16|o,v)
def fill(n): return (5<<16|FIFO,n)
def numbers(o): return (6<<16|o,0)
def look(o): return (7<<16|o,0)
def pause(us): return (8<<16,us)
class Probe:
    def __init__(s,wait=15):
        t=time.time()
        while not (d:=usb.core.find(idVendor=0x1209,idProduct=1)):
            if time.time()-t>wait: sys.exit('no probe on USB: it goes back to the disk by itself after 20 s')
            time.sleep(.2)
        s.d=d; d.set_configuration()
        if d.product!='H92 sound probe': sys.exit(f'another app: {d.product}')
    def read(s,o): return struct.unpack('<I',s.d.ctrl_transfer(0xC0,1,BASE>>16,o,4))[0]
    def ask(s,what,value=0,index=0,data=b''): s.d.ctrl_transfer(0x40,what,value,index,data)
    def words(s,what,index=0): b=bytes(s.d.ctrl_transfer(0xC0,what,0,index,64)); return struct.unpack(f'<{len(b)//4}I',b)
    def setting(s,interface,n): s.d.set_interface_altsetting(interface,n)
    def packets(s,endpoint,interface,n):
        """(length, status, data) for n frames, empty ones included"""
        b=array.array('B',bytes(n*SIZE)); s.d._ctx.managed_claim_interface(s.d,interface); Lengths.last=[]
        try: s.d._ctx.backend.iso_read(s.d._ctx.handle,endpoint,interface,b,1000)
        except usb.core.USBError as e: print('    transfer:',e)
        return [(l,st,b[i*SIZE:i*SIZE+l].tobytes()) for i,(l,st) in enumerate(Lengths.last)]
    def attempt(s,name,first,each=(),flag=SENT,endpoint=0x87,interface=3):
        """One line for a try; True if data came."""
        s.ask(7)
        for n,steps in enumerate((first,each)):
            b=b''.join(struct.pack('<2I',*x) for x in steps)
            for i in range(0,len(b),64): s.ask(6,n,0,b[i:i+64])
        s.ask(5,flag>>16,flag&0xffff); got=s.packets(endpoint,interface,FRAMES); turns,sent,done,last=s.words(2); log=s.words(3)
        ctl,r,w,d=(s.read(o) for o in (CTL,RPTR,WPTR,DMA)); s.ask(7)
        kinds=' '.join(f'{c}x({l},{st})' for (l,st),c in Counter(g[:2] for g in got).items()); full=[g[2] for g in got if g[0]]
        print(f'  {"***" if full else "   "} {name:44} (length,status) {kinds}; camera: lists {turns} sent {sent} dma {done}, {last} ms; CTL={ctl:#x} RPTR={r:#x} WPTR={w:#x} DMA={d:#x}'
              +(' log '+' '.join(f'{x:#x}' for x in log[:8]) if log else ''),flush=True)
        if full: print('        first',full[0][:20].hex(' '),'| second',full[1][:20].hex(' ') if full[1:] else '-',flush=True)
        return bool(full)
EMPTY=[on(CTL,0x80),off(CTL,0x80)]
# The order of the stock firmware's code to stop, 0x5DFBC and 0x5E04C, before each try
CLEAN=[off(CTL,0x7f),*EMPTY,wr(DMA,0),on(DMA,1<<30),until0(DMA,1<<30),wr(DMA,0),off(DLCIE,SENT|DONE7),wr(DLCIF,SENT|DONE7)]
# What the stock firmware's webcam writes at its start, and the maker's kit in one register more (0x3C8)
VIDEO=[wr(0x28,0x80030100),wr(0x150,1),wr(0x144,12),wr(0x14c,3),wr(0x200,4)]
def dma(n): return [numbers(DA),on(DMA,n),on(DMA,1<<31)]
def orders():
    def same(x): return CLEAN+x,x
    for n in (44,256): yield f'stock order, {n} bytes',*same([on(CTL,9),*EMPTY,fill(n)])
    yield 'stock order, flag enabled',*same([on(CTL,9),*EMPTY,fill(44),on(DLCIE,SENT)])
    for n in (4,44,46,128,255,256): yield f'on, empty, {n} bytes, valid',*same([off(CTL,8),on(CTL,1),*EMPTY,fill(n),on(CTL,8)])
    yield 'off, on, bytes, valid, never emptied',*same([off(CTL,9),on(CTL,1),fill(44),on(CTL,8)])
    yield 'on, bytes, valid, never emptied',*same([off(CTL,8),on(CTL,1),fill(44),look(WPTR),look(RPTR),on(CTL,8)])
    yield 'bytes, then on and valid at once',*same([off(CTL,9),*EMPTY,fill(44),look(WPTR),wr(CTL,9)])
    yield 'on and valid once, then only bytes',CLEAN+[on(CTL,9),fill(44)],[look(WPTR),look(RPTR),fill(44)]
    yield 'on, never valid',*same([on(CTL,1),*EMPTY,fill(44)])
    yield 'valid, never on',*same([on(CTL,8),fill(44)])
    yield 'five packets ahead',CLEAN+[on(CTL,1)]+[fill(44)]*5+[on(CTL,8)],[fill(44),on(CTL,8)]
    yield 'write pointer written',*same([off(CTL,8),on(CTL,1),*EMPTY,fill(44),wr(WPTR,44),on(CTL,8)])
    yield 'read pointer written',*same([off(CTL,8),on(CTL,1),*EMPTY,fill(44),wr(RPTR,44),on(CTL,8)])
def dma_orders():
    for n in (44,64,256,1024): yield f'DMA of {n}, stock order',CLEAN+[on(CTL,9),*dma(n)],()
    yield 'DMA of 64, valid after',CLEAN+[on(CTL,1),*dma(64),pause(100),look(WPTR),look(DMA),on(CTL,8)],()
    yield 'DMA of 64, never valid',CLEAN+[on(CTL,1),*dma(64)],()
    yield 'DMA of 64, again at each packet',CLEAN+[on(CTL,9),*dma(64)],[wr(DMA,0),*dma(64)]
def switches():
    """The best order so far, with other registers"""
    def with_(x): s=[off(CTL,8),on(CTL,1),*EMPTY,fill(44),on(CTL,8)]; return CLEAN+x+s,s
    for v in (2,4,0x10,0x20,0x40,0x76,0xf00,0xff0000): yield f'CTL also {v:#x}',*with_([on(CTL,v)])
    for o,v,old in ((0x160,1,0),(0x160,2,0),(0x3c0,0xff,1),(0x3c8,0x1e,None),(0x3c4,0xff,None),(0x200,4,None),(0x28,0x80030100,None)):
        f,e=with_([wr(o,v)]); yield f'+{o:#x} = {v:#x}',f,e
        if old is not None: yield f'(+{o:#x} back to {old})',CLEAN+[wr(o,old)],()
def video(p):
    """Endpoint 5 as the stock firmware's webcam sends, 0x1EB68 and 0x5DEFC: known to work there"""
    p.setting(1,1); x=[on(0x140,2),off(0x140,2),wr(0x148,1),on(0x160,1),numbers(4),wr(0,1<<27|1024),wr(DLCIF,DONE5),on(0,1<<31)]
    ok=p.attempt('endpoint 5, as the webcam',VIDEO+x,[wr(0x148,2),until0(0x148,2),*x],DONE5,0x85,1)
    p.ask(7); p.ask(6,0,0,b''.join(struct.pack('<2I',*s) for s in (wr(0,1<<27),off(0x160,1)))); p.ask(5); p.setting(1,0); return ok
def tries(p):
    hits=[]; print('speed (libusb: 2 full, 3 high):',p.d.speed)
    skip=(0x108,0x188,0x1cc); offsets=[*range(0x100,0x204,4),*range(0x3b0,0x3cc,4)]
    print('registers not 0:',' '.join(f'{o:#x}={v:#x}' for o in offsets if o not in skip and (v:=p.read(o))))
    print('endpoint off, nothing given: what the computer says of a device that does not answer'); p.setting(3,1)
    p.attempt('off',CLEAN)
    def series(title,all_):
        print(title)
        for name,first,each in all_:
            try:
                if p.attempt(name,first,each): hits.append(f'{title}: {name}')
            except usb.core.USBError as e: print(f'      {name}: FAILED {e}')
    for s in (1,5): p.setting(3,s); series(f'interface 3 setting {s}',[*orders(),*dma_orders()])
    for s in (2,4): p.setting(3,s); series(f'interface 3 setting {s}',[t for t in orders() if '44 bytes' in t[0]])
    p.setting(3,1); series('other registers, setting 1',switches())
    print('endpoint 5'); works=video(p)
    for s in (1,5):
        p.setting(3,s); p.setting(1,1); series(f'after the webcam\'s start, interface 1 on, interface 3 setting {s}',[*orders(),*dma_orders()])
        p.setting(1,0)
    p.setting(3,0); return works,hits
def main(a):
    p=Probe(); results={}
    if a[:1]==['leave']: return p.ask(4)
    t=time.time()
    try:
        results['full']=tries(p)
        if a[:1]!=['full']:
            print('\nconnecting again at high speed'); p.ask(8,1); usb.util.dispose_resources(p.d); time.sleep(1); p=Probe(); results['high']=tries(p)
    finally:
        for speed,(five,hits) in results.items(): print(f'RESULT {speed} speed: endpoint 5 {"sends" if five else "sends NOTHING"}; endpoint 7: {hits or "nothing"}')
        print(f'{time.time()-t:.0f} s')
        try: p.ask(4)
        except usb.core.USBError as e: print('no answer; it goes back by itself:',e)
if __name__=='__main__': main(sys.argv[1:])
