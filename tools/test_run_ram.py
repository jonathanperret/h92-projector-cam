"""Tests run_ram.py, screen.py, invert.py and run_app.py against the firmware's own USB command code in an emulator, and the broker's rules. No camera.
    uv run --with unicorn python tools/test_run_ram.py [OUT]     OUT: the picture drawn, 240 x 320 RGB565"""
import ctypes,os,signal,struct,sys,tempfile,types,zlib
from unicorn import *
from unicorn.arm_const import *
import gpbroker,invert,run_app,run_ram,screen
D=os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))),'dumps')
ST,LUNS,CSW,END=0xbbb6c,0x310000,0x300000,0x3f0000
def session(img):
    u=Uc(UC_ARCH_ARM,UC_MODE_ARM); u.ram=ctypes.create_string_buffer(0x800000)
    for a in(0,0xA0000000): u.mem_map_ptr(a,0x800000,UC_PROT_ALL,ctypes.addressof(u.ram))    # the same memory twice
    for a in(0xD0000000,0xD0100000,0xD0300000,0xC00E0000,0xC0020000): u.mem_map(a,0x1000)
    u.mem_map(0xD1100000,0x1000); u.mem_map(0xD0500000,0x1000); u.mem_map(0xFF000000,0x1000); u.mem_map(0xC0000000,0x1000)
    u.mem_write(0,img[0x200:0x200+struct.unpack_from('<I',img,0x10)[0]])
    u.mem_write(ST,bytes(0x5c)); w=lambda a,v:u.mem_write(a,struct.pack('<I',v)); rd=lambda a:struct.unpack('<I',u.mem_read(a,4))[0]
    w(ST+4,LUNS); w(ST+8,CSW); w(ST+0x58,run_ram.STOCK); sent=u.sent=[]; inbox=[]
    def hook(u,a,n,_):
        if a==0x5cfd0: sent.append(bytes(u.mem_read(u.reg_read(UC_ARM_REG_R0),u.reg_read(UC_ARM_REG_R1))))      # send
        elif a==0x5d160: u.mem_write(u.reg_read(UC_ARM_REG_R0),inbox.pop(0))                                   # receive
        elif a not in(0x5d4c0,0x10cb8,0x5d458,0x5d3ec): return                                                 # USB hardware
        u.reg_write(UC_ARM_REG_PC,u.reg_read(UC_ARM_REG_LR))
    u.hook_add(UC_HOOK_CODE,hook)
    def call(f,r0):
        u.reg_write(UC_ARM_REG_SP,0x3e0000); u.reg_write(UC_ARM_REG_LR,END); u.reg_write(UC_ARM_REG_R0,r0); u.emu_start(f,END,count=20000000)
        assert u.reg_read(UC_ARM_REG_PC)==END
    def cmd(cbw,data=None):
        """cbw: as the broker passes it. Its command goes through the pointer at ST+0x58 (0xf300)."""
        sent.clear(); u.mem_write(ST+0x30,cbw); w(ST+0x18,struct.unpack_from('<I',cbw,8)[0]); call(0xf300,0)
        if data: inbox.append(data); call(0x1003c,0x26)
        return list(sent)
    return cmd,rd,w,u
def cbw(op,body,n,out=False): return struct.pack('<4sIIBBB',b'USBC',7,n,0 if out else 0x80,0,16)+op+body.ljust(12,b'\0')+b'GP'
def refused(f,*a):
    try: f(*a)
    except ValueError: return True
img=bytearray(open(os.path.join(D,'flash.bin'),'rb').read()); assert img[0x10994]==1; img[0x10994]=2
cmd,rd,w,u=session(bytes(img)); R=bytes(range(1,8)); assert cmd(cbw(b'\xf0\xf0',R,2))==[(sum(R)^0x4750).to_bytes(2,'big')]
class Cam:
    writes=[]
    def read(s,a,n):
        if a==0xff000000: return bytes(4)
        r=b''
        for i in range(0,n,4): p=cbw(b'\xfd\x28',struct.pack('>I',a+i),4); assert gpbroker.check(p) is None; r+=cmd(p)[0][::-1]
        return r
    def write_word(s,a,b):
        p=cbw(b'\xfd\x2a',struct.pack('>I',a),4,True); assert gpbroker.check(p)==a; gpbroker.check_word(a,b[::-1])
        r=cmd(p,b[::-1]); assert r[-1][:4]==b'USBS' and r[-1][12]==0,r; s.writes.append(a)
    def xfer(s,cdb,n): p=cbw(cdb[:2],cdb[2:14],n); assert gpbroker.check(p) is None; return cmd(p)[0]
