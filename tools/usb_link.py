"""Talks to an app of our SDK over the link that every app starts with. The requests: sdk/h92/src/usb/link.rs.
An app that calls h.usb.serial() or h.usb.bus() ends the link, and is not found here.
    .venv/bin/python tools/usb_link.py                what the app prints, until control-C
    .venv/bin/python tools/usb_link.py send TEXT      text for the app
    .venv/bin/python tools/usb_link.py leave          the app ends; the loader for the next app comes
    .venv/bin/python tools/usb_link.py leave download the app ends; the BootROM's download mode comes"""
import sys,time
HELLO,PRINTED,TEXT,LEAVE=0,1,2,3
CLASS,VERSION=(0xFF,0x92),1
class Link:
    """get and put: one request each. usb.core.USBError if the camera refuses it (a stall) or has gone."""
    def __init__(s,wait=20):
        import usb.core
        t=time.time()
        while not (found:=s.find(usb.core)):
            if time.time()-t>wait: sys.exit('no camera with the link on USB')
            time.sleep(.2)
        s.device,s.interface=found
        hello=s.get(HELLO,64)
        if hello[:4]!=b'H92'+bytes([VERSION]): sys.exit(f'another version of the link: {hello.hex()}')
        s.largest=int.from_bytes(hello[4:6],'little')
    def find(s,core):
        for d in core.find(find_all=True,idVendor=0x1209,idProduct=1):
            for c in d:
                for i in c:
                    if (i.bInterfaceClass,i.bInterfaceSubClass)==CLASS: return d,i.bInterfaceNumber
    def get(s,request,most,value=0,timeout=2000): return bytes(s.device.ctrl_transfer(0xC1,request,value,s.interface,most,timeout))
    def put(s,request,data=b'',value=0,timeout=2000): return s.device.ctrl_transfer(0x41,request,value,s.interface,data,timeout)
def main(a):
    if a[:1]==['send'] and a[1:]: Link().put(TEXT,' '.join(a[1:]).encode())
    elif a in (['leave'],['leave','loader']): Link().put(LEAVE,value=1)
    elif a==['leave','download']: Link().put(LEAVE,value=2)
    elif a: sys.exit(__doc__)
    else:
        l=Link()
        while True:
            if t:=l.get(PRINTED,4096): sys.stdout.buffer.write(t); sys.stdout.flush()
            else: time.sleep(.05)
if __name__=='__main__':
    try: main(sys.argv[1:])
    except KeyboardInterrupt: pass
