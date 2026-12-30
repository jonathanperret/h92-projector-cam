"""Tests write_flash.py, unchanged, through the broker's own code and rules, against the BootROM in the emulator (../emulator). No camera.
    cargo build --release --manifest-path emulator/Cargo.toml && python3 tools/test_write_flash.py"""
import os,random,subprocess,sys,tempfile,threading,time
D=os.path.dirname(os.path.dirname(os.path.abspath(__file__))); T=tempfile.TemporaryDirectory(dir='/tmp'); os.environ['GPBROKER_SOCK']=T.name+'/s'
import gpbroker,write_flash
write_flash.ROOT=T.name     # its copies of the flash go there
IMG=open(D+'/dumps/flash.bin','rb').read(); SECTOR=0x1000
class Usb:
    """In place of gpbroker.Usb: the same calls, with the emulated camera at the other end."""
    word=None; rom=True; flash=False; dev=None; p=None
    def start(s,flash):
        s.stop(); f=T.name+'/start.bin'; open(f,'wb').write(flash)
        s.p=subprocess.Popen([D+'/emulator/target/release/usbhost',f],stdin=subprocess.PIPE,stdout=subprocess.PIPE,text=True)
        while (l:=s.p.stdout.readline())!='ready\n': assert l,'the emulator has stopped'
    def stop(s):
        if s.p: s.p.stdin.close(); s.p.wait(); s.p=None
    def ask(s,q):
        s.p.stdin.write(q+'\n'); s.p.stdin.flush(); a=s.p.stdout.readline().split()
        if a[0]=='ok': return ' '.join(a[1:])
        raise OSError(32,'stall') if a[0]=='stall' else OSError(60,' '.join(a))
    def open(s): s.dev=1; s.word=None; return {'id':'1b3f:8006','packet':512}
    def out(s,d,ms): s.ask('out '+d.hex())
    def read(s,n,ms): return bytes.fromhex(s.ask(f'in {n}'))
    def clear(s,which): pass
    def close(s): s.dev=None
    def contents(s): s.ask(f'save {T.name}/now.bin'); return open(T.name+'/now.bin','rb').read()
    def stats(s): e,p,early,sp=s.ask('stats').split(); return int(e),int(p),int(early),int(sp,16)
u=Usb(); u.start(b'\xff'*len(IMG)); threading.Thread(target=gpbroker.serve,args=(u,),daemon=True).start()
while not os.path.exists(gpbroker.SOCK): time.sleep(.01)
def run(*a): print('$ write_flash.py',*(os.path.basename(x) for x in a)); write_flash.main(list(a))
def stops(text,*a):
    try: run(*a)
    except (SystemExit,OSError) as x: assert text in str(x),x; print('  stopped, as it must:',x); return
    raise AssertionError('should have stopped')
def idle():
    while u.dev: time.sleep(.01)     # the broker has seen that the client is gone
def pointer(): return u.ask('peek f80001bc 4')
names=[write_flash.save(bytes([i])) for i in range(5)]     # most within one second
assert len(set(names))==5 and [open(n,'rb').read() for n in names]==[bytes([i]) for i in range(5)],'a copy was overwritten'
full=T.name+'/flash.bin'; open(full,'wb').write(IMG)
# 1. A header lost: found, not repaired without --write, refused by the broker without its option
bad=bytearray(IMG); bad[:0x200]=b'\xff'*0x200; bad=bytes(bad); u.start(bad)
code=gpbroker.ROM_CODE; cam=__import__('gpmem').Cam()     # as macOS does when the camera is plugged in; each one moves the BootROM's buffer
for _ in range(4): assert len(cam.xfer(b'\x12\0\0\0\x24\0',36))==36
cam.c.close(); idle(); assert u.ask('peek f8000178 4')=='900600f8'
u.ask('poke f8000178 000600f8'); u.ask(f'poke {code.start:x} '+'a5'*len(code))
c=write_flash.Flash(__import__('gpmem').Cam()); assert c.read(0,0x10000)==bad[:0x10000]; c.c.word(0xb0000000); c.c.sense(); c.c.c.close(); idle()
assert u.ask(f'peek {code.start:x} {len(code):x}')=='a5'*len(code),'the BootROM uses the memory of our code'
u.ask('poke f8000178 900600f8')
run(full); idle(); assert u.ask('peek f8000178 4')=='000600f8'; stops('--allow-flash-write',full,'--write'); idle(); assert u.contents()==bad and u.stats()[0]==0 and pointer()=='311700f0'
# 2. Repaired; the stock firmware starts
u.flash=True; run(full,'--write'); idle(); assert u.contents()==IMG and pointer()=='311700f0'
n=u.stats(); print('  erases, page programs, commands too early, lowest stack pointer:',*n[:3],hex(n[3])); assert n[0]==2 and n[2]==0
assert u.ask('boot')=='firmware'; print('  the firmware starts')
# 3. A blank flash with data where there should be none; stopped half-way; done again from the state that this leaves
r=random.Random(1); bad=bytearray(b'\xff'*len(IMG))
for a in (0x3000,0x600000,0x7ff000): bad[a:a+SECTOR]=r.randbytes(SECTOR)
bad=bytes(bad); u.start(bad); real=write_flash.Flash.write_sector; left=[100]
def breaks(s,a,b):
    if not left[0]: raise OSError('cable pulled')
    left[0]-=1; real(s,a,b)