# the heap list as seen on the camera in disk mode, made of three blocks
w(run_ram.HEAP,0x12cea0); w(run_ram.HEAP+4,0x12cea0); w(run_ram.HEAP+8,0x800000)
for a,n,e in((0x12cea0,0x2a8708,0x2a8704),(0x2a8708,0x7ffff8,0x2b070c),(0x7ffff8,0,0x66666666)): w(a,n); w(a+4,e)
c=Cam(); run_ram.run(c,look=True,wait=0); assert not c.writes,'--look wrote something'
run_ram.run(c,wait=0); assert rd(run_ram.HOOK)==run_ram.STOCK and all(a==run_ram.HOOK or a in gpbroker.CODE for a in c.writes)
print('PASS: wrote only the code and the pointer, and put the pointer back')
FB=0x12cfc0; c.writes.clear(); w(screen.FRAME,FB); w(0xd05002c0,0x20d4); w(FB-4,0x5a5a5a5a); w(FB+screen.SIZE,0x5a5a5a5a)
screen.show(c,0,wait=0)
assert rd(FB-4)==rd(FB+screen.SIZE)==0x5a5a5a5a,'drew outside the frame buffer'
assert rd(0xd05002c0)==0x20d5,'the frame was not sent to the panel'
assert rd(run_ram.HOOK)==run_ram.STOCK and all(a==run_ram.HOOK or a in gpbroker.CODE for a in c.writes)
fb=b''.join(struct.pack('<I',rd(FB+i)) for i in range(0,screen.SIZE,4)); px=lambda x,y:struct.unpack_from('<H',fb,2*(x*240+239-y))[0]
assert [px(x,30) for x in(0,79,80,160,319)]==[0xf800,0xf800,0x07e0,0x001f,0xffff]
if len(sys.argv)>1: open(sys.argv[1],'wb').write(fb)
print('PASS: screen')
# invert.py: the pins and the controller as the stock firmware leaves them, its picture sent, interrupts on
IOA,IOB,CTRL,I,O=0xc0000000,0xc0000020,0xd05002c0,0,4
START={IOA+8:0x12ff,IOA+12:0x34ff,IOA+O:0x562c,IOB+8:0xf,IOB+12:0x3f,IOB+O:0x3d,CTRL:0x20d4,screen.SENDING:0}
log=[]; panel=[]; reads=[0]; ends=[0]
def io_write(u,kind,a,n,v,_):
    if a==screen.SENDING: return
    assert u.reg_read(UC_ARM_REG_CPSR)&0xc0==0xc0,f'{a:#x} written with interrupts on'
    log.append((a,v)); old=rd(a)
    if a in(IOA+O,IOB+O): w(a-O+I,v)
    if a==IOB+O and not old&12 and v&12==8:    # the write strobe rises while the panel is selected
        assert rd(CTRL)==0,'the controller still has the pins'; panel.append((old>>1&1,rd(IOA+O)&0xff))
def sending_read(u,kind,a,n,v,_):
    reads[0]+=1
    if reads[0]==ends[0]: w(screen.SENDING,0)
for a in(0xc0000000,0xd0500000): u.hook_add(UC_HOOK_MEM_WRITE,io_write,begin=a,end=a+0xfff)
u.hook_add(UC_HOOK_MEM_READ,sending_read,begin=screen.SENDING,end=screen.SENDING+3)
def fresh():
    for a,v in START.items(): w(a,v)
    for x in(log,panel,c.writes): x.clear()
    reads[0]=ends[0]=0; u.reg_write(UC_ARM_REG_CPSR,0x13)
def put_back():
    assert all(rd(a)==v for a,v in START.items()),'not put back'
    assert u.reg_read(UC_ARM_REG_CPSR)&0xc0==0,'interrupts left off'
    assert rd(run_ram.HOOK)==run_ram.STOCK and all(a==run_ram.HOOK or a in gpbroker.CODE for a in c.writes)
