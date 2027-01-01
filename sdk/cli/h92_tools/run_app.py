"""Runs an app of ours, an ELF file from the H92 SDK (sdk/), on the camera, in the place of what runs there until the next restart.
Three ways, by what the camera shows on USB:
- the link, of the rescue program or of an app or firmware of the H92 SDK (usb_link.py, which needs pyusb): nothing else is needed;
- the H92 SDK's own loader (usb_loader.py), or an app or firmware of the H92 SDK whose serial port is on, which then makes way for the loader:
  nothing else is needed;
- the stock firmware's disk mode, patched, with the broker running (gpbroker.py): what follows is about it.
    h92 run APP.elf --camera             load, check, start
    h92 run APP.elf --camera --look      only reads: the state of the camera and where the app would go
In the repository also python3 tools/run_app.py APP.elf [--look], and
    python3 tools/run_app.py --download-mode     no app: from the H92 SDK's loader to the BootROM's USB mode, for write_flash.py
The app goes to the top of the largest free gap of the firmware's heap, 8 bytes a command, by tools/ram/load.s; its CRC is checked there; then load.s
moves it to address 0 and jumps to it. Until then, any failure puts the pointer and the loader's memory back; what was written in the free
gap stays there. Once the app runs, the camera is on USB as the app's own device, with the link: `h92 leave` ends it. Does not touch the flash: the stock firmware
is back after the camera has been off, for which the Reset button does too."""
import os,struct,sys,time,zlib
from . import run_ram,usb_link,usb_loader
from .gpbroker import CODE,HOOK
MOST=0x500000           # the file's bytes end below: the same as in tools/ram/load.s, emulator/src/elf.rs and sdk/h92/link.x
SDRAM=0x800000
MARGIN=0x10000          # left free at the start of the gap, where the firmware would take memory next
PIECE=0x8000            # bytes for one CRC
LOADER=os.path.join(os.path.dirname(os.path.abspath(__file__)),'load.bin')     # tools/ram/load.s
class NotAnApp(Exception): pass
def parse(b):
    """The app's segments, [(address, bytes)], and its entry point. The same rules as emulator/src/elf.rs."""
    def bad(why): raise NotAnApp('not an app: '+why)
    if b[:4]!=b'\x7fELF': bad('this is no ELF file')
    try:
        if b[4:6]!=b'\1\1' or struct.unpack_from('<2H',b,16)!=(2,40): bad('not a 32-bit little-endian ARM executable')
        entry,table=struct.unpack_from('<2I',b,24); size,count=struct.unpack_from('<2H',b,42); r=[]
        if size!=32: bad(f'program headers of {size} bytes, not 32')
        for i in range(count):
            kind,at,v,p,n,mem=struct.unpack_from('<6I',b,table+32*i)
            if kind!=1: continue
            if v!=p: bad(f'a segment runs at {v:#x} but loads at {p:#x}')
            if mem<n or v+mem>SDRAM or n and v+n>MOST: bad(f'a segment at {v:#x}, {n:#x} bytes and {mem:#x} in memory, does not fit: the bytes must end by {MOST:#x}')
            if at+n>len(b): bad('the file is cut short')
            if n: r.append((v,b[at:at+n]))
    except struct.error: bad('the file is cut short')
    r.sort()
    if any(a+len(d)>z for (a,d),(z,_) in zip(r,r[1:])): bad('two segments overlap')
    if entry%4 or not any(a<=entry<a+len(d) for a,d in r): bad(f'the entry point {entry:#x} is not ARM code in the file')
    return r,entry
def section(b,name):
    """The contents of a section, or None: for an ELF that `parse` has accepted."""
    try:
        table,=struct.unpack_from('<I',b,32); size,count,names=struct.unpack_from('<3H',b,46)
        if not table or size!=40 or names>=count: return None
        h=[struct.unpack_from('<10I',b,table+40*i) for i in range(count)]
    except struct.error: return None
    for s in h:
        if s[1]!=8 and b[h[names][4]+s[0]:].split(b'\0',1)[0]==name: return b[s[4]:s[4]+s[5]]    # 8: not in the file
def blocks(segments):
    """What to send: {offset: 8 bytes}. Between the segments nothing is sent, and zeros fill up a block that a segment shares."""
    r={}
    for a,d in segments:
        start=a&~7; d=bytes(a-start)+d; d+=bytes(-len(d)%8)
        for i in range(0,len(d),8): r[start+i]=bytes(x|y for x,y in zip(r.get(start+i,bytes(8)),d[i:i+8]))
    return r
