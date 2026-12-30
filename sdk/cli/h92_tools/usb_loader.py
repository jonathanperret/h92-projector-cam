"""The computer's half of the H92 SDK's own loader (sdk/h92/src/usb/loader.rs, which describes the questions and answers): for run_app.py.
The camera is a serial port then. No broker, no sudo, no other package, and nothing here writes the flash.
An app or firmware of the H92 SDK whose serial port is on is found too: its port opened at 1200 bauds and closed brings the loader.
H92_PORT, a Unix socket, stands for the loader's port in tests."""
import glob,os,plistlib,select,socket,struct,subprocess,sys,time,zlib
VID,PID=0x1209,0x0001                               # many projects share this pair: the names below count too
LOADER,APP='H92 loader','H92 projector camera'      # product names: loader.rs, usb.rs
STOCK=(0x1b3f,0x8301)
MOST=4096               # data in one question
ANSWERS={0:'refused',2:'wrong CRC',3:'too large for the memory that is free'}
class NoAnswer(Exception): pass
def devices():
    """The USB devices of interest: [(vendor, product, name, serial port or None)]."""
    r=[]
    if sys.platform!='darwin':
        for p in glob.glob('/dev/serial/by-id/usb-*'): r+=[(VID,PID,n,p) for n in(LOADER,APP) if n.replace(' ','_') in p]
        return r
    x=subprocess.run(['ioreg','-a','-r','-l','-c','IOUSBHostDevice'],capture_output=True).stdout
    def walk(n,of):      # an interface may give the pair again, without the name
        if 'idVendor' in n and 'idProduct' in n: of=(n['idVendor'],n['idProduct'],n.get('USB Product Name') or n.get('kUSBProductString') or (of[2] if of and of[:2]==(n['idVendor'],n['idProduct']) else '')); r.append(of+(None,))
        if of and 'IOCalloutDevice' in n: r.append(of+(n['IOCalloutDevice'],))
        for c in n.get('IORegistryEntryChildren',[]): walk(c,of)
    for n in plistlib.loads(x) if x else []: walk(n,None)
    return r
def port_of(name):
    """The serial port of the camera while it shows this name, or None. Two cameras are a mistake."""
    if os.environ.get('H92_PORT') or os.environ.get('H92_LINK'): return os.environ.get('H92_PORT') if name==LOADER else None     # a test: never the real USB
    p=sorted({d[3] for d in devices() if d[:3]==(VID,PID,name) and d[3]})
    if len(p)>1: raise SystemExit('more than one camera: '+', '.join(p))
    return p[0] if p else None
def set_up(f,speed):
    """Bytes as they are, both ways. DTR falls when the port is closed."""
    import termios
    a=termios.tcgetattr(f); a[0]=a[1]=a[3]=0; a[2]=termios.CS8|termios.CREAD|termios.CLOCAL|termios.HUPCL; a[4]=a[5]=speed
    a[6][termios.VMIN]=0; a[6][termios.VTIME]=0
    termios.tcsetattr(f,termios.TCSANOW,a)
def open_port(path): return os.open(path,os.O_RDWR|os.O_NOCTTY|os.O_NONBLOCK)
def touch(path):
    import termios
    f=open_port(path)
    try: set_up(f,termios.B1200); time.sleep(.1)
    finally: os.close(f)
class Port:
    def __init__(s,path):
        s.socket=None
        if path==os.environ.get('H92_PORT'): s.socket=socket.socket(socket.AF_UNIX); s.socket.connect(path); s.socket.setblocking(False); s.f=s.socket.fileno()
        else:
            import termios
            s.f=open_port(path); set_up(s.f,termios.B115200)
    def close(s): s.socket.close() if s.socket else os.close(s.f)
    def write(s,b,seconds=3):
        end=time.monotonic()+seconds
        while b:
            if not select.select([],[s.f],[],max(0,end-time.monotonic()))[1]: raise NoAnswer('the camera takes no data')
            try: b=b[os.write(s.f,b[:1024]):]
            except BlockingIOError: pass
    def read(s,seconds):
        """What there is, b'' after so long without anything."""
        if not select.select([s.f],[],[],max(0,seconds))[0]: return b''
        try: b=os.read(s.f,4096)
        except BlockingIOError: return b''
        if not b: raise OSError('the camera has gone')
        return b
def question(op,n,a=0,b=0,data=b''):
    q=b'H92>'+op+bytes((n,0,0))+struct.pack('<2I',a,b); q+=struct.pack('<I',zlib.crc32(q))
    return q+data+struct.pack('<I',zlib.crc32(data)) if op==b'P' else q
