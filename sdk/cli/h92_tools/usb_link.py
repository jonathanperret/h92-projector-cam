"""Talks to an app of the H92 SDK over the link that every app starts with. The requests: sdk/usb-link/src/wire.rs.
An app that calls h.usb.serial() or h.usb.bus() ends the link, and is not found here. The rescue program (sdk/rescue) has the link too.
H92_LINK, a Unix socket, stands for the camera in tests."""
import errno,os,socket,struct,sys,time,zlib
HELLO,PRINTED,TEXT,LEAVE=0,1,2,3
IMAGE,BEGIN,PUT,START,ADDRESS,READ,WRITE=range(0x10,0x17)
STATUS=0x50             # the rescue program alone answers it
CLASS,VERSION=(0xFF,0x92),1
MOST=4096
TROUBLE={0:'an unknown request',1:'no app was sent',2:'wrong CRC: something was damaged on the way',3:'too large for the memory that is free',
    4:'outside of what may be read or written',5:'it is writing to the flash'}
class Refused(Exception): pass
class Test:
    """The camera of a test: the setup packet and the data go out, a state (0 done, 1 refused, 2 gone), a length and the data come back."""
    def __init__(s,path): s.s=socket.socket(socket.AF_UNIX); s.s.connect(path)
    def bytes(s,n):
        b=b''
        while len(b)<n:
            d=s.s.recv(n-len(b))
            if not d: raise OSError('the camera has gone')
            b+=d
        return b
    def ctrl_transfer(s,kind,request,value,index,data,timeout):
        to_us=kind&0x80; s.s.sendall(struct.pack('<2B3H',kind,request,value,index,data if to_us else len(data))+(b'' if to_us else bytes(data)))
        state,n=struct.unpack('<BI',s.bytes(5)); d=s.bytes(n)
        if state==1: raise OSError(errno.EPIPE,'stall')
        if state: raise OSError(errno.ENODEV,'gone')
        return d if to_us else len(data)
def backend():
    """libusb for pyusb, None if it is missing. First where Homebrew puts it: only Homebrew's own Python looks there by itself."""
    import usb.backend.libusb1 as L
    for path in '/opt/homebrew/lib/libusb-1.0.dylib','/usr/local/lib/libusb-1.0.dylib':
        if os.path.exists(path) and (b:=L.get_backend(find_library=lambda _:path)): return b
    return L.get_backend()
def present():
    """Whether a camera with the link is on USB. None if this Python has no pyusb, or finds no libusb."""
    if os.environ.get('H92_LINK'): return True
    if os.environ.get('H92_PORT'): return False     # a test with the loader's port alone: the real USB is not for it
    try: import usb.core
    except ImportError: return None
    b=backend()
    return bool(Link.find(usb.core,b)) if b else None
class Link:
    """get and put: one request each. Refused if the camera says no (a stall), OSError if it has gone."""
    def __init__(s,wait=20):
        t=time.time()
        if path:=os.environ.get('H92_LINK'): s.device,s.interface=Test(path),0
        else:
            import usb.core
            b=backend()
            if b is None: sys.exit('libusb is missing: brew install libusb, or the package libusb-1.0 of your system')
            while not (found:=s.find(usb.core,b)):
                if time.time()-t>wait: sys.exit('no camera with the link on USB')
                time.sleep(.2)
            s.device,s.interface=found
        hello=s.get(HELLO,64)
        if hello[:4]!=b'H92'+bytes([VERSION]): sys.exit(f'another version of the link: {hello.hex()}')
        s.largest=int.from_bytes(hello[4:6],'little')
    @staticmethod
    def find(core,backend=None):
        for d in core.find(find_all=True,backend=backend,idVendor=0x1209,idProduct=1):
            for c in d:
                for i in c:
                    if (i.bInterfaceClass,i.bInterfaceSubClass)==CLASS: return d,i.bInterfaceNumber
    def transfer(s,*a):
        try: return s.device.ctrl_transfer(*a)
        except OSError as x:            # usb.core.USBError is one
            if x.errno==errno.EPIPE: raise Refused(f'the camera refused request {a[1]:#x}') from None
            raise
    def get(s,request,most,value=0,timeout=2000): return bytes(s.transfer(0xC1,request,value,s.interface,most,timeout))
    def put(s,request,data=b'',value=0,timeout=2000): return s.transfer(0x41,request,value,s.interface,data,timeout)
    def is_rescue(s):
        """How the rescue program stands, or None if something else runs."""
        try: return s.get(STATUS,64,timeout=20000)
        except Refused: return None
    def ask(s,request,data=b'',value=0):
        """A request for the loader; it says why it refuses one."""
        try: s.put(request,data,value,10000)
        except Refused: raise RuntimeError('the camera refused: '+TROUBLE.get(s.get(IMAGE,12)[0],'for an unknown reason')) from None
    def send(s,image):
        """Brings an image into the camera's memory, where it waits."""
        room=struct.unpack_from('<I',s.get(IMAGE,12),4)[0]
        if len(image)>room: raise RuntimeError(f'{len(image):#x} bytes, and there is room for {room:#x}')
        s.ask(BEGIN,struct.pack('<I',len(image))); t=time.monotonic(); shown=0
        for at in range(0,len(image),MOST):
            d=image[at:at+MOST]
            if any(d): s.ask(PUT,d,at//256)
            if 10*(at+len(d))//len(image)>shown: shown=10*(at+len(d))//len(image); print(f'sent {shown*10} %, {time.monotonic()-t:.1f} s',flush=True)
    def start(s,image,entry,after=0):
        """Sends an app and starts it: at once, or when no request has come for `after` seconds."""
        print(f'app: {len(image):#x} bytes, entry {entry:#x}'); s.send(image)
        s.ask(START,struct.pack('<2I',entry,zlib.crc32(image)),after); print('CRC right')
    def read(s,at,length):
        """What the memory, the flash (0xB0000000) or the registers hold."""
        s.ask(ADDRESS,struct.pack('<I',at)); r=[]
        for o in range(0,length,MOST):
            try: r.append(s.get(READ,min(MOST,length-o),o//256))
            except Refused: raise RuntimeError(f'the camera does not read {at+o:#x}') from None
            if len(r[-1])!=min(MOST,length-o): raise RuntimeError('an answer was cut short')
        return b''.join(r)
    def write(s,at,data): s.ask(WRITE,struct.pack('<I',at)+data)
