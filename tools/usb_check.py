"""Do sound and pictures reach the app `display` (sdk/h92/examples/display.rs) whole, both on endpoint 2? The way is that of the
real ones, but the app only compares what comes: nothing is played, and nothing shown, so the lamp stays off. Under 5 s:
    .venv/bin/python tools/usb_check.py
Prints PASS or FAIL. Sends nothing unless the app on the camera is `display`, which its descriptors tell. The program display/
must not run at the same time."""
import struct,sys,time
import usb.core
import _h92
from h92_tools import usb_link
BEGIN,CHECK=1,4; CHECK_SOUND,CHECK_PICTURE=2,3
UNIT=240; PART=4  # samples, 5 ms; units sent at once
PICTURE=153600; ALONE,TOGETHER=.5,2.
def app():
    """The app `display` alone has this interface. Reads descriptors, no more"""
    d=next(iter(usb.core.find(idVendor=0x1209,idProduct=1,find_all=True,backend=usb_link.backend())),None)
    if d is None: sys.exit('REFUSED: there is no camera with an app on USB. Nothing was sent.')
    try:
        n=struct.unpack('<H',bytes(d.ctrl_transfer(0x80,6,0x200,0,9,1000))[2:4])[0]
        c=bytes(d.ctrl_transfer(0x80,6,0x200,0,n,1000))
    except usb.core.USBError as x: sys.exit(f'REFUSED: the descriptors cannot be read ({x}). Nothing was sent.')
    at=0
    while at+1<len(c) and c[at]:
        if c[at+1]==4 and c[at+5:at+8]==bytes((0xFF,0x93,2)): return d,c[at+2]
        at+=c[at]
    sys.exit(f'REFUSED: the app that runs ("{d.product}") is not this version of `display`. Nothing was sent.')
def head(kind,value,samples=b''): return (b'H92 unit'+struct.pack('<II',kind,value)+samples).ljust(512,b'\0')
def main():
    d,interface=app(); start=time.time()
    speed={2:'full',3:'high'}.get(d.speed,d.speed)
    units=pictures=0; slowest=0; why=''
    def sound():
        nonlocal units,slowest
        data=b''.join(head(CHECK_SOUND,UNIT,struct.pack(f'<{UNIT}H',*((units+u)*UNIT+i&0xFFFF for i in range(UNIT)))) for u in range(PART))
        t=time.time(); d.write(2,data,500); slowest=max(slowest,time.time()-t); units+=PART
    try:
        d.ctrl_transfer(0x41,BEGIN,0,interface,b'',1000)
        begun=time.time(); parts=round((ALONE+TOGETHER)*48000/UNIT/PART); took=0
        for part in range(parts):
            due=begun+part*PART*UNIT/48000
            # Pictures fill the time that is left, after a while without any
            while time.time()+took<due and part*PART*UNIT/48000>ALONE:
                t=time.time(); value=0xA5000000|pictures
                d.write(2,head(CHECK_PICTURE,value)+struct.pack('<I',value)*(PICTURE//4),500)
                took=time.time()-t; pictures+=1
            if (wait:=due-time.time())>0: time.sleep(wait)
            sound()
        behind=time.time()-begun-(parts-1)*PART*UNIT/48000
    except usb.core.USBError as x: why=f'a transfer failed after {units} units and {pictures} pictures: {x!r}'; behind=0
    time.sleep(.05)
    try: got=struct.unpack('<8I',bytes(d.ctrl_transfer(0xC1,CHECK,0,interface,32,1000)))
    except usb.core.USBError as x: sys.exit(f'{why}\nFAIL: endpoint 0 does not answer: {x!r}')
    came,samples,wrong,gap,seen,wrong_pictures,no_heads,played=got
    print(f'speed: {speed}')
    print(f'sound: {came} of {units} units came, {wrong} of {samples} samples wrong, {played} played')
    print(f'       slowest transfer {slowest*1000:.1f} ms, longest time without sound {gap/1000:.1f} ms (20 are normal), {behind*1000:.0f} ms behind at the end')
    print(f'pictures: {seen} of {pictures} came, {wrong_pictures} wrong, {pictures/TOGETHER:.0f} a second beside the sound')
    print(f'packets that were no head: {no_heads}')
    if not why and gap>40000: why='the sound would have gaps: the camera has 40 ms ahead'
    if not why and ((came,samples,seen)!=(units,units*UNIT,pictures) or wrong or wrong_pictures or no_heads or played): why='not all came whole'
    print(f'FAIL: {why}' if why else 'PASS',f'({time.time()-start:.1f} s)'); sys.exit(bool(why))
if __name__=='__main__': main()
