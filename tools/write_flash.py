"""Makes the camera's flash equal to an image, from the BootROM's USB mode (1b3f:8006): the way to repair a camera that no longer starts.
    python3 tools/write_flash.py IMAGE            reads the flash, tells which 4 KiB sectors differ, writes nothing to it
    python3 tools/write_flash.py IMAGE --write    writes them. The broker must run with --allow-flash-write
    python3 tools/write_flash.py --try ADDRESS    in disk mode (1b3f:8301) or the BootROM: erases the BLANK sector at ADDRESS, writes 512 bytes
                                                  there, reads them back, erases it again. The broker must run with --allow-flash-write
Every write to the flash needs the owner's go-ahead (AGENTS.md). The flash as it was is saved in build/ first.
The header's sector is erased first and written last, its first word at the very end: if the work stops half-way, the BootROM finds no valid
header and comes back to its USB mode by itself, so it can be done again. The code that runs on the camera is ram/flash.inc. How it works: docs/notes/bootrom.md."""
import contextlib,os,struct,sys,time
import gpbroker,run_ram
from gpbroker import BUFFER
SIZE,SECTOR,WINDOW=0x800000,0x1000,0xB0000000
ID=bytes([0x85,0x60,0x17])     # from the data sheet of the P25D64SH
WHY={1:'refused by our code',2:'the flash controller did not answer',3:'the flash stayed busy'}
ROOT=os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
def checksum(b):
    s=0
    for w,in struct.iter_unpack('<I',b): s=((s>>1|s<<31)+w)&0xffffffff
    return s
def valid(img):
    w=struct.unpack_from('<6I',img); return w[0]==0x49495053 and w[5]==w[1]^w[0]
class Flash:
    """The flash through our code in the camera's RAM. Use `opened`."""
    def __init__(s,c): s.c=c
    def ask(s,op,a=0,check=0):
        d=s.c.xfer(b'\xf1\xf1'+bytes([op])+a.to_bytes(3,'big')+check.to_bytes(4,'big')+bytes(4)+b'GP',12)
        if len(d)!=12: raise OSError('answer '+d.hex(' '))
        r,=struct.unpack('<I',d[:4])
        if r: raise OSError(f'operation {op:02x} at {a:#x}: {WHY.get(r,r)}')
        return d[4:7],d[8]
    def erase(s,a): s.ask(0x20,a)
    def program(s,a,b):
        if s.c.rom: s.c.write_block(BUFFER,b)
        else: run_ram.write(s.c,BUFFER,b); s.flush(BUFFER)
        s.ask(0x12,a,checksum(b))     # not 02: the controller cannot fetch from the internal RAM, it writes zeros (seen)
    def flush(s,a):
        """Disk mode: evicts 512 bytes from the processor's cache, by reading other addresses that use the same lines."""
        for o in range(a&0xfff,(a&0xfff)+512,16):
            for k in range(8): s.c.read(0x400000+k*run_ram.CACHE+o,4)
    def read(s,a,n):
        if s.c.rom: return b''.join(s.c.block(WINDOW+a+i,min(n-i,0x4000)) for i in range(0,n,0x4000))
        for i in range(0,n,512): s.flush(a+i)
        return s.c.read(WINDOW+a,n)
    def write_sector(s,a,b):
        """Raises if the sector does not read back as b. It is erased even if it reads as blank: after a power cut in
        the middle of an erase, a sector may read as blank without being so for good."""
        for again in range(3):
            s.erase(a)
            for i in range(0,SECTOR,512):
                if b[i:i+512]!=b'\xff'*512: s.program(a+i,b[i:i+512])
            if s.read(a,SECTOR)==b: return
            print(f'sector {a:#x} reads back wrong',flush=True)
        raise OSError(f'sector {a:#x} could not be written')
@contextlib.contextmanager
def opened(c):
    """Our code in RAM with the pointer on it; both put back at the end. Checks the chip's numbers."""
    if c.rom:
        hook,stock,at=gpbroker.ROM_HOOK,gpbroker.ROM_STOCK,gpbroker.ROM_CODE.start
        code=open(os.path.join(run_ram.DIR,'flash_rom.bin'),'rb').read(); assert len(code)<=len(gpbroker.ROM_CODE)
        assert run_ram.word(c,hook)==stock,'the command pointer is not the stock one: switch the camera off and on'
        # Each INQUIRY moves the BootROM's command buffer 36 bytes on, into our code after a few; macOS sends four (seen)
        c.write_word(gpbroker.ROM_REPLY,struct.pack('<I',gpbroker.ROM_REPLY_AT))
        run_ram.write(c,at,code); assert c.read(at,len(code))==code,'code read back wrong'
        load=contextlib.nullcontext(); c.write_word(hook,struct.pack('<I',at))
    else: load=run_ram.loaded(c,'flash_disk.bin')
    try:
        with load:
            f=Flash(c); ident,status=f.ask(0x9f); print(f'flash ID {ident.hex(" ")}, status {status:#04x}')
            if ident!=ID or status&~2: raise SystemExit(f'expected ID {ID.hex(" ")} and no protection in the status: nothing written')
            yield f
    finally:
        if c.rom: c.write_word(hook,struct.pack('<I',stock))
