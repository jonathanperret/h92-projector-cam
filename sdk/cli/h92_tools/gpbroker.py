"""USB broker for the H92 projector camera in disk mode (1b3f:8301) or in its BootROM (1b3f:8006): runs as root, passes raw bulk packets for the user's
scripts. Ctrl-C stops it.
    h92 broker                                                       installed (cli.py): never with the option
    sudo .venv/bin/python tools/gpbroker.py [--allow-flash-write]    in the repository
Without the option, the requests of tools/write_flash.py that change the flash are refused: start it so only for that, with the owner's
go-ahead, and start it again without after.
One client at a time, one JSON object a line on a socket, only for the user who ran sudo: PLACE, or in the repository gpbroker.sock in its
main folder; GPBROKER_SOCK names another. The camera is looked up at each `open`,
so it can be unplugged and restarted; it is given back to macOS when the client goes away.
Passed: the commands in SCSI and VENDOR, whose data, if any, goes from the camera to the computer; FD2A, which writes one 32-bit word of
RAM, for the few words in `writable`, followed by its 4 bytes; and, in the BootROM only, FF2A for the 512 bytes at BUFFER. Nothing else can be sent: no write to the card,
none to registers or the flash controller, no jump command. (Code put in RAM and called through HOOK can do anything: read it first.)"""
import json,os,plistlib,signal,socket,subprocess,sys,time
PLACE='/var/run/h92-broker.sock'    # a folder of the system: no other user can put a socket there and stand in for the broker
SOCK=os.environ.get('GPBROKER_SOCK') or PLACE
START='h92 broker'              # what starts it, for a message; tools/_h92.py has another
VID=0x1b3f
PIDS=(0x8301,0x8006)    # the card as a disk; the BootROM's download mode
SCSI={0x00:'test unit ready',0x03:'request sense',0x12:'inquiry',0x1a:'mode sense(6)',0x25:'read capacity(10)',0x28:'read(10)'}
# Vendor commands we let through as they are. None has a data-OUT stage. FD2A and FF2A are checked apart; FFFF stays out.
VENDOR={b'\xf0\xf0':'handshake',b'\xf0\x01':'F001',b'\xf0\x10':'F010 (may drop the USB link)',b'\xf0\xff':'F0FF',
        b'\xfd\x28':'read a 32-bit word',b'\xff\x28':'read memory',
        b'\xf1\xf1':'not a stock command: answered by our own code, tools/ram/*.s'}
SPARE=0x14                      # reserved exception vector, never run: for tools/test_ram_write.py
HOOK,STOCK=0xBBBC4,0x10700      # pointer to the vendor command dispatcher, and its stock value
CODE=range(0x7FE000,0x7FF000)   # near the top of the heap, for our own code: tools/run_ram.py checks that it is free
# The same in the BootROM, whose RAM is the chip's internal one: docs/notes/bootrom.md
ROM_HOOK,ROM_STOCK=0xF80001BC,0xF0001731
ROM_CODE=range(0xF8000640,0xF8000A00)
ROM_REPLY,ROM_REPLY_AT=0xF8000178,0xF8000600     # pointer to the command buffer, and its value at start: each inquiry moves it on
BUFFER=0xF8000400               # 512 bytes for the flash; in disk mode too, where the firmware does not use the internal RAM
WRITES={0x02,0x12,0x20}         # operations of tools/ram/flash.inc that change the flash
def writable(a,rom=False):
    if a%4: return False
    return a in(ROM_HOOK,ROM_REPLY) or a in ROM_CODE if rom else a in(SPARE,HOOK) or a in CODE or a in range(BUFFER,BUFFER+512)
def check_word(a,d,rom=False):
    """What follows FD2A, 4 bytes, most significant first; or FF2A, 512 bytes."""
    if rom and a==BUFFER:
        if len(d)!=512: raise ValueError('FF2A takes 512 bytes of data here')
        return
    if len(d)!=4: raise ValueError('FD2A takes 4 bytes of data')
    v=int.from_bytes(d,'big')
    if a==ROM_HOOK and v not in(ROM_STOCK,ROM_CODE.start): raise ValueError(f'the pointer may only be {ROM_STOCK:#x} or {ROM_CODE.start:#x}, not {v:#x}')
    if a==ROM_REPLY and v!=ROM_REPLY_AT: raise ValueError(f'the buffer may only go back to {ROM_REPLY_AT:#x}, not {v:#x}')
    if a==HOOK and v not in(STOCK,CODE.start): raise ValueError(f'the pointer may only be {STOCK:#x} or {CODE.start:#x}, not {v:#x}')
