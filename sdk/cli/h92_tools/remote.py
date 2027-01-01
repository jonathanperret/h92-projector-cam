"""Drives an app of the H92 SDK (sdk/), or our firmware, from the computer, over the camera's USB link: reads the screen, presses buttons, shows
pictures, sets the clock. For tests with nobody at the camera too: `import remote`, or `from h92_tools import remote`. Needs pyusb, and
Pillow for `show` and `rate`; no root.
    h92 remote COMMAND [COMMAND ...]           one after the other, for example:
    h92 remote tap right tap ok still shot album.png
        shot FILE.png          the app's screen, as a picture
        tap BUTTONS            a short press: projector, left, power, shutter, right, ok. `left+ok`: both together
        hold BUTTONS SECONDS   a longer one. Held for 3 s, the power button ends any app
        still SECONDS          waits until the screen has not changed for so long; an error after 30 s
        sleep SECONDS
        text                   what println! has said since the last time
        status                 battery, cable, lamp, buttons, pictures
        show WHAT SECONDS      a picture, or a folder of them, on the screen and in the projection, each for so long. `-`: until Ctrl-C, a
                               folder over and over, 3 s each. Then the app's screen comes back
        lamp on, lamp off      THE PROJECTOR'S LAMP: nobody may be looking into the lens. So do the buttons
                               `power+projector`, which switch it. It goes off when
                               this program ends, so give it with a `show` or a `sleep`: lamp on show slides -
        time                   the camera's clock, and how far it is from this computer's
        set-time               sets it to this computer's
        rate FILE              how fast questions, screens and pictures like this one go
        leave                  ends the app, for the loader or the stock firmware's disk
In the repository also: .venv/bin/python tools/remote.py COMMAND ...
The camera lets go of the buttons, the picture and the lamp 3 s after the last word from here."""
import contextlib,datetime,io,os,struct,sys,threading,time,zlib
from . import usb_link
STATUS,PICTURE,TAKE,BUTTONS,FILE,DATA,SHOW,LAMP,ASK_TIME,TIME,SET_TIME=0x20,0x21,0x22,0x23,0x30,0x31,0x32,0x33,0x40,0x41,0x42      # sdk/h92/src/remote/mod.rs
NAMES='projector','left','power','shutter','right','ok'
W,H=320,240
MOST_FILE=0x10000
TROUBLE={1:'not a picture that the camera can read',2:'the app has left no memory for it',3:'the chip did not answer in time',
    4:"the flash has no settings of the stock firmware, which name the clock's year",5:'the clock cannot hold this date'}
TAP=.08
from .usb_link import Refused
def mask(buttons):
    r=0
    for k in buttons.split('+'):
        if k not in NAMES: raise SystemExit(f'{k}: no such button; there are '+', '.join(NAMES))
        r|=1<<NAMES.index(k)
    if r&~4==24 or bin(r&~4).count('1')>2: raise SystemExit(f'{buttons}: the camera tells two buttons at a time, but not the shutter with right, and the power button with any of these')
    return r
class Picture:
    """320 x 240 pixels, RGB565, in rows"""
    def __init__(s,pixels): s.pixels=pixels
    def __eq__(s,o): return s.pixels==o.pixels
    def pixel(s,x,y):
        p=s.pixels[y*W+x]; r,g,b=p>>11,p>>5&63,p&31
        return r<<3|r>>2,g<<2|g>>4,b<<3|b>>2
    def part(s,x,y,w,h): return [s.pixels[i*W+x:i*W+x+w] for i in range(y,y+h)]
    def save(s,name):
        rows=b''.join(b'\0'+b''.join(bytes(s.pixel(x,y)) for x in range(W)) for y in range(H))
        chunk=lambda t,d:struct.pack('>I',len(d))+t+d+struct.pack('>I',zlib.crc32(t+d))
        with open(name,'wb') as f:
            f.write(b'\x89PNG\r\n\x1a\n'+chunk(b'IHDR',struct.pack('>2I5B',W,H,8,2,0,0,0))+chunk(b'IDAT',zlib.compress(rows))+chunk(b'IEND',b''))
def unpack(d):
    """The pixels of an answer: sdk/h92/src/remote/runs.rs"""
    w=struct.unpack(f'<{len(d)//2}H',d); r=[]; i=0
    while i<len(w):
        n=(w[i]&0x7fff)+1
        if w[i]&0x8000: r+=w[i+1:i+2]*n; i+=2
        else: r+=w[i+1:i+1+n]; i+=1+n
    return r
def jpeg(picture):
    """A file for the camera: the whole picture on black, turned as the panel wants it. `picture`: a name, a file or a PIL.Image"""
    try: from PIL import Image,ImageOps
    except ImportError: raise SystemExit('this needs Pillow. For the command h92, install it with `--with pillow`; in the repository: uv pip install --python .venv/bin/python pillow')
    p=picture if isinstance(picture,Image.Image) else Image.open(picture)
    p=ImageOps.exif_transpose(p).convert('RGBA'); p=Image.alpha_composite(Image.new('RGBA',p.size,'black'),p).convert('RGB')
    p=ImageOps.pad(p,(W,H),Image.Resampling.LANCZOS,color='black').transpose(Image.Transpose.ROTATE_270)
    for quality in 92,80,60,30:
        f=io.BytesIO(); p.save(f,'JPEG',quality=quality,subsampling=2)
        if len(f.getvalue())<=MOST_FILE: return f.getvalue()
    raise SystemExit('the picture does not get small enough')