def compare(img,old): return [a for a in range(0,SIZE,SECTOR) if img[a:a+SECTOR]!=old[a:a+SECTOR]]
def update(f,img,old):
    todo=compare(img,old); t=time.time()
    if not todo: return
    # From here to the last step, no valid header; nothing else is touched before that is certain. Its first word is made zeros before the erase,
    # which could stop with the words that the BootROM looks at still whole and the others not
    if old[:4]!=b'\xff'*4: f.program(0,bytes(4)+b'\xff'*508)
    f.write_sector(0,b'\xff'*SECTOR)
    order=[a for a in todo if a]
    for n,a in enumerate(order,1):
        f.write_sector(a,img[a:a+SECTOR])
        if n%64==0 or n==len(order): print(f'{n} of {len(order)} sectors, {time.time()-t:.0f} s',flush=True)
    print('all but the header is written; reading it back',flush=True)
    if bad:=compare(b'\xff'*SECTOR+img[SECTOR:],f.read(0,SIZE)): raise SystemExit(f'{len(bad)} sectors read back wrong, the first at {bad[0]:#x}: no header was written. Run this again')
    # The BootROM takes a header by its first word and the sixth. The first word goes last, alone: a header cut short is none
    f.write_sector(0,b'\xff'*4+img[4:SECTOR]); f.program(0,img[:4]+b'\xff'*508)
def attempt(f,a):
    b=bytes((i*i+i//256*7+1)&255 for i in range(512)); blank=b'\xff'*512
    if a%SECTOR or not 0<a<SIZE: raise SystemExit('the address of a sector, a multiple of 0x1000, not 0')
    if f.read(a,SECTOR)!=b'\xff'*SECTOR: raise SystemExit(f'the sector at {a:#x} is not blank: nothing written')
    f.erase(a); f.program(a,b); got=f.read(a,512); f.erase(a); end=f.read(a,SECTOR)
    if got!=b: raise SystemExit('read back wrong: '+got[:32].hex(' ')+' ...; '+('blank' if got==blank else 'not blank'))
    if end!=b'\xff'*SECTOR: raise SystemExit('the sector is not blank after the last erase')
    print('PASS: 512 bytes written and read back, sector blank again')
def save(b):
    """Keeps b in a new file of build/, never over another one. Gives its name."""
    os.makedirs(ROOT+'/build',exist_ok=True); p=ROOT+time.strftime('/build/flash-before-%Y%m%d-%H%M%S')
    for n in range(1,100):
        name=p+(f'-{n}' if n>1 else '')+'.bin'
        try:
            with open(name,'xb') as o: o.write(b)
            return name
        except FileExistsError: pass
    raise SystemExit(f'too many files {p}*: nothing written')
def main(args):
    from gpmem import Cam
    write='--write' in args; trial='--try' in args; rest=[x for x in args if x not in('--write','--try')]
    if len(rest)!=1 or trial and write or rest[0].startswith('-'): raise SystemExit(__doc__)
    if not trial:
        img=open(rest[0],'rb').read()
        if len(img)!=SIZE or not valid(img): raise SystemExit('the image must be the whole flash, 8 MiB, with a valid header')
    c=Cam()
    try:
        if trial:
            with opened(c) as f: attempt(f,int(rest[0],0))
            return
        if not c.rom: raise SystemExit('the camera is not in its BootROM (1b3f:8006): nothing written')
        old=Flash(c).read(0,SIZE); todo=compare(img,old)
        print(len(todo),'sectors of 4 KiB differ',' '.join(f'{a:#x}' for a in todo[:16])+(' ...' if len(todo)>16 else ''))
        with opened(c) as f:
            if not write or not todo: return
            print('the flash as it was:',save(old)); update(f,img,old)
            if f.read(0,SIZE)!=img: raise SystemExit('the flash does not equal the image: do not switch the camera off, run this again')
            print('PASS: the flash equals the image')
    finally: c.c.close()
if __name__=='__main__': main(sys.argv[1:])
