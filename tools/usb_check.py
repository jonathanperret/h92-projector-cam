"""Do long requests reach the app `display` (sdk/h92/examples/display.rs) undamaged? Sends random data of several sizes over
endpoint 0, reads them back, and compares their CRC. Makes no sound, writes nothing, under 10 s:
    .venv/bin/python tools/usb_check.py
The program display/ must not run at the same time."""
import random,struct,sys,time,zlib
import usb.core
import _h92
from h92_tools import usb_link
SIZES=1,64,96,128,129,130,256,960,1920,4096; LIMIT=8; ECHO=4
def main():
    d=next(iter(usb.core.find(idVendor=0x1209,idProduct=1,find_all=True,backend=usb_link.backend())),None)
    if d is None: sys.exit('the app is not on USB')
    # Of the driver: flags that came before their packet, and those whose packet did not come soon after
    counts=lambda: struct.unpack('<2I',bytes(d.ctrl_transfer(0xC1,ECHO,1,0,8,1000)))
    end=time.time()+LIMIT; bad=0; before=counts()
    for n in SIZES:
        sent=damaged=failed=0; slowest=0; first=None; stop=time.time()+LIMIT/len(SIZES)*.8
        while time.time()<min(stop,end) and sent<200 and failed<2:
            data=random.randbytes(n); sent+=1
            try:
                t=time.time(); d.ctrl_transfer(0x41,ECHO,0,0,data,500); slowest=max(slowest,time.time()-t)
                got=bytes(d.ctrl_transfer(0xC1,ECHO,0,0,n,500))
            except usb.core.USBError as x: failed+=1; first=first or repr(x); continue
            if len(got)!=n or zlib.crc32(got)!=zlib.crc32(data):
                damaged+=1
                at=next((i for i,(a,b) in enumerate(zip(got,data)) if a!=b),len(got))
                first=first or f'{len(got)} bytes came, wrong from {at} on'
        bad+=damaged+failed
        print(f'{n:5} bytes: {sent} sent, {damaged} damaged, {failed} failed, slowest {slowest*1000:.1f} ms'+(f'; {first}' if first else ''),flush=True)
    early,late=(b-a for a,b in zip(before,counts()))
    print(f'flags before their packet: {early}, of these not followed by it at once: {late}')
    print('all good' if not bad else 'WRONG'); sys.exit(bad>0)
if __name__=='__main__': main()