class Status:
    def __init__(s,d):
        s.pictures,s.changes,s.since_change,s.uptime,s.battery,s.events,board,flags,s.trouble,buttons,seen=struct.unpack('<4I2H5B3x',d)
        s.cable,s.lamp,s.light=(bool(board>>i&1) for i in range(3)); s.covered,s.taken,s.busy=(bool(flags>>i&1) for i in range(3))
        s.held,s.buttons=([n for i,n in enumerate(NAMES) if k>>i&1] for k in (buttons,seen))
    def __str__(s):
        steps=sum(s.battery>=v for v in (435,455,465,485,495)); yes=lambda b:'on' if b else 'off'
        return (f"battery {s.battery} ({f'{steps} of 5' if s.battery>=415 else 'empty'}), cable {'in' if s.cable else 'out'}, screen's light {yes(s.light)}, lamp {yes(s.lamp)}\n"
            f"shows {'the picture of the computer' if s.covered else 'the screen of the app'}; {s.pictures} pictures of the app, {s.changes} changes, the last {s.since_change/1000:.1f} s ago\n"
            f"buttons: {'+'.join(s.buttons) or 'none'}, {s.events} events; running for {s.uptime/1000:.0f} s")
class Camera:
    """An app of the H92 SDK, over the link that it starts with"""
    def __init__(s,link=None): s.link=link or usb_link.Link(); s.lock=threading.RLock(); s.most=s.link.largest; s.asked=False
    def transfer(s,request,value,f,again):
        for left in 2,1,0:
            try:
                with s.lock: return f()
            except OSError as e:      # usb.core.USBError is one
                if getattr(e,'errno',None)==19 or not again or not left: raise
    def get(s,request,value=0,length=4096): return s.transfer(request,value,lambda:s.link.get(request,length,value),True)
    def put(s,request,value=0,data=b''): s.transfer(request,value,lambda:s.link.put(request,data,value),False)
    def status(s): return Status(s.get(STATUS))
    # Buttons and screen
    def press(s,buttons,seconds):
        """Returns at once. The time counts from when the app has seen the button; no buttons: lets go"""
        s.put(BUTTONS,0,struct.pack('<2BH',mask(buttons) if buttons else 0,0,round(seconds*1000)))
    def tap(s,buttons,seconds=TAP):
        """Returns when the app has seen the button go down and up"""
        before=s.status(); s.press(buttons,min(seconds,10)); end=time.monotonic()+max(0,seconds-10); limit=end+16
        while time.monotonic()<end: time.sleep(.5); s.press(buttons,min(10,max(.001,end-time.monotonic())))
        if (s.up(limit).events-before.events&0xffff)<2*len(set(buttons.split('+'))): raise TimeoutError(f'the app has not looked at its buttons: {buttons} is lost')
    def up(s,limit):
        while (now:=s.status()).held or now.buttons:
            if time.monotonic()>limit: raise TimeoutError('a button does not come up: is it held at the camera, or does the app not look at its buttons?')
            time.sleep(.01)
        return now
    @contextlib.contextmanager
    def holding(s,buttons):
        """with camera.holding('power'): ..."""
        stop=threading.Event()
        def renew():
            while not stop.wait(.5): s.press(buttons,2)
        s.press(buttons,2); t=threading.Thread(target=renew,daemon=True); t.start()
        try: yield
        finally: stop.set(); t.join(); s.press('',0); s.up(time.monotonic()+5)
    def still(s,seconds=.5,within=30):
        """Waits until the app has not changed its screen for so long, from now on"""
        start=time.monotonic()
        while True:
            now=s.status(); passed=time.monotonic()-start
            if min(passed,now.since_change/1000)>=seconds: return
            if passed>within: raise TimeoutError(f'the screen still changes after {within} s')
            time.sleep(min(.05,seconds))
    def picture(s):
        """The app's screen, all of one moment"""
        for left in range(5,-1,-1):
            try:
                s.put(TAKE,1); p=[]
                while len(p)<W*H: p+=unpack(s.get(PICTURE,len(p)//2))
                s.put(TAKE,0); break
            except Refused:
                if not left: raise
                time.sleep(.1)
        # In the order of the panel: up the columns
        return Picture([p[x*H+H-1-y] for y in range(H) for x in range(W)])
    def text(s):
        r=b''
        while d:=s.transfer(usb_link.PRINTED,0,lambda:s.link.get(usb_link.PRINTED,4096),False): r+=d
        return r.decode('utf-8','replace').replace('\r\n','\n')
    # Pictures and lamp
    def finished(s,within=6):
        """Waits for what the camera does in the app's time"""
        end=time.monotonic()+within
        while (now:=s.status()).busy:
            if time.monotonic()>end: raise TimeoutError('the app does not look at its buttons, so it leaves no time for this')
            time.sleep(.002)
        asked,s.asked=s.asked,False
        if asked and now.trouble: raise RuntimeError(TROUBLE.get(now.trouble,f'trouble {now.trouble}'))
    def send(s,file):
        """Shows a file made by `jpeg`. The next one can already come while the camera works on it"""
        s.put(FILE,0,struct.pack('<I',len(file)))
        for i in range(0,len(file),s.most): s.put(DATA,i,file[i:i+s.most])
        s.finished(); s.job(SHOW,1)
    def job(s,*a): s.put(*a); s.asked=True
    def show(s,picture): s.send(jpeg(picture)); s.finished()
    def hide(s): s.put(SHOW,0)
    def lamp(s,on): s.put(LAMP,int(on))
    def stay(s,seconds):
        """Sleeps, and keeps what the camera shows and does for us"""
        end=time.monotonic()+seconds
        while (left:=end-time.monotonic())>0: time.sleep(min(left,1)); s.status()
    # Clock
    def time(s): s.job(ASK_TIME); s.finished(); return datetime.datetime.fromtimestamp(struct.unpack('<I',s.get(TIME))[0],datetime.UTC).replace(tzinfo=None)
    def set_time(s,to=None):
        """To this computer's time, at the start of a second"""
        if not to: time.sleep(1-time.time()%1); to=datetime.datetime.now()
        s.job(SET_TIME,0,struct.pack('<Q',round((to-datetime.datetime(1970,1,1)).total_seconds()*1000))); s.finished()
    def leave(s): s.put(usb_link.LEAVE,1)
def pictures(what):
    if not os.path.isdir(what): return [what]
    r=sorted(os.path.join(what,n) for n in os.listdir(what) if n.lower().endswith(('.png','.jpg','.jpeg','.gif','.bmp','.webp')) and n[0]!='.')
    if not r: raise SystemExit(f'{what}: no pictures there')
    return r
def show(c,what,seconds):
    names=pictures(what); each=3 if seconds=='-' else float(seconds)
    try:
        while True:
            for n in names: c.show(n); c.stay(each)
            if seconds!='-': break
    except KeyboardInterrupt: print()
    finally: c.hide()
def rate(c,name):
    def timed(f,n):
        t=time.monotonic()
        for _ in range(n): f()
        return (time.monotonic()-t)/n
    file=jpeg(name); print(f'questions: {timed(c.status,100)*1000:.1f} ms each; the screen: {timed(c.picture,5)*1000:.0f} ms')
    try: each=timed(lambda:c.send(file),20); c.finished()
    finally: c.hide()
    print(f'pictures of {len(file)} bytes: {each*1000:.0f} ms each, {1/each:.1f} a second, {len(file)/each/1000:.0f} kB/s, {c.most} bytes at a time')
def clock(c):
    t=c.time(); print(t,f'({(t-datetime.datetime.now()).total_seconds()+.5:+.0f} s from this computer)')
COMMANDS={'shot':(1,lambda c,f:c.picture().save(f)),'tap':(1,Camera.tap),'hold':(2,lambda c,k,t:c.tap(k,float(t))),'still':(1,lambda c,t:c.still(float(t))),
    'sleep':(1,lambda c,t:c.stay(float(t))),'text':(0,lambda c:print(c.text(),end='')),'status':(0,lambda c:print(c.status())),'show':(2,show),
    'lamp':(1,lambda c,o:c.lamp(o=='on')),'time':(0,clock),'set-time':(0,Camera.set_time),'rate':(1,rate),'leave':(0,Camera.leave)}
def parse(a):
    """All of it before the camera hears a word"""
    r=[]
    while a:
        if a[0] not in COMMANDS: raise SystemExit(f'{a[0]}: no such command\n\n{__doc__}')
        n,f=COMMANDS[a[0]]; name,given,a=a[0],a[1:1+n],a[1+n:]
        if len(given)<n: raise SystemExit(f'{name}: something is missing after it\n\n{__doc__}')
        try:
            if name in ('tap','hold'): mask(given[0])
            if name in ('hold','still','sleep') and not 0<=float(given[-1])<1e6 or name=='show' and given[1]!='-' and not 0<float(given[1])<1e6: raise ValueError
        except ValueError: raise SystemExit(f'{name}: {given[-1]} is no time in seconds') from None
        if name=='lamp' and given[0] not in ('on','off'): raise SystemExit('lamp on, or lamp off')
        if name in ('show','rate') and not os.path.exists(given[0]): raise SystemExit(f'{given[0]}: no such file')
        r.append((f,given))
    if not r: raise SystemExit(__doc__)
    return r
def main(a,camera=None):
    commands=parse(a); c=camera or Camera(); lit=False
    try:
        for f,given in commands: lit|=given==['on']; f(c,*given)
    except (Refused,TimeoutError,RuntimeError) as e: raise SystemExit(str(e))
    finally:
        if lit:
            with contextlib.suppress(OSError,Refused): c.lamp(False)
