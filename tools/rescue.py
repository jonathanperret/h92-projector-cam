"""Repairs the camera with our firmware over USB, through the rescue program (sdk/rescue): switch the camera on with the cable in and the check
mark (right, bottom) held; the screen says "Rescue". Neither the broker nor root is needed.
    .venv/bin/python tools/rescue.py status             the versions in the flash, and whether they are whole
    .venv/bin/python tools/rescue.py save FILE          a copy of the whole flash
    .venv/bin/python tools/rescue.py write H92.UPD      a new version of our firmware (sdk/image.py update), which starts from then on
    .venv/bin/python tools/rescue.py first 1|2          the version in this slot starts from now on
    .venv/bin/python tools/rescue.py blank-settings     our firmware forgets its settings
    .venv/bin/python tools/rescue.py run APP.elf        starts an app from the memory
    .venv/bin/python tools/rescue.py run APP.elf --after 60     the same, once no request has come for 60 seconds
    .venv/bin/python tools/rescue.py disk               the stock firmware's disk, started from the flash without a reset
    .venv/bin/python tools/rescue.py disk --after 60    the same, once no request has come for 60 seconds
    .venv/bin/python tools/rescue.py bootrom            to the BootROM's USB mode, for tools/write_flash.py. The way out: switch the camera off
    .venv/bin/python tools/rescue.py restart            the program in the flash starts. The stock firmware then switches the camera off, unless the power button is held
    .venv/bin/python tools/rescue.py off
The camera writes only the two slots and the settings, and only if its flash is laid out for our firmware. What each request does is in
sdk/rescue/src/lib.rs. Writing to the flash needs the owner's go-ahead, each time (AGENTS.md)."""
import struct,sys,time,zlib
import run_app,usb_loader
from usb_link import LEAVE,Link,Refused
INSTALL,FIRST,BLANK_SETTINGS,DISK=0x51,0x52,0x53,0x54
FLASH,SIZE,SLOT=0xB0000000,0x800000,0x300000-0x100
OUTCOME={1:'done',2:'the flash is not laid out for our firmware (the stock firmware?): nothing was written',3:'no file has come: nothing was written',
    4:'this is no update for this camera: nothing was written',5:'the file is damaged: nothing was written',
    6:'the flash did not take it; the other version is as it was',7:'both versions must be whole for that: nothing was written'}
class Status:
    def __init__(s,l):
        b=l.is_rescue()
        if b is None: raise RuntimeError('an app answers, not the rescue program: switch the camera on with the check mark held')
        s.version=b[:16].rstrip(b'\0').decode(); s.ours,s.own,s.busy,s.outcome=b[16:20]; s.done,s.length=struct.unpack_from('<2I',b,20); s.chip=b[28:31]
        s.slots=[(b[at],)+struct.unpack_from('<3I',b,at+4) for at in (32,48)]
    def show(s):
        print(f'rescue program {s.version}, {"whole in the flash" if s.own else "not in the flash: it runs from the memory only"}')
        print('flash chip '+s.chip.hex(' ')+(': laid out for our firmware' if s.ours else ': not laid out for our firmware, so nothing can be written'))
        if not s.ours: return
        whole=[n for state,n,_,_ in s.slots if state==2]
        for i,(state,n,length,crc) in enumerate(s.slots,1):
            what={0:'no version',1:f'version {n}, DAMAGED',2:f'version {n}, whole',3:'is being written'}[state]
            print(f'slot {i}: {what}'+(f', {length} bytes, CRC {crc:08x}' if state in(1,2) else '')+(': this one starts' if state==2 and n==max(whole) else ''))
        if not whole: print('no version can start')
