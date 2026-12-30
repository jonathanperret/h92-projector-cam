"""Looks at the camera's USB controller while the app usb_probe (sdk/h92/examples) runs on it.
    .venv/bin/python tools/usb_probe.py           registers; a packet on each endpoint, both ways; registers after each
    .venv/bin/python tools/usb_probe.py read ADDRESS [WORDS]
    .venv/bin/python tools/usb_probe.py write ADDRESS WORD
    .venv/bin/python tools/usb_probe.py leave     back to the stock firmware's disk"""
import struct,sys,time
import usb.core
BASE=0xD1100000
NAMES={0x0:'EP12DMA',0x10:'EP89_DMA',0x80:'UDCCS_UDC',0x84:'IRQ_ENABLE',0x88:'IRQ_FLAG',0x160:'+160',0x180:'EP6CS',0x330:'EP12_CTRL',0x334:'AS_CTRL',
    0x358:'+358',0x398:'EP12_VB',0x3b0:'UDLC_SET0',0x3b4:'UDLC_SET1',0x3b8:'UDC_STATUS',0x3bc:'STALL_CTRL',0x3c0:'UDLC_SET2',0x400:'DLCIF',0x404:'DLCIE',
    0x410:'STD_IF',0x414:'STD_IE',0x420:'NEWEP_IF',0x424:'NEWEP_IE',0x500:'EP89_CTRL',0x504:'EP89_PPC',0x550:'EPAB_CTRL',0x554:'EPAB_PPC'}
class Probe:
    def __init__(s,wait=20):
        t=time.time()
        while not (d:=usb.core.find(idVendor=0x1209,idProduct=1)):
            if time.time()-t>wait: sys.exit('no probe on USB')
            time.sleep(.2)
        s.d=d; d.set_configuration()
    def read(s,a): return struct.unpack('<I',s.d.ctrl_transfer(0xC0,1,a>>16,a&0xffff,4))[0]
    def write(s,a,v): s.d.ctrl_transfer(0x40,1,a>>16,a&0xffff,struct.pack('<I',v))
    def counts(s): return struct.unpack('<4I',s.d.ctrl_transfer(0xC0,2,0,0,16))
    def send(s,n,b): s.d.ctrl_transfer(0x40,3,n,0,b)
    def leave(s): s.d.ctrl_transfer(0x40,4,0,0,b'')
    def registers(s): return {n:s.read(BASE+o) for o,n in NAMES.items()}
def show(r,old=None):
    print('  '+' '.join(f'{n}={v:#x}' for n,v in r.items() if old is None or old[n]!=v),flush=True); return r
def attempt(what,f):
    try: print(what,f())
    except usb.core.USBError as e: print(what,'FAILED',e)
def main(a):
    p=Probe()
    if a[:1]==['read']: print(*(f'{p.read(int(a[1],0)+4*i):#x}' for i in range(int(a[2],0) if a[2:] else 1)))
    elif a[:1]==['write']: p.write(int(a[1],0),int(a[2],0))
    elif a[:1]==['leave']: p.leave()
    else:
        print('speed',p.d.speed,'endpoints',[hex(e.bEndpointAddress) for e in p.d[0][(0,0)]]); r=show(p.registers())
        for n,e in ((0,0x81),(1,0x86)):
            attempt(f'camera sends on {e:#x}',lambda:p.send(n,b'probe!')); r=show(p.registers(),r)
            attempt(f'read {e:#x}',lambda:bytes(p.d.read(e,64 if n==0 else 8,1000))); r=show(p.registers(),r); print('  counts',p.counts())
        attempt('write 0x09',lambda:p.d.write(9,b'to the camera',1000)); r=show(p.registers(),r); print('  counts',p.counts())
if __name__=='__main__': main(sys.argv[1:])
