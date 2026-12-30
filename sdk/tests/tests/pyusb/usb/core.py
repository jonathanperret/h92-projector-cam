"""In the place of pyusb, for the tests: what a tool does with the camera goes to the emulated computer in ../../tests/usb_speed.rs,
and the time is the camera's."""
import os,socket,struct,time
class USBError(IOError): pass
_port=socket.socket(socket.AF_UNIX); _port.connect(os.environ['H92_PORT'])
def _read(n):
    b=b''
    while len(b)<n:
        d=_port.recv(n-len(b)); assert d,'the test has ended'; b+=d
    return b
def _ask(what,address=0,setup=bytes(8),n=0,ms=0,data=b''):
    _port.sendall(struct.pack('<BB8sIII',what,address,setup,n,ms,len(data))+data)
    good,n=struct.unpack('<II',_read(8)); d=_read(n)
    if not good: raise USBError(d.decode())
    return d
FIND,CONTROL,IN,OUT,SLEEP,TIME=range(6)
time.sleep=lambda t:_ask(SLEEP,ms=int(t*1000)) and None
time.time=lambda:int.from_bytes(_ask(TIME),'little')/1e6
class Device:
    def __init__(s,d): s.speed=d[0]; s.product=d[1:].decode()
    def set_configuration(s): pass
    def set_interface_altsetting(s,interface,setting): s.ctrl_transfer(1,11,setting,interface)
    def ctrl_transfer(s,kind,request,value=0,index=0,what=b'',ms=1000):
        out=not kind&0x80; n=len(what) if out else what
        return _ask(CONTROL,0,struct.pack('<BBHHH',kind,request,value,index,n),n,ms,bytes(what) if out else b'')
    def read(s,e,n,ms=1000): return _ask(IN,e,n=n,ms=ms)
    def write(s,e,d,ms=1000): _ask(OUT,e,ms=ms,data=bytes(d)); return len(d)
    def clear_halt(s,e): s.ctrl_transfer(2,1,0,e)
def find(idVendor,idProduct,find_all=False,backend=None):
    d=_ask(FIND,setup=struct.pack('<HHI',idVendor,idProduct,0))
    found=[Device(d)] if d else []
    return found if find_all else found[0] if found else None
