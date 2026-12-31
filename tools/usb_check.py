"""TRIAL: which way to receive on endpoint 0 keeps long requests whole? For the app `display` (sdk/h92/examples/display.rs).
Goes through the ways of its driver, with numbered words, and reads them back in answers of one packet, which are right on the
camera, then in one long answer, to tell the two directions apart. No sound, no lamp, writes nothing, under 20 s:
    .venv/bin/python tools/usb_check.py [WAY ...]
Each letter is a packet of 64 bytes: . right, 0 zeros, o of an older request, p of another place, ? other, - missing.
The program display/ must not run at the same time."""
import struct,sys,time
from collections import Counter
import usb.core
import _h92
from h92_tools import usb_link
WAYS=("off before the reading; data that come with their set-up packet are kept (b9404a2)",
      "main's order: endpoint 0 stays on",
      "main's, off after the reading",
      "stays on; those data kept",
      "off after the reading; those data kept",
      "off after the reading, bit 6 looked at; those data kept",
      "off before the reading, bit 6 as in the stock firmware",
      "1420bf7 without its wait",
      "1420bf7, those data by the flag alone",
      "1420bf7")
SIZES=64,96,128,130,192,256,1920,4096; ECHO,WAY=4,5; WHOLE=0x100; LIMIT=19
tag=0
def words(n,t): return b''.join(struct.pack('<HH',i,t) for i in range(n//4+1))[:n]
def look(got,n,t):
    """A letter for each packet"""
    good=words(n,t); out=''
    for o in range(0,n,64):
        g,w=got[o:o+64],good[o:o+64]
        if g==w: out+='.'; continue
        if len(g)<len(w): out+='-'; continue
        if not any(g): out+='0'; continue
        v=[struct.unpack_from('<HH',g,i) for i in range(0,len(g)-3,4)]; first=v[0] if v else (0,0)
        in_order=all(x==(first[0]+i,first[1]) for i,x in enumerate(v))
        out+='p' if v and in_order and first[1]==t else 'o' if v and in_order and first[1]<t else '?'
    return out
def short(s):
    """Runs of the same letter, and their length from 4 on"""
    out=''
    while s: n=len(s)-len(s.lstrip(s[0])); out+=s[0]*n if n<4 else f'{s[0]}x{n} '; s=s[n:]
    return out.strip()
class Camera:
    def __init__(s):
        s.d=next(iter(usb.core.find(idVendor=0x1209,idProduct=1,find_all=True,backend=usb_link.backend())),None)
        if s.d is None: sys.exit('the app is not on USB')
    def way(s,n,busy=False): s.d.ctrl_transfer(0x41,WAY,n|busy<<8,0,b'',300)
    def state(s): return struct.unpack('<4I',bytes(s.d.ctrl_transfer(0xC1,WAY,0,0,16,300)))
    def once(s,n,long=True):
        """Sends n bytes; what came, and what of that a long answer brings. The tag begins at 1: 0 is for zeros"""
        global tag
        tag=tag%0xFFFF+1; t=time.time(); s.d.ctrl_transfer(0x41,ECHO,0,0,words(n,tag),300); t=time.time()-t
        got=b''.join(bytes(s.d.ctrl_transfer(0xC1,ECHO,o//64,0,64,300)) for o in range(0,n,64))
        back=bytes(s.d.ctrl_transfer(0xC1,ECHO,WHOLE,0,n,300)) if long else got
        same=''.join('.' if back[o:o+64]==got[o:o+64] else '0' if back[o:o+64] and not any(back[o:o+64]) else '?' for o in range(0,n,64))
        return look(got,n,tag),same,t
def tell(name,results,good):
    for (n,kind),c in results.items():
        bad={k:v for k,v in c.items() if k.strip('.')}
        if bad: print(f'   {name}{n:5} bytes {kind}: {sum(c.values())-sum(bad.values())} right; '+', '.join(f'{v} times {short(k)}' for k,v in list(bad.items())[:3]))
        good=good and not bad
    return good
def attempt(c,way,end):
    """Whether the calm requests were right, both ways, and those with a busy processor"""
    c.way(way); before=c.state(); failed=0; slowest=0; results={}; why=''
    stop=min(end,time.time()+.7)
    for _ in range(3):
        for n in SIZES:
            if time.time()>stop or failed>1: break
            try: came,back,t=c.once(n)
            except usb.core.USBError as x: failed+=1; why=f'{n} bytes: {x}'; continue
            slowest=max(slowest,t)
            results.setdefault((n,'to the camera'),Counter())[came]+=1; results.setdefault((n,'back in one answer'),Counter())[back]+=1
    calm=tell('',results,not failed and len(results)==2*len(SIZES))
    print(f'   calm: {"ALL RIGHT" if calm else "WRONG"}, {failed} failed {why}, slowest {slowest*1000:.1f} ms')
    if failed>1: return calm,False,None
    # Data right behind their set-up packet: the processor is busy after each answer, with endpoint 0 open
    results={}; failed=0; count=0; stop=min(end,time.time()+.45)
    try: c.way(way,True); mid=c.state()
    except usb.core.USBError as x: print('   busy: did not begin:',x); return calm,False,None
    while time.time()<stop and failed<2:
        n=(64,96,130,256)[count%4]; count+=1
        try: came,_,_=c.once(n,False)
        except usb.core.USBError as x: failed+=1; why=f'{n} bytes: {x}'; continue
        results.setdefault((n,'to the camera'),Counter())[came]+=1
    busy=tell('busy, ',results,not failed)
    try: after=c.state()
    except usb.core.USBError: after=None
    met=after[1]-mid[1] if after else None
    print(f'   busy: {"ALL RIGHT" if busy else "WRONG"}, {count} requests, {failed} failed {why if failed else ""}, '
          f'data with their set-up packet: {met}, flags without bit 6: {after[2]-before[2] if after else None}')
    return calm,busy,met
def main():
    c=Camera(); start=time.time(); end=start+LIMIT; table=[]
    speed={2:'full',3:'high'}.get(c.d.speed,c.d.speed); print('speed:',speed)
    for way in [int(a) for a in sys.argv[1:]] or range(len(WAYS)):
        if time.time()>end-1.5: print('no time for the ways from',way,'on'); break
        print(f'{way}: {WAYS[way]}',flush=True)
        for go in range(2):
            try: table.append((way,*attempt(c,way,end))); break
            except usb.core.USBError as x:
                print('   endpoint 0 does not answer:',x); time.sleep(1.2)
                if go: table.append((way,False,False,None))
        # The driver goes back to way 0 by itself
        try: c.way(0)
        except usb.core.USBError: time.sleep(1.2)
    print('way  calm   busy   met')
    for way,calm,busy,met in table: print(f'{way:3}  {"right" if calm else "WRONG"}  {"right" if busy else "WRONG"}  {met}')
    try: print('went back by itself:',c.state()[3],'times')
    except usb.core.USBError as x: print('endpoint 0 is dead at the end:',x)
    print(f'{time.time()-start:.1f} s')
if __name__=='__main__': main()