def check(b):
    """Why this is no update that the camera would take, or None. The camera checks the same again (sdk/versions)."""
    if b[:4]!=b'H92U': return 'this is no update'
    if len(b)<68 or zlib.crc32(b[:60])!=struct.unpack_from('<I',b,60)[0]: return 'the file is damaged'
    if struct.unpack_from('<I',b,4)[0]!=1 or b[8:16]!=b'H92'.ljust(8,b'\0'): return 'an update of another kind, or for another camera'
    n,crc=struct.unpack_from('<2I',b,32)
    if len(b)!=64+n or n%4 or n>SLOT: return f'the file has {len(b)} bytes, which does not fit: cut short?'
    if zlib.crc32(b[64:])!=crc: return 'the file is damaged'
def change(l,request,data=b'',value=0):
    """A request that writes. The camera says why it refuses one."""
    try: l.put(request,data,value,30000)
    except Refused: raise RuntimeError(OUTCOME.get(Status(l).outcome,'the camera refused')) from None
def write(l,name):
    b=open(name,'rb').read()
    if why:=check(b): raise RuntimeError(f'{name}: {why}. Nothing sent')
    print(f'{name}: version {b[16:32].rstrip(bytes(1)).decode(errors="replace")}, {len(b)-64} bytes, whole')
    if not Status(l).ours: raise RuntimeError(OUTCOME[2])
    l.send(b); change(l,INSTALL); shown=-1
    while (s:=Status(l)).busy:
        if (p:=100*s.done//max(1,s.length)//10*10)>shown: shown=p; print(f'written {p} %',flush=True)
        time.sleep(.2)
    if s.outcome!=1: raise RuntimeError(OUTCOME.get(s.outcome,f'unknown outcome {s.outcome}'))
    print('written, and read back'); s.show()
def main(a):
    if a and a[0] in('-h','--help'): sys.exit(__doc__)
    what,rest=(a[0],a[1:]) if a else ('',[])
    after=0
    if what in('run','disk') and rest[-2:-1]==['--after'] and rest[-1].isdigit() and int(rest[-1])<=0xFFFF: after=int(rest[-1]); rest=rest[:-2]
    counts=dict(status=0,save=1,write=1,first=1,run=1,disk=0,bootrom=0,restart=0,off=0); counts['blank-settings']=0
    if counts.get(what)!=len(rest) or what=='first' and rest[0] not in('1','2'): sys.exit(__doc__)
    if what=='run': segments,entry=run_app.parse(open(rest[0],'rb').read())
    l=Link()
    if what=='status': Status(l).show()
    elif what=='save':
        b=l.read(FLASH,SIZE)
        with open(rest[0],'xb') as f: f.write(b)
        print(f'{rest[0]}: {len(b)} bytes, CRC {zlib.crc32(b):08x}')
    elif what=='write': write(l,rest[0])
    elif what=='first': change(l,FIRST,value=int(rest[0])-1); Status(l).show()
    elif what=='blank-settings': change(l,BLANK_SETTINGS,b'settings'); print('the settings are blank')
    elif what=='disk':
        try: l.put(DISK,value=after,timeout=20000)
        except Refused: raise RuntimeError('refused: the flash does not hold the stock firmware, whole and with its USB commands unlocked, or it is being written') from None
        print("the stock firmware's disk comes"+(f' once no request has come for {after} s' if after else ' (1b3f:8301), in some 5 s'))
    elif what=='run':
        l.start(usb_loader.flat(segments),entry,after); print(f'the app starts once no request has come for {after} s' if after else 'the app starts')
    else:
        try: l.put(LEAVE,value=dict(bootrom=2,restart=3,off=4)[what])
        except Refused: raise RuntimeError('the camera refused: is it writing?') from None
        print({'bootrom':"the BootROM's USB mode comes (1b3f:8006)",'restart':'the camera restarts','off':'the camera switches off; with a computer on the cable it restarts'}[what])
if __name__=='__main__':
    try: main(sys.argv[1:])
    except (RuntimeError,Refused,OSError,run_app.NotAnApp) as x: sys.exit(f'rescue.py: {x}')
