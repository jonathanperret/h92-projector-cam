"""Talks to an app of the H92 SDK over the link that every app starts with. The requests: sdk/usb-link/src/wire.rs.
An app that calls h.usb.serial() or h.usb.bus() ends the link, and is not found here.
    .venv/bin/python tools/usb_link.py                what the app prints, until control-C
    .venv/bin/python tools/usb_link.py send TEXT      text for the app
    .venv/bin/python tools/usb_link.py leave          the app ends; the loader for the next app comes
    .venv/bin/python tools/usb_link.py leave download the app ends; the BootROM's download mode comes
The rescue program (sdk/rescue) has the link too: rescue.py. Both take an app: run_app.py.
The link itself is in ../sdk/cli/h92_tools/usb_link.py, which this stands for when it is imported.
H92_LINK, a Unix socket, stands for the camera in tests."""
import sys,time
import _h92
from h92_tools import usb_link
from h92_tools.usb_link import LEAVE,Link,PRINTED,Refused,TEXT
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
    except (Refused,OSError) as x: sys.exit(str(x))
else: sys.modules[__name__]=usb_link