write_flash.Flash.write_sector=breaks; stops('cable pulled',full,'--write'); idle(); write_flash.Flash.write_sector=real
half=u.contents(); assert half!=IMG and half[:SECTOR]==b'\xff'*SECTOR
assert u.ask('boot')=='usb'; print('  half-way, the BootROM comes back to USB by itself')
u.start(half); run(full,'--write'); idle(); assert u.contents()==IMG and u.stats()[2]==0
# Over a flash that starts: until the last word there is no header that the BootROM takes
other=bytearray(IMG); other[0x100000:0x100000+3*SECTOR]=r.randbytes(3*SECTOR); other=bytes(other); F=write_flash.Flash
def stopped_at(name,test,why='the power fails'):
    """write_flash.py over `other`, until F.name is called with what `test` is true for: the flash then"""
    real=getattr(F,name); u.start(other)
    def f(s,*a):
        if test(*a): raise OSError(why)
        return real(s,*a)
    setattr(F,name,f)
    try: stops(why,full,'--write')
    finally: setattr(F,name,real)
    idle(); d=u.contents(); assert u.ask('boot')=='usb'; return d
assert stopped_at('erase',lambda a:a==0)==bytes(4)+other[4:]
assert stopped_at('erase',lambda a:a!=0)==b'\xff'*SECTOR+other[SECTOR:]
assert stopped_at('program',lambda a,b:a==0 and b[:4]==IMG[:4])==b'\xff'*4+IMG[4:]
print('  the BootROM comes back to USB from each')
# The erase of the header does nothing, though the chip says that it is done; and a sector that has changed after it was written
real=F.erase; F.erase=lambda s,a:a and real(s,a); u.start(other); stops('sector 0x0 could not be written',full,'--write'); F.erase=real
idle(); assert u.contents()==bytes(4)+other[4:]
real=F.read; F.read=lambda s,a,n:(lambda d:d[:0x5000]+bytes([d[0x5000]^1])+d[0x5001:] if n==len(IMG) else d)(real(s,a,n)); u.start(other)
stops('no header was written',full,'--write'); F.read=real; idle(); assert u.contents()==b'\xff'*SECTOR+IMG[SECTOR:]
# 4. The trial on a blank sector, and its refusals
u.start(bad); stops('not blank','--try','0x3000'); idle(); assert u.stats()[0]==0
run('--try','0x7f0000'); idle(); assert u.contents()==bad and u.stats()[:2]==(2,2)
# 5. Our code refuses what is not in order, by itself
cam=__import__('gpmem').Cam()
with write_flash.opened(cam) as f:
    b=bytes(range(256))*2; cam.write_block(gpbroker.BUFFER,b)
    for op,a,k in ((0x12,0x7f0000,write_flash.checksum(b)^1),(0x12,0x7f0100,write_flash.checksum(b)),(0x20,0x7f0200,0),(0x20,0x800000,0),(0x33,0,0)):
        try: f.ask(op,a,k); raise AssertionError('accepted')
        except OSError as x: assert 'refused' in str(x),x
cam.c.close(); idle(); assert u.contents()==bad; u.stop(); print('PASS')