def check(p,rom=False,flash=False):
    """Raises for a command block that may not pass. Returns the address if data is to follow (FD2A, FF2A), else None."""
    if len(p)!=31 or p[:4]!=b'USBC': raise ValueError('the broker passes only 31-byte command blocks: no data-out stage')
    if p[15:17]==b'\xfd\x2a':
        a=int.from_bytes(p[17:21],'big')
        if p[8:15]!=bytes([4,0,0,0,0,0,16]) or not writable(a,rom): raise ValueError(f'the broker does not pass FD2A for {a:#x}')
        return a
    if p[15:17]==b'\xff\x2a':
        if not rom or p[8:15]!=bytes([0,2,0,0,0,0,16]) or p[17:24]!=BUFFER.to_bytes(4,'big')+b'\3\0\1': raise ValueError('the broker passes FF2A only in the BootROM, for one block at BUFFER')
        return BUFFER
    if p[15:17]==b'\xf1\xf1' and p[17] in WRITES and not flash: raise ValueError('this would change the flash: start the broker with --allow-flash-write')
    if p[12] not in(0x00,0x80): raise ValueError('flags must be 0x00 (no data) or 0x80 (data from the camera); never data-out')
    if p[12]==0x80 and p[8:12]==b'\0\0\0\0': raise ValueError('data-in flag set but transfer length 0')
    if p[12]==0x00 and p[8:12]!=b'\0\0\0\0': raise ValueError('no-data flag but transfer length non-zero')
    if p[13] or not 1<=p[14]<=16: raise ValueError('unit 0 and a command of 1 to 16 bytes only')
    if p[15] not in SCSI and p[15:17] not in VENDOR: raise ValueError(f'the broker does not pass command {p[15:17].hex()}')

def disks():
    """Whole disks that hang below the camera in macOS's device tree."""
    x=subprocess.run(['ioreg','-a','-r','-l','-c','IOUSBHostDevice'],capture_output=True).stdout; found=set()
    def walk(n,inside):
        inside=inside or (n.get('idVendor')==VID and n.get('idProduct') in PIDS)
        if inside and n.get('Whole') is True and n.get('BSD Name'): found.add(n['BSD Name'])
        for c in n.get('IORegistryEntryChildren',[]): walk(c,inside)
    for n in plistlib.loads(x) if x else []: walk(n,False)
    return sorted(found)
class Usb:
    def __init__(s,flash=False): s.dev=None; s.word=None; s.rom=False; s.flash=flash     # word: the address of a write whose data is to follow
    def open(s):
        import usb.core,usb.util
        from .usb_link import backend
        s.close(); be=backend()
        if be is None: raise OSError('libusb is missing: brew install libusb')
        d=usb.core.find(custom_match=lambda x:x.idVendor==VID and x.idProduct in PIDS,backend=be)
        if d is None: raise OSError('no 1b3f:8301 or 1b3f:8006 on USB: put a card in the camera, then plug it in')
        i=next((i for i in d.get_active_configuration() if i.bInterfaceClass==8),None)
        if i is None: raise OSError(f'{d.idVendor:04x}:{d.idProduct:04x} is not a disk now: put its card in, then switch it on and plug it in')
        for k in disks():
            if subprocess.run(['diskutil','unmountDisk',k]).returncode: raise OSError(f'{k} could not be unmounted')
        s.dev,s.n,s.word,s.rom=d,i.bInterfaceNumber,None,d.idProduct==0x8006
        try:
            try: d.detach_kernel_driver(s.n); time.sleep(1.5)
            except usb.core.USBError as x: print('detaching:',x)
            usb.util.claim_interface(d,s.n); e=list(i)
            s.o=next(x for x in e if not x.bEndpointAddress&0x80); s.i=next(x for x in e if x.bEndpointAddress&0x80)
        except BaseException: s.close(); raise
        return {'id':f'{d.idVendor:04x}:{d.idProduct:04x}','packet':s.o.wMaxPacketSize}
    def out(s,data,ms): s.o.write(data,ms)
    def read(s,n,ms): return bytes(s.i.read(n,ms))
    def clear(s,which): (s.i if which=='in' else s.o).clear_halt()
    def close(s):
        if s.dev is None: return
        import usb.util
        d,s.dev=s.dev,None
        for f in(lambda:usb.util.release_interface(d,s.n),lambda:d.attach_kernel_driver(s.n),lambda:usb.util.dispose_resources(d)):
            try: f()
            except Exception as x: print('giving the disk back:',x)
