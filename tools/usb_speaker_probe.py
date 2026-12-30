"""Looks for the endpoint of the camera's USB controller that receives sound, while the app usb_speaker_probe
(sdk/h92/examples) runs on it.
    .venv/bin/python tools/usb_speaker_probe.py            all numbers; with one that works, the camera as a USB speaker;
                                                           then the app ends
    .venv/bin/python tools/usb_speaker_probe.py stay       the same, but the app goes on for 20 s more
    .venv/bin/python tools/usb_speaker_probe.py numbers    without the speaker
    .venv/bin/python tools/usb_speaker_probe.py speaker I N  only the speaker, with endpoint N in interface I
    .venv/bin/python tools/usb_speaker_probe.py leave      only ends the app
The sound output that is chosen on the computer stays as it is: a voice speaks to the camera alone, which counts the
bytes and plays nothing."""
import struct,subprocess,sys,time
import usb.core
CANDIDATES=((12,8,9,10,11,13,14),(15,3,4,5,6,7,1)); PACKET=96; N=50; NAME='H92 speaker probe'
REGISTERS=(0x0,0x4,0x84,0x88,0x174,0x420,0x424,0x580,0x584,0x588)
COUNTS=('packets','bytes','right','missing','rNEWEP_IF','rUDC_IRQ_FLAG','longest','loudest','+0x580','+0x584','+0x588')
LISTENING=('+0x580','+0x584','+0x588','rNEWEP_IF','rEPIFALTIF')
PROCESSOR,DMA=1,2
class Probe:
    def __init__(s,configure=True,wait=20):
        t=time.time()
        while not (d:=usb.core.find(idVendor=0x1209,idProduct=1)):
            if time.time()-t>wait: sys.exit('no probe on USB')
            time.sleep(.2)
        if d.product!=NAME: sys.exit(f'another app: {d.product}')
        s.d=d
        # Not under the sound driver's feet
        if configure: d.set_configuration()
    def ask(s,what,value=0): s.d.ctrl_transfer(0x40,what,value,0,b'')
    def registers(s): return ' '.join(f'+{o:#x}={struct.unpack("<I",s.d.ctrl_transfer(0xC0,1,0,o,4))[0]:#x}' for o in REGISTERS)
    def counts(s):
        """The counters, the registers right after the pipe was switched on, and the first bytes"""
        d=bytes(s.d.ctrl_transfer(0xC0,2,0,0,128)); w=struct.unpack('<16I',d[:64])
        return dict(zip(COUNTS,w)),dict(zip(LISTENING,w[11:])),d[64:]
def pattern(n): return b''.join(bytes((0xA5,PACKET))+struct.pack('<H',i)+bytes(range(4,PACKET)) for i in range(n))
def say(c): return ' '.join(f'{k}={v:#x}' if k[0] in 'r+' and k!='right' else f'{k}={v}' for k,v in c.items())
def sweep(p,way,swapped,tested):
    """Sends to each number in turn: those with which something came, and how many packets were right."""
    found={}
    for interface in (3,4):
        for setting,e in enumerate(CANDIDATES[(interface==4)!=swapped],1):
            title=f'  interface {interface}, endpoint {e}: '
            try:
                p.d.set_interface_altsetting(interface,setting); p.ask(5,way); p.d.write(e,pattern(N))
                c,on,first=p.counts(); after=p.registers(); p.ask(5,0); p.d.set_interface_altsetting(interface,0)
            except usb.core.USBError as x: print(f'{title}NOT TESTED: {x}'); continue
            if on['rEPIFALTIF']>>4*interface&15!=setting: print(f'{title}NOT TESTED: the setting was not taken: {say(on)}'); continue
            tested.add((e,interface,way))
            print(title+(f'RECEIVED {say(c)}' if c['packets'] else 'tested, nothing came'))
            print('    switched on:',say(on)); print('    after the packets:',after)
            if c['packets']: print('    first bytes:',first[:24].hex(' ')); found[interface,e]=c['right']
    return found
def look(p):
    """The device, and what was found: right packets for each interface and endpoint"""
    tested=set(); found={}; print('registers at rest:\n ',p.registers())
    for swapped in (False,True):
        if swapped: p.ask(6,1); time.sleep(1); p=Probe()
        for title,way in (('by the processor',PROCESSOR),('by DMA',DMA)):
            print(f'{N} packets to each number, {title}'); found=sweep(p,way,swapped,tested)
            if found: break
        if found: break
    for way,title in ((PROCESSOR,'by the processor'),(DMA,'by DMA')):
        for i in (3,4):
            print(f'{title}, interface {i}: tested {sorted(e for e,j,w in tested if (j,w)==(i,way))}, not tested {sorted(e for h in CANDIDATES for e in h if (e,i,way) not in tested)}')
    return p,found
def speaker(p,i,e):
    """The computer's own sound driver must find it."""
    p.ask(6,i<<8|e); time.sleep(3); p=Probe(False)
    listed=subprocess.run(['system_profiler','SPAudioDataType'],capture_output=True,text=True).stdout
    print(f'speaker with endpoint {e} in interface {i}: '+('in the computer\'s list of sound devices' if NAME in listed else 'NOT in the computer\'s list of sound devices'))
    if NAME in listed:
        r=subprocess.run(['say','-a',NAME,'one two three'],capture_output=True,text=True,timeout=15)
        if r.returncode: print('  the voice FAILED:',r.stderr.strip())
    print(' ',say(p.counts()[0])); print(' ',p.registers()); return p
def main(a):
    p=Probe(a[:1]!=['leave'])
    if a[:1]==['leave']: return p.ask(4)
    if a[:1]==['speaker']: speaker(p,int(a[1]),int(a[2])).ask(4); return
    p,found=look(p)
    if found:
        best=max(found,key=found.get)
        print(f'RESULT: interface {best[0]}, endpoint {best[1]}: {found[best]} of {N} right; all that received: {found}')
        if a[:1]!=['numbers']: p=speaker(p,*best)
    else: print('RESULT: nothing came with any number that was tested')
    if a[:1]!=['stay']: p.ask(4)
if __name__=='__main__': main(sys.argv[1:])
