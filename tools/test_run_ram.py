"""Tests run_ram.py, screen.py and invert.py against the firmware's own USB command code in an emulator, and the broker's rules. No camera.
    uv run --with unicorn python tools/test_run_ram.py [OUT]     OUT: the picture drawn, 240 x 320 RGB565"""
import os,signal,struct,sys
from unicorn import *
from unicorn.arm_const import *
import gpbroker,invert,run_ram,screen
D=os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))),'dumps')
ST,LUNS,CSW,END=0xbbb6c,0x310000,0x300000,0x3f0000
def session(img):
    u=Uc(UC_ARCH_ARM,UC_MODE_ARM); u.mem_map(0,0x800000); u.mem_map(0xD1100000,0x1000); u.mem_map(0xD0500000,0x1000); u.mem_map(0xFF000000,0x1000); u.mem_map(0xC0000000,0x1000)
    u.mem_write(0,img[0x200:0x200+struct.unpack_from('<I',img,0x10)[0]])
    u.mem_write(ST,bytes(0x5c)); w=lambda a,v:u.mem_write(a,struct.pack('<I',v)); rd=lambda a:struct.unpack('<I',u.mem_read(a,4))[0]
    w(ST+4,LUNS); w(ST+8,CSW); w(ST+0x58,run_ram.STOCK); sent=[]; inbox=[]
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