def answer(u,q):
    op=q['op']; ms=min(int(q.get('ms',3000)),30000)
    if op=='open': r=u.open(); print(time.strftime('%T'),'open',r,flush=True); return r
    if op=='close': return u.close()
    if op not in('out','in','clear'): raise ValueError('unknown op')
    if u.dev is None: raise OSError('the camera is not open')
    if op=='out':
        p=bytes.fromhex(q['data']); a,u.word=u.word,None
        if a is not None:
            check_word(a,p,u.rom)
            if len(p)==4: print(time.strftime('%T'),f'write {a:#x} = {p.hex()}',flush=True)
            return u.out(p,ms)
        w=check(p,u.rom,u.flash)
        if p[15:17]==b'\xf1\xf1' and p[17] in WRITES: print(time.strftime('%T'),f'flash operation {p[17]:02x} at 0x{p[18:21].hex()}',flush=True)
        r=u.out(p,ms); u.word=w; return r
    if op=='in': return u.read(min(int(q['n']),1<<20),ms).hex()
    return u.clear(q['which'])
def serve(u,path=SOCK):
    if os.path.lexists(path):
        t=socket.socket(socket.AF_UNIX)
        try: t.connect(path); raise SystemExit('a broker is already running')
        except OSError: os.unlink(path)
        finally: t.close()
    v=socket.socket(socket.AF_UNIX); m=os.umask(0o177)
    try: v.bind(path)
    finally: os.umask(m)
    if os.environ.get('SUDO_UID'): os.chown(path,int(os.environ['SUDO_UID']),int(os.environ['SUDO_GID']),follow_symlinks=False)
    v.listen(1); print('broker ready; leave it running, Ctrl-C stops it',flush=True)
    try:
        while True:
            c,_=v.accept(); print(time.strftime('%T'),'client connected',flush=True)
            try:
                with c,c.makefile('rwb') as f:
                    for line in f:
                        try: r={'result':answer(u,json.loads(line))}
                        except Exception as x: r={'error':str(x),'errno':getattr(x,'errno',None)}
                        f.write(json.dumps(r).encode()+b'\n'); f.flush()
            except OSError as x: print('client:',x)
            finally: u.close(); print(time.strftime('%T'),'client gone, camera given back',flush=True)
    except KeyboardInterrupt: print('stopped')
    finally: u.close(); v.close(); os.unlink(path)
class Client:
    """The camera through the broker. `out` and `inp` stand for pyusb's two endpoints."""
    def __init__(s,path=SOCK):
        s.k=socket.socket(socket.AF_UNIX)
        try: s.k.connect(path)
        except PermissionError: raise SystemExit('the broker was started by another user')
        except OSError: raise SystemExit('the broker is not running. In another terminal: '+START)
        s.f=s.k.makefile('rwb'); s.out,s.inp=End(s,'out'),End(s,'in')
    def call(s,op,**a):
        s.f.write(json.dumps({'op':op,**a}).encode()+b'\n'); s.f.flush(); l=s.f.readline()
        if not l: raise SystemExit('the broker has stopped')
        r=json.loads(l)
        if 'error' in r: raise OSError(r['errno'],r['error']) if r['errno'] else OSError(r['error'])
        return r['result']
    def close(s): s.f.close(); s.k.close()
class End:
    def __init__(s,c,which): s.c,s.which=c,which
    def write(s,b,ms=3000): s.c.call('out',data=bytes(b).hex(),ms=ms)
    def read(s,n,ms=3000): return bytes.fromhex(s.c.call('in',n=n,ms=ms))
    def clear_halt(s): s.c.call('clear',which=s.which)
def main(a):
    if os.geteuid(): raise SystemExit('run it with sudo')
    if set(a)-{'--allow-flash-write'}: raise SystemExit(__doc__)
    signal.signal(signal.SIGTERM,signal.default_int_handler); serve(Usb('--allow-flash-write' in a))