def pieces(b):
    """Its parts without a hole, at most PIECE long: [(offset, bytes)]."""
    r=[]
    for o in sorted(b):
        if r and r[-1][0]+len(r[-1][1])==o and len(r[-1][1])<PIECE: r[-1][1].extend(b[o])
        else: r.append((o,bytearray(b[o])))
    return r
def command(op,x,y=0,more=b''): return b'\xf1\xf1'+op+x.to_bytes(3,'big')+(more if op==b'P' else y.to_bytes(3,'big')+more).ljust(8,b'\0')+b'GP'
def result(d):
    assert len(d)==12 and d[:4]==b'H92L','answer '+d.hex(' ')
    return struct.unpack('<2I',d[4:])
def ask(c,op,*a):
    ok,v=result(c.xfer(command(op,*a),12)); assert ok==1,f'the loader refused {op.decode()} {a[0]:#x}'
    return v
def free(c,base):
    """Is it still free from there to the loader's end?"""
    return any(a+MARGIN<=base and CODE.stop<=b for a,b in run_ram.gaps(c))
def start(c,size,entry):
    """The last command: gives True when the camera has said that it starts the app, False when it has said nothing and is gone."""
    try: d=c.data(command(b'G',size,entry,b'GO!!'),12)
    except OSError as x: lost=x
    else:
        if result(d)[0]==1: return True
        c.status(); raise RuntimeError('the loader refused to start the app')
    try: run_ram.word(c,HOOK)
    except OSError: print('no answer to the last command:',lost); return False
    raise RuntimeError(f'the app was not started: {lost}')
def run(c,segments,entry,look=False,wait=1):
    b=blocks(segments); size=max(b)+8; base=CODE.start-size&~15
    print(f'app: {len(b)*8} bytes to send, {size:#x} in memory, entry {entry:#x}; goes to {base:#x}, then to 0')
    assert free(c,base),'the free gap of the heap is too small for this app: '+', '.join(f'{x:#x} to {y:#x}' for x,y in run_ram.gaps(c))
    assert not run_ram.word(c,0xff000000)&4,'the cache does not write through: nothing written'
    some=range(base,base+size,max(4,size//64&~3)); old=[c.read(a,4) for a in some]
    with run_ram.loaded(c,LOADER,wait,look):
        assert [c.read(a,4) for a in some]==old,'this memory is in use: nothing written there'
        if look: print('only looked: nothing written'); return
        ask(c,b'R',base,CODE.start); t=time.time(); shown=0
        for i,(o,d) in enumerate(sorted(b.items())):
            ask(c,b'P',base+o,0,d)
            if i%512==511: assert free(c,base),'the heap has changed'
            if 10*(i+1)//len(b)>shown: shown=10*(i+1)//len(b); print(f'sent {shown*10} %, {time.time()-t:.1f} s',flush=True)
        for o,d in pieces(b): assert ask(c,b'C',base+o,len(d))==zlib.crc32(d),f'wrong CRC at {base+o:#x}'
        print('CRC right'); assert free(c,base),'the heap has changed'
        sure=start(c,size,entry)
        print('the app has started' if sure else 'the camera is gone: the app probably runs, look at its screen')
        raise run_ram.Started
def main(args):
    look='--look' in args; files=[a for a in args if a!='--look']
    if args==['--download-mode']:
        port=usb_loader.reach()
        if not port: sys.exit("only the H92 SDK's loader leads there, and it is not on USB. Nothing done")
        return usb_loader.download_mode(port)
    if len(files)!=1 or files[0].startswith('-'): sys.exit(__doc__)
    try: b=open(files[0],'rb').read(); segments,entry=parse(b)
    except (OSError,NotAnApp) as x: sys.exit(f'{files[0]}: {x}')
    if section(b,b'.h92.link')!=b'link': sys.exit(f'{files[0]}: built before every app had the USB link: only its buttons or the Reset button could end it. Build it again')
    link=usb_link.present()
    if link:
        l=usb_link.Link()
        try: room=struct.unpack_from('<I',l.get(usb_link.IMAGE,12),4)[0]
        except usb_link.Refused: room=None      # an app from before the link took apps
        if look: print(f'the link is there, room for {room or 0:#x} bytes; nothing sent'); return
        if room is not None:
            try: l.start(usb_loader.flat(segments),entry)
            except (RuntimeError,OSError) as x: sys.exit(f'the app was not started: {x}')
            print('the app starts'); return
        print('asks the program that runs for the loader'); l.put(usb_link.LEAVE,value=1); usb_loader.wait()
    if port:=usb_loader.reach(look): return usb_loader.run(port,segments,entry,look)
    if os.environ.get('H92_PORT') or os.environ.get('H92_LINK'): sys.exit('a test, and its camera is not there: the real one is left alone')
    from .gpmem import Cam
    c=Cam(); run(c,segments,entry,look); c.c.close()