class Loader:
    def __init__(s,port): s.port,s.n,s.got=port,0,b''
    def answer(s,seconds):
        """The answer to the last question, as (state, value); older ones and noise are passed over."""
        end=time.monotonic()+seconds
        while True:
            at=s.got.find(b'H92<')
            if at>=0 and len(s.got)>=at+16:
                a=s.got[at:at+16]
                if zlib.crc32(a[:12])!=struct.unpack('<I',a[12:])[0]: s.got=s.got[at+1:]; continue
                s.got=s.got[at+16:]
                if a[5]==s.n: return a[4],struct.unpack('<I',a[8:12])[0]
                continue
            left=end-time.monotonic()
            if left<=0: raise NoAnswer('no answer from the camera')
            s.got+=s.port.read(left)
    def ask(s,op,a=0,b=0,data=b'',seconds=2,tries=4):
        """The value of the answer. What was damaged on the way is sent again."""
        for left in reversed(range(tries)):
            s.n=s.n%255+1
            try: s.port.write(question(op,s.n,a,b,data)); state,v=s.answer(seconds)
            except NoAnswer:
                if not left: raise
                time.sleep(.7)      # the camera forgets half a question after 0.5 s
                continue
            if state==1: return v
            if op!=b'P' or state!=2 or not left: raise RuntimeError(f'the loader refused {op.decode()} {a:#x}: {ANSWERS.get(state,state)}'+(f' ({v:#x})' if state>1 else ''))
def flat(segments):
    """The image from address 0 on, its holes zeros."""
    b=bytearray(max(a+len(d) for a,d in segments))
    for a,d in segments: b[a:a+len(d)]=d
    return bytes(b)
def send(l,image,entry):
    """Sends an image and starts it. True when the camera has said so, False when it has said nothing and is gone."""
    room=l.ask(b'I'); print(f'app: {len(image):#x} bytes, entry {entry:#x}; room for {room:#x}')
    l.ask(b'B',len(image)); t=time.monotonic(); shown=0
    for at in range(0,len(image),MOST):
        d=image[at:at+MOST]
        if any(d): l.ask(b'P',at,len(d),d)
        if 10*(at+len(d))//len(image)>shown: shown=10*(at+len(d))//len(image); print(f'sent {shown*10} %, {time.monotonic()-t:.1f} s',flush=True)
    for _ in range(3):
        try: l.ask(b'G',entry,zlib.crc32(image),seconds=10,tries=1); print('CRC right'); return True
        except NoAnswer: pass
        except OSError: return False
        try: time.sleep(.7); l.ask(b'I')        # still there: it has not understood
        except (NoAnswer,OSError): return False
    raise RuntimeError('the app was not started')
def leave():
    """Ends an app of ours over its link."""
    try: import usb.core
    except ImportError: raise SystemExit('an app runs, and pyusb is needed to end it: use .venv/bin/python')
    from . import usb_link
    usb_link.Link(5).put(usb_link.LEAVE,value=1)
def reach(look=False):
    """The path of the loader's port, brought by a touch if an app is there; None if the camera is not one of ours, or shows the stock
    firmware's disk after the touch."""
    if p:=port_of(LOADER): return p
    p=port_of(APP)
    linked=not p and any(d[:3]==(VID,PID,APP) for d in devices())
    if not p and not linked: return None
    if look: raise SystemExit(f'{p or APP}: a program of the H92 SDK runs, which would give way to the loader: nothing done')
    print(f'{p or APP}: asks the program that runs for the loader')
    if linked: leave()
    else: touch(p)
    return wait()
def wait():
    """What comes in the place of a program that was asked to go: the path of the loader's port, or None for the stock firmware's disk."""
    end=time.monotonic()+20
    while time.monotonic()<end:
        time.sleep(.3)
        if p:=port_of(LOADER): return p
        if any(d[:2]==STOCK for d in devices()): print("the stock firmware's disk has come"); return None
    raise SystemExit('the loader did not come: look at the screen of the camera')
def run(path,segments,entry,look=False):
    port=Port(path)
    try:
        l=Loader(port)
        if look: print(f'{path}: the loader waits, room for {l.ask(b"I"):#x} bytes; nothing sent'); return
        sure=send(l,flat(segments),entry)
    finally:
        try: port.close()
        except OSError: pass
    print('the app has started' if sure else 'the camera is gone: the app probably runs, look at its screen')
def download_mode(path):
    """The BootROM's USB mode, for write_flash.py."""
    port=Port(path); word=int.from_bytes(b'8006','little')
    try: Loader(port).ask(b'D',word,word^0xffffffff)
    finally: port.close()
    print("the BootROM's download mode comes (1b3f:8006): tools/write_flash.py. The way out: switch the camera off")
