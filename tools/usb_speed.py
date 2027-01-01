"""Tries the camera's USB at high speed while the app usb_speed (sdk/h92/examples) runs on it, several ways in one run.
    .venv/bin/python tools/usb_speed.py              all variants, then back to the stock firmware's disk
    .venv/bin/python tools/usb_speed.py high full    only these variants, in this order; `list` names them
    .venv/bin/python tools/usb_speed.py --stay ...   leaves the app running, which goes back by itself after 25 s
    .venv/bin/python tools/usb_speed.py --repeat 1000 out,cpu,65536 in,16384,1048576    only these transfers, 1000 of each, as the
        app started: way (in: to the computer), bytes in one DMA or `cpu`, bytes in all; `,blind` compares only the last 64 KiB there
A variant is a way for the camera to connect: speed, and changes of registers before (0) or just after (1) the computer sees
it. For each: speed reached, what the camera noted, registers, descriptors at both speeds, endpoint 6, throughput both ways
with every byte compared. If high speed fails, the camera comes back at full speed by itself and tells what it saw."""
import argparse,array,os,struct,sys,time
import usb.core,usb.util
BASE=0xD1100000; PHY=0x8000; HIGH,FULL=1,0
REGS={0x0:'EP12DMA',0x4:'EP12DA',0x80:'UDCCS_UDC',0x84:'IRQ_ENABLE',0x88:'IRQ_FLAG',0x140:'EP5CTL',0x150:'EP5EN',0x160:'EP5DMAEN',0x180:'EP6CS',
    0x330:'EP12_CTRL',0x334:'AS_CTRL',0x358:'EP1S_CTRL',0x364:'EP12_STATUS',0x3b0:'UDLC_SET0',0x3b4:'UDLC_SET1',0x3b8:'UDC_STATUS',0x3bc:'STALL_CTRL',
    0x3c0:'UDLC_SET2',0x3c4:'LCS2',0x3c8:'LCS3',0x400:'DLCIF',0x404:'DLCIE',0x410:'STD_IF',0x414:'STD_IE'}
SYSTEM={0xD0000008:'SYS_CTRL_NEW',0xD000000C:'SYSTEM_CTRL',0xD000005C:'SYSTEM_PLLEN'}
WHAT={1:'connected',2:'reset',3:'end of reset',4:'status changed',5:'request',6:'state',7:'gave up'}
REQUESTS={0:'GET_STATUS',1:'CLEAR_FEATURE',3:'SET_FEATURE',5:'SET_ADDRESS',6:'GET_DESCRIPTOR',8:'GET_CONFIGURATION',9:'SET_CONFIGURATION',11:'SET_INTERFACE'}
STATES=['default','addressed','configured','suspended']
WRITE,SET,CLEAR=0,1,2
def variants(found):
    """name: (speed, [(before or after, how, register, value)]), what it is for. `found`: the transceiver after it was off"""
    tuned=(1,0xC,0xE,0x15,0x16,0x18)
    return {
        'high':((HIGH,[]),"the driver as it is: the stock firmware's steps, transceiver set just after connecting"),
        'tuned-first':((HIGH,[(0,SET,0x3b0,0)]),'the same, but the transceiver was set 0.3 s before connecting'),
        'untuned':((HIGH,[(0,WRITE,PHY|n,found[n]) for n in tuned]),'transceiver as after it was off: are the settings needed?'),
        'irq-enable':((HIGH,[(0,WRITE,0x84,0x0F000000)]),'rUDC_IRQ_ENABLE as the stock firmware sets it'),
        'full':((FULL,[]),'full speed only'),
    }
class Gone(Exception): pass
class Stuck(Exception):
    """A step of a measurement that failed: the request that starts it, the data, or the question for the result"""