def sent(*commands): assert panel==[(0,x) for k in commands for x in(k,0x2c)],panel
fresh(); invert.show(c,0,2,wait=0); sent(0x21,0x20,0x21,0x20,0x20); put_back()
assert {a for a,_ in log}=={IOA+O,IOB+O,CTRL},'wrote to another register'
assert all(v&~0xff==0x5600 for a,v in log if a==IOA+O) and all(v&~0xf==0x30 and v&1 for a,v in log if a==IOB+O),'changed other pins'
assert {v for a,v in log if a==CTRL}=={0,0x20d4},'started a picture or changed the mode'
one=log[:len(log)//5]; assert one[0]==(CTRL,0) and one[-1]==(CTRL,0x20d4) and sum(a==IOB+O for a,_ in one)==11,'more than one strobe a command'
class Lost(Exception): pass
def broken(at,what):
    n=[0]; good=Cam.xfer
    def xfer(s,cdb,k):
        n[0]+=1
        if n[0]==at:
            if what is Lost: raise Lost()
            os.kill(os.getpid(),signal.SIGINT)
        return good(s,cdb,k)
    return xfer
for at,what,after in((2,Lost,(0x21,0x20)),(1,KeyboardInterrupt,(0x21,0x20)),(1,Lost,(0x20,))):
    fresh(); c.xfer=broken(at,what).__get__(c)
    try: invert.show(c,5,1,wait=0)
    except what: pass
    else: raise AssertionError('the error was lost')
    finally: del c.xfer
    sent(*after); put_back()
def fails(f,*a):
    try: f(*a)
    except (RuntimeError,AssertionError) as x: return str(x)
    raise AssertionError('accepted')
fresh(); w(screen.SENDING,1); assert 'drawing' in fails(invert.show,c,0,1,0) and not c.writes and not log
with run_ram.loaded(c,'invert.bin',0):
    fresh(); w(screen.SENDING,1); assert 'on its way' in fails(invert.send,c,0x21) and not log and u.reg_read(UC_ARM_REG_CPSR)&0xc0==0
    fresh(); w(screen.SENDING,1); ends[0]=1000; invert.send(c,0x21); assert reads[0]>=1000; sent(0x21)
    fresh(); w(CTRL,0x20d5); assert 'on its way' in fails(invert.send,c,0x21) and not log
    for a,v in((IOA+8,0x7f),(IOA+12,0xfe),(IOB+8,0xb),(IOB+12,0x7),(IOB+O,0x39),(CTRL,0x2084)):
        fresh(); w(a,v); assert 'not as expected' in fails(invert.send,c,0x21) and not log,hex(a); assert u.reg_read(UC_ARM_REG_CPSR)&0xc0==0
    for k in(0,0x22,0x28,0x121): fresh(); assert 'not as expected' in fails(invert.send,c,k) and not log
print('PASS: invert')
# run_app.py: an app in two segments that share a block of 8 bytes, with a hole and a .bss
def elf(entry,*segments,machine=40):
    h=b'\x7fELF\1\1\1'.ljust(16,b'\0')+struct.pack('<HHIIIIIHHHHHH',2,machine,1,entry,52,0,0x5000000,52,32,len(segments),0,0,0); at=52+32*len(segments); p=d=b''
    for a,x,mem in segments: p+=struct.pack('<8I',1,at+len(d),a,a,len(x),mem,7,4); d+=x
    return h+p+d
code=open(os.path.join(D,'../emulator/tests/data/app.bin'),'rb').read(); A,B=code[:300],os.urandom(0x8804); far=0x9000
APP=elf(0,(0,A,300),(0x12c,code[300:],len(code)-300),(far,B,0x20000)); segments,entry=run_app.parse(APP); assert entry==0 and len(segments)==3
def no_app(b,why):
    try: run_app.parse(b)
    except run_app.NotAnApp as x: assert why in str(x),x
    else: raise AssertionError(f'accepted, but {why}')
for b,why in((b'',"no ELF"),(code,'no ELF'),(APP[:-1],'cut short'),(APP[:40],'cut short'),(elf(0,(0,A,300),machine=3),'ARM'),(elf(1,(0,A,300)),'entry'),(elf(0x200,(0,A,0x400)),'entry'),
    (elf(0,(0,A,300),(0x128,A,300)),'overlap'),(elf(0,(0,A,300),(0x500000-296,A,300)),'fit'),(elf(0,(0,A,0x800001)),'fit')): no_app(b,why)
def sections(*named):    # APP with a table of sections
    names=b'\0'; d=b''; h=[bytes(40)]
    for n,x in(*named,(b'.shstrtab',None)):
        i=len(names); names+=n+b'\0'; x=names if x is None else x; h.append(struct.pack('<10I',i,1,0,0,len(APP)+len(d),len(x),0,0,1,0)); d+=x
    b=bytearray(APP+d+b''.join(h)); struct.pack_into('<I',b,32,len(APP)+len(d)); struct.pack_into('<3H',b,46,40,len(h),len(h)-1); return bytes(b)
S=b'.h92.sound'; MUTE=sections((b'.text',b'code'),(S,b'mute'))
for b,want in((APP,False),(sections(),False),(MUTE,True),(sections((S,b'mute\0\0')),True),(sections((S,b'on')),False),(sections((S,b'')),False),(sections((S,b'muted')),False),(sections((S+b's',b'mute')),False),(MUTE[:-1],False)):
    run_app.parse(b); assert run_app.silent(b)==want,b[len(APP):]
# main, with a stand-in for the module that opens the camera: nothing here can reach a real one
class Opened(Exception): pass
def opened(): raise Opened
run_app.usb_loader.reach=lambda look=False:None    # no look at the real USB bus
real=sys.modules.get('gpmem'); sys.modules['gpmem']=types.SimpleNamespace(Cam=opened)
with tempfile.TemporaryDirectory() as t:
    for b,args,want in((APP,[],SystemExit),(APP,['--look'],SystemExit),(APP,['--sound'],Opened),(MUTE,[],Opened),(b'x',['--sound'],SystemExit)):
        open(t+'/app','wb').write(b)
        try: run_app.main([t+'/app',*args])
        except want as x: assert want is Opened or b==b'x' or 'may make a sound' in str(x),x
        else: raise AssertionError('neither refused nor taken')
if real: sys.modules['gpmem']=real
else: del sys.modules['gpmem']
LOAD=os.path.getsize(run_ram.DIR+'/load.bin'); began=[]
def at_0(u,a,n,_): began.append((bytes(u.mem_read(0,far+len(B))),u.reg_read(UC_ARM_REG_CPSR),{r:rd(r) for r in(0xd0100020,0xd0100030,0xd0100034,0xd0100038,0xd0100054,0xd0300000,0xd03000c0,0xd03001fc,0xd000002c,0xc00e0000,0xc00e002c,0xc0020080)})); u.emu_stop()
u.hook_add(UC_HOOK_CODE,at_0,begin=0,end=0)
class Gone(OSError): pass
class AppCam(Cam):
    """Loses the link once the app runs. `before`: called with each operation, to break something"""
    before=None; ops=''
    def alive(s):
        if began: raise Gone('no camera')
    def read(s,a,n): s.alive(); return super().read(a,n)
    def write_word(s,a,b): s.alive(); super().write_word(a,b)
    def xfer(s,cdb,n):
        s.alive(); s.ops+=chr(cdb[2])
        if s.before: s.before(cdb)
        return super().xfer(cdb,n)
    def data(s,cdb,n):
        s.ops+='G'
        if s.before: s.before(cdb)
        p=cbw(cdb[:2],cdb[2:14],n); assert gpbroker.check(p) is None; u.sent.clear()
        u.mem_write(ST+0x30,p); w(ST+0x18,n); u.reg_write(UC_ARM_REG_CPSR,0x13); u.reg_write(UC_ARM_REG_SP,0x3e0000); u.reg_write(UC_ARM_REG_LR,END); u.reg_write(UC_ARM_REG_R0,0)
        u.emu_start(0xf300,END,count=20000000); return u.sent[0]
    def status(s): pass
low=bytes(u.mem_read(0,0x800000)); w(gpbroker.HOOK,run_ram.STOCK)
def app_cam(before=None): u.mem_write(0,low); w(gpbroker.HOOK,run_ram.STOCK); began.clear(); c=AppCam(); c.before=before; c.writes=[]; return c
def as_before():    # the stock code, its heap below the gap, and the loader's place; the USB code's own state changes with each command
    assert not began and rd(run_ram.HOOK)==run_ram.STOCK,'pointer not put back'
    for a,b in((0,0xada64),(0x12cea0,0x2b0710),(0x7fe000,0x800000)): assert bytes(u.mem_read(a,b-a))==low[a:b],f'{a:#x} not put back'
c=app_cam(); run_app.run(c,segments,entry,look=True,wait=0); assert not c.writes and not c.ops,'--look wrote something'; as_before()
c=app_cam(); w(0xc00e0000,0xb80f); w(0xc00e002c,0x13f); w(0xc0020080,0x2060)    # as if a sound were playing
run_app.run(c,segments,entry,wait=0); (mem,cpsr,regs),=began
assert mem[:len(code)]==code and mem[far:]==B,'the app is not at 0'; assert cpsr&0xff==0xd3,hex(cpsr)
assert regs=={0xd0100020:0x1c0,0xd0100030:0xffffffff,0xd0100034:0xf,0xd0100038:1,0xd0100054:0xffffffff,0xd0300000:0x200,0xd03000c0:0x200,0xd03001fc:0xff,0xd000002c:0xa005,0xc00e0000:0xb840,0xc00e002c:0x100,0xc0020080:0x60},regs
assert bytes(u.mem_read(0x7fe000,0x1000))[LOAD:]==low[0x7fe000+LOAD:0x7ff000],'wrote above the loader'; assert c.ops.count('P')==len(run_app.blocks(segments)) and c.ops.endswith('CG'),c.ops[-5:]
# Failures before the start: all put back, but for the free gap
def lose(at,what):
    n=[0]
    def f(cdb):
        if cdb[:2]!=b'\xf1\xf1': return
        n[0]+=1
        if n[0]==at: what()
    return f
def raises(x):
    def f(): raise x
    return f
def spoil(): w((gpbroker.CODE.start-max(run_app.blocks(segments))-8&~15)+far+0x100,0x12345678)    # in the app's place, not in its hole
total=len(run_app.blocks(segments))
for before,want in((lose(5,raises(Lost())),Lost),(lose(9,raises(KeyboardInterrupt())),KeyboardInterrupt),(lose(total+1,spoil),AssertionError),(lose(300,lambda:w(0x2a870c,0x7f0000)),AssertionError),(lose(total+1,lambda:w(0xff000000,4)),RuntimeError)):
    c=app_cam(before)
    try: run_app.run(c,segments,entry,wait=0)
    except want as x: print('as it should fail:',repr(x))
    else: raise AssertionError('no failure')
    finally: w(0xff000000,0)
    w(0x2a870c,0x2b070c); as_before()
# The answer to the last command is lost
class Silent(AppCam):
    def data(s,cdb,n): super().data(cdb,n); raise Gone('timed out')
c=app_cam(); c.__class__=Silent; run_app.run(c,segments,entry,wait=0); assert began
class Deaf(AppCam):
    def data(s,cdb,n): raise Gone('timed out')
c=app_cam(); c.__class__=Deaf; assert 'not started' in fails(run_app.run,c,segments,entry,False,0); as_before()
# What load.s refuses, range and all
c=app_cam()
with run_ram.loaded(c,'load.bin',0) as at:
    op=lambda *a:run_app.result(c.xfer(run_app.command(*a),12))[0]
    top,E=at,b'EIGHT ch'; assert op(b'P',0x400000,0,E)==0 and op(b'C',0x400000,16)==0,'no range yet'
    for lo,hi in((0xf0000,top),(0x400000,top+16),(0x400000,0x400000),(0x500000,0x400000),(0x400008,top),(0x400000,top-8)): assert op(b'R',lo,hi)==0,(hex(lo),hex(hi))
    assert op(b'R',0x400000,0x700000)==1
    for a in(0,0x3ffff8,0x6ffffc,0x700000,top,0xffffff,0x400004): assert op(b'P',a,0,E)==0,hex(a)
    assert op(b'P',0x400000,0,E)==1 and op(b'P',0x6ffff8,0,E)==1 and bytes(u.mem_read(0x400000,8))==E==bytes(u.mem_read(0x6ffff8,8))
    assert run_app.ask(c,b'C',0x400000,8)==zlib.crc32(E)
    for a,n in((0x400000,0),(0x400000,6),(0x400002,8),(0x400000,0x100004),(0x3ffffc,8),(0x6ffffc,8),(0x6ffffc,0xffffff)): assert op(b'C',a,n)==0,(hex(a),hex(n))
    for n,e,m in((0,0,b'GO!!'),(0x500004,0,b'GO!!'),(0x300004,0,b'GO!!'),(8,8,b'GO!!'),(8,2,b'GO!!'),(6,0,b'GO!!'),(8,0,b'GO!?'),(8,0,b'')): assert op(b'G',n,e,m)==0,(hex(n),hex(e),m)
    for k in(b'\0',b'Q',b'p'): assert op(k,0x400000,16)==0
as_before(); u.mem_write(0,low)
print('PASS: run_app')
wr=lambda a,n=4:cbw(b'\xfd\x2a',struct.pack('>I',a),n,True)
for a in(0,0x10794,0x15,0x7fdffc,0x7ff000,0xbbbc8,0xc0000000,0xd1100000,0xb0000000): assert refused(gpbroker.check,wr(a)),hex(a)
assert refused(gpbroker.check,wr(0x14,8)) and refused(gpbroker.check,cbw(b'\xff\x2a',b'',512,True)) and refused(gpbroker.check,cbw(b'\xff\xff',b'',4))
assert refused(gpbroker.check,cbw(b'\x2a\0',b'',512,True)) and refused(gpbroker.check_word,gpbroker.HOOK,bytes(4)) and refused(gpbroker.check_word,0x14,b'12345')
class U:    # the broker's own order of things: the data only right after its command, and never in the BootROM
    dev=1; word=None; rom=False; flash=False; got=[]
    def out(s,p,ms): s.got.append(p)
u=U(); send=lambda p:gpbroker.answer(u,{'op':'out','data':p.hex()})
assert refused(send,b'1234'); send(wr(0x14)); send(b'1234'); assert refused(send,b'1234'); assert u.got==[wr(0x14),b'1234']
u.rom=True; assert refused(send,wr(0x14)) and len(u.got)==2
# In the BootROM: its own pointer and memory, one block for the flash; what changes the flash only with the option
def ff2a(a,n=1): return cbw(b'\xff\x2a',struct.pack('>IBH',a,3,n),512*n,True)
def f1(op): return cbw(b'\xf1\xf1',bytes([op]),12)
for p in (wr(gpbroker.ROM_HOOK),wr(gpbroker.ROM_CODE.start),ff2a(gpbroker.BUFFER)): gpbroker.check(p,True); assert refused(gpbroker.check,p)
for p in (ff2a(gpbroker.BUFFER,2),ff2a(gpbroker.ROM_CODE.start),ff2a(0xc0010000),wr(0xc0010004),wr(gpbroker.ROM_CODE.stop),wr(gpbroker.HOOK)): assert refused(gpbroker.check,p,True)
gpbroker.check_word(gpbroker.ROM_HOOK,struct.pack('>I',gpbroker.ROM_CODE.start),True); assert refused(gpbroker.check_word,gpbroker.ROM_HOOK,struct.pack('>I',0x20000000),True)
assert refused(gpbroker.check_word,gpbroker.BUFFER,b'1234',True)
for op in (0x02,0x12,0x20): assert refused(gpbroker.check,f1(op),True) and refused(gpbroker.check,f1(op)); gpbroker.check(f1(op),True,True)
gpbroker.check(f1(0x9f),True)
gpbroker.check(wr(gpbroker.ROM_REPLY),True); assert refused(gpbroker.check,wr(gpbroker.ROM_REPLY)); gpbroker.check_word(gpbroker.ROM_REPLY,struct.pack('>I',0xF8000600),True)
assert refused(gpbroker.check_word,gpbroker.ROM_REPLY,struct.pack('>I',0xF8000624),True)
print('PASS: the broker refuses everything else')
