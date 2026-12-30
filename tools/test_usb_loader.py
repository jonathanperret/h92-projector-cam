"""Tests the computer's side of usb_loader.py that needs no camera: how it finds the port, the 1200-baud touch on a pseudo-terminal, and a
loader that loses or damages answers. The whole way, with the emulated camera: sdk/tests/tests/loader.rs. No camera, no real USB.
    python3 tools/test_usb_loader.py"""
import os,plistlib,pty,struct,subprocess,sys,termios,types,zlib
import usb_loader as u
os.environ.pop('H92_PORT',None); u.time=types.SimpleNamespace(sleep=lambda s:None,monotonic=__import__('time').monotonic)
def refused(f,*a,why=(SystemExit,RuntimeError,u.NoAnswer)):
    try: f(*a)
    except why as x: return str(x)
    raise AssertionError('not refused')
# Finding the camera, in what ioreg prints
def device(vid,pid,name,*ports): return {'idVendor':vid,'idProduct':pid,'USB Product Name':name,'IORegistryEntryChildren':[{'IORegistryEntryChildren':[{'IOCalloutDevice':p} for p in ports]}]}
tree=[]
u.sys=types.SimpleNamespace(platform='darwin'); u.subprocess=types.SimpleNamespace(run=lambda *a,**k:types.SimpleNamespace(stdout=plistlib.dumps(tree)))
other=device(u.VID,u.PID,'Another project','/dev/cu.x'); tree[:]=[other,device(0x2341,0x43,u.APP,'/dev/cu.y')]
assert u.reach() is None,'took a stranger for the camera'
tree[:]=[other,device(u.VID,u.PID,u.LOADER,'/dev/cu.l')]; assert u.reach()=='/dev/cu.l'
tree.append(device(u.VID,u.PID,u.LOADER,'/dev/cu.m')); assert 'more than one' in refused(u.reach)
# An interface that gives the pair again, without the name
tree[:]=[device(u.VID,u.PID,u.APP,'/dev/cu.a')]; tree[0]['IORegistryEntryChildren'][0].update(idVendor=u.VID,idProduct=u.PID); assert u.port_of(u.APP)=='/dev/cu.a'
# In a test with a camera of its own, the real USB is left alone
from h92_tools import usb_link
for name in 'H92_PORT','H92_LINK':
    os.environ[name]='/x'; assert u.port_of(u.APP) is None and usb_link.present()==(name=='H92_LINK'); del os.environ[name]
# An app gives way: to the loader, or to the stock firmware's disk; --look leaves it alone
for after,want in((device(u.VID,u.PID,u.LOADER,'/dev/cu.l'),'/dev/cu.l'),(device(*u.STOCK,'USB-MSDC DISK A'),None)):
    tree[:]=[device(u.VID,u.PID,u.APP,'/dev/cu.a')]; touched=[]
    real,u.touch=u.touch,lambda p:(touched.append(p),tree.__setitem__(slice(None),[after]))
    assert 'nothing done' in refused(u.reach,True) and not touched
    assert u.reach()==want and touched==['/dev/cu.a']; u.touch=real
# The touch, and bytes that pass unchanged
m,s=pty.openpty(); name=os.ttyname(s); u.touch(name); a=termios.tcgetattr(s); assert a[4]==a[5]==termios.B1200 and a[2]&termios.HUPCL
p=u.Port(name); assert termios.tcgetattr(s)[4]==termios.B115200
every=bytes(range(256)); p.write(every); got=b''
while len(got)<256: got+=os.read(m,256)
assert got==every; os.write(m,every); got=b''
while len(got)<256: got+=p.read(1)
assert got==every and p.read(0)==b''; p.close(); os.close(m); os.close(s)
# A loader that answers wrongly at times
class Camera:
    def __init__(s,*faults): s.faults,s.image,s.out,s.ops,s.began=list(faults),b'',b'',b'',False
    def write(s,q):
        op,n=q[4:5],q[5]; a,b=struct.unpack('<2I',q[8:16]); s.ops+=op; fault=s.faults.pop(0) if s.faults else None
        if fault=='gone': raise OSError('gone')
        if fault=='deaf': return
        ok,v=1,a
        if op==b'B': s.image=bytearray(a)
        if op==b'P': s.image[a:a+b]=q[20:20+b]
        if op==b'I': v=0x500000
        if op==b'G': v=zlib.crc32(s.image); ok=1 if v==b else 2; s.began=ok==1
        if fault=='crc': ok=2
        r=b'H92<'+bytes((ok,n,0,0))+struct.pack('<I',v); r+=struct.pack('<I',zlib.crc32(r))
        if fault=='noise': r=b'H92<H9'+r[:10]+b'\0'+r[11:]+r
        s.out+=r
        if fault=='late': s.out=b'H92<'+r[4:5]+bytes((n-1,))+r[6:12]+r[12:]+s.out
    def read(s,seconds): r,s.out=s.out[:7],s.out[7:]; return r
real=u.Loader.ask; u.Loader.ask=lambda l,*a,seconds=.05,**k:real(l,*a,seconds=.05,**k)
A,B=b'\1'*5000,b'\2'*10; image=u.flat([(0,A),(0x5000,B)]); assert image[:5000]==A and image[0x5000:]==B and not any(image[5000:0x5000])
for faults in((),('deaf',),(None,'noise'),(None,None,'crc','late'),(None,None,'deaf','crc')):
    c=Camera(*faults); assert u.send(u.Loader(c),image,0) and c.began and c.image==image,faults
c=Camera(); u.send(u.Loader(c),image,0); assert c.ops==b'IBPPPG','sent the hole too'
c=Camera(None,None,None,None,None,'deaf','deaf'); assert u.send(u.Loader(c),image,0) and c.ops.startswith(b'IBPPPGII')
c=Camera(*[None]*5,'gone'); assert u.send(u.Loader(c),image,0) is False
c=Camera(*[None]*2,*['crc']*4); assert 'wrong CRC' in refused(u.send,u.Loader(c),image,0) and not c.began
c=Camera(*['deaf']*9); assert 'no answer' in refused(u.send,u.Loader(c),image,0)
print('PASS')