class Probe:
    def __init__(s,wait=20):
        t=time.time()
        while True:
            for d in usb.core.find(idVendor=0x1209,idProduct=1,find_all=True):
                try:
                    if d.product=='H92 speed probe': d.set_configuration(); s.d=d; s.took=time.time()-t; return
                except (usb.core.USBError,ValueError): pass
            if time.time()-t>wait: raise Gone('no probe on USB')
            time.sleep(.1)
    def get(s,request,value=0,index=0,n=128): return bytes(s.d.ctrl_transfer(0xC0,request,value,index,n,2000))
    def put(s,request,data=b'',value=0,index=0): s.d.ctrl_transfer(0x40,request,value,index,data,2000)
    def read(s,a): return struct.unpack('<I',s.get(1,a>>16,a&0xffff,4))[0]
    def phy(s,which): return s.get(8,which)
    def log(s):
        e=b''
        while part:=s.get(7,len(e)//8): e+=part
        return [struct.unpack_from('<IBBBB',e,i) for i in range(0,len(e),8)]
    def connect(s,speed,changes):
        s.put(3,bytes([speed])+bytes(7)+b''.join(struct.pack('<BBHI',*c) for c in changes)); usb.util.dispose_resources(s.d)
        time.sleep(.3)
    def leave(s): s.put(4)
    def result(s): return struct.unpack('<5I',s.get(6))
    def measure(s,out,dma,check,piece,total,seed):
        """Bytes a second as this computer sees them, wrong words, what the camera says"""
        w=pattern(seed); want=w*(total//len(w)+1)
        def step(name,f):
            try: return f()
            except usb.core.USBError as e: raise Stuck(f'{name}: {e}')
        step('start',lambda:s.put(5,struct.pack('<IIII',out|dma<<1|check<<2,piece,total,seed))); t=time.time(); wrong=0
        if out:
            sent=step('data',lambda:s.d.write(2,want[:total],8000))
            if sent!=total: return None,f'{sent} of {total} bytes sent',s.result()
        else:
            got=bytearray()
            while len(got)<total:
                part=step('data',lambda:s.d.read(0x81,min(total-len(got),1<<20),8000))
                if not len(part): break
                got+=part
        t=time.time()-t
        if not out:
            if len(got)!=total: return None,f'{len(got)} of {total} bytes came',s.result()
            if got!=want[:total]: wrong=sum(a!=b for a,b in zip(got,want))
        for _ in range(50):
            r=step('result',s.result)
            if r[0]: break
            time.sleep(.01)
        return total/t,wrong,r
def pattern(seed):
    a=array.array('I',(((i*0x9E3779B1)&0xffffffff)^seed for i in range(0x4000)))
    if sys.byteorder!='little': a.byteswap()
    return a.tobytes()
def attempt(what,f):
    try: r=f(); print(f'  {what}: {r}',flush=True); return r
    except usb.core.USBError as e: print(f'  {what}: FAILED, {e}',flush=True)
def show_log(p):
    last=0
    for t,what,status,a,b in p.log():
        detail={1:lambda:'high speed allowed' if a else 'full speed only',5:lambda:f'{REQUESTS.get(a,a)} {b:#x}',6:lambda:STATES[a] if a<4 else a}.get(what,lambda:'')()
        print(f'    {t/1000:10.3f} ms  +{(t-last)/1000:9.3f}  {WHAT.get(what,what)} {detail}  [UDC_STATUS {status:#04x}: {"full" if status&2 else "high"}]'); last=t
def describe(p):
    g=lambda kind,n:bytes(p.d.ctrl_transfer(0x80,6,kind<<8,0,n,1000))
    for name,kind,n in (('device',1,18),('qualifier',6,10),('configuration',2,255),('other speed',7,255)): attempt(f'{name:13}',lambda:g(kind,n).hex(' '))
def throughput(p,big):
    # The emulated camera moves far less in a second: its test sets the size
    good=True; size=int(os.environ.get('H92_TEST_BYTES',0)) or ((8<<20) if big else (1<<20)); seed=int(time.time())&0xffff
    tests=[(dma,check,piece,total) for dma,check,piece,total in
        ((0,1,512,512),(0,1,512,65536),(0,1,512,size//4),(1,1,512,512),(1,1,512,65536),(1,1,4096,4096),(1,1,4096,size//4),(1,1,16384,size),(1,0,65536,size))]
    for out in (0,1):
        for dma,check,piece,total in tests:
            seed+=1; name=f"{'computer to camera' if out else 'camera to computer'}, {f'DMA of {piece:5}' if dma else 'processor   '}, {total:8} bytes"
            try: speed,wrong,r=p.measure(out,dma,check,piece,total,seed)
            except Stuck as e:
                good=False; print(f'  {name}: FAILED, {e}')
                r=attempt('    the camera',p.result); attempt('    registers',lambda:registers(p))
                if r is None: return False
                for e in (0x81,2): attempt(f'    clear {e:#x}',lambda:p.d.clear_halt(e))
                continue
            bad=wrong or r[2] or not r[0]; good&=not bad
            print(f"  {name}: {f'{speed/1e6:7.3f} MB/s here' if speed else wrong}, {r[1]/r[4] if r[4] else 0:7.3f} MB/s there, "+
                (f'WRONG: {wrong} here, {r[2]} words there from {r[3]:#x}, done {r[0]} {r[1]}' if bad else 'all right'),flush=True)
    return good
def kind(text):
    way,piece,total,*blind=text.split(','); dma=piece!='cpu'
    if way not in('in','out') or blind not in([],['blind']): raise ValueError(text)
    return int(way=='out'),int(dma),int(not blind),int(piece) if dma else 512,int(total)
def repeat(p,texts,n):
    """n transfers of each kind; the failures by the step they failed in"""
    good=True
    for text in texts:
        k=kind(text); failed={}; speeds=[]; seed=int(time.time())&0xffff
        for i in range(n):
            try: speed,wrong,r=p.measure(*k,seed+i)
            except Stuck as e:
                step=str(e).split(':')[0]; failed[step]=failed.get(step,0)+1
                if sum(failed.values())<=3: print(f'    {text} number {i}: {e}; the camera: {p.result()}',flush=True)
                if step=='data':
                    for e in (0x81,2): p.d.clear_halt(e)
                continue
            if not speed or wrong or r[2] or not r[0]: failed['wrong']=failed.get('wrong',0)+1; print(f'    {text} number {i}: WRONG {wrong} {r}',flush=True)
            elif r[4]: speeds.append(r[1]/r[4])
        good&=not failed; speeds.sort()
        print(f"  {text}: {n} transfers, {sum(failed.values())} failed {failed or ''}"+(f', median {speeds[len(speeds)//2]:.3f} MB/s there' if speeds else ''),flush=True)
    return good
def registers(p): return ' '.join(f'{n}={p.read(BASE+o):#x}' for o,n in REGS.items())+' '+' '.join(f'{n}={p.read(a):#x}' for a,n in SYSTEM.items())
def interrupt(p):
    p.put(9,b'eight by'); return bytes(p.d.read(0x86,8,1000))
def one(p,name,want):
    speed={2:'FULL SPEED',3:'HIGH SPEED'}.get(p.d.speed,p.d.speed); reached=(p.d.speed==3)==(want==HIGH)
    print(f'  reached: {speed}, {p.took:.1f} s'+('' if reached else '  <- NOT WHAT WAS ASKED'))
    attempt('the camera noted',lambda:show_log(p) or ''); attempt('registers',lambda:registers(p)); attempt('transceiver now',lambda:p.phy(2).hex(' '))
    describe(p); attempt('endpoint 6',lambda:interrupt(p)); good=throughput(p,p.d.speed==3)
    return speed,reached,good
def main():
    a=argparse.ArgumentParser(description=__doc__,formatter_class=argparse.RawDescriptionHelpFormatter)
    a.add_argument('variant',nargs='*'); a.add_argument('--stay',action='store_true'); a.add_argument('--repeat',type=int,metavar='N'); a=a.parse_args()
    if a.variant==['list']:
        for n,(_,why) in variants(bytes(32)).items(): print(f'{n:12} {why}')
        return
    try: p=Probe()
    except Gone as e: sys.exit(f'{e}: is the app usb_speed running?')
    if a.repeat:
        try: good=repeat(p,a.variant,a.repeat)
        finally:
            if not a.stay: p.leave()
        sys.exit(not good)
    found=p.phy(1); print('transceiver, as the program before left it:',p.phy(0).hex(' ')); print('transceiver, after it was off:            ',found.hex(' '))
    print('\n== as the app started: high speed'); show_log(p)
    all=variants(found); results={}
    if unknown:=[v for v in a.variant if v not in all]: p.leave(); sys.exit(f'no such variant: {unknown}')
    for name in a.variant or all:
        (speed,changes),why=all[name]; print(f'\n== {name}: {why}',flush=True)
        try:
            p.connect(speed,changes); p=Probe(30); results[name]=one(p,name,speed)
        except (Gone,usb.core.USBError) as e:
            results[name]=(f'FAILED, {e}',False,False); print(' ',results[name][0])
            try: p=Probe(30)
            except Gone: print('  the camera is gone: it goes back to the disk by itself'); break
    print('\n== summary')
    for name,(speed,reached,good) in results.items(): print(f"  {name:12} {speed:11} {'as asked' if reached else 'NOT AS ASKED':12} {'all data right' if good else 'DATA FAILED'}")
    if not a.stay:
        try: p.leave(); print('the camera goes back to the disk')
        except usb.core.USBError as e: print('could not ask it to leave; it does so by itself:',e)
if __name__=='__main__': main()
