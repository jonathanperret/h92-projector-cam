"""Looks for the endpoint of the camera's USB controller that receives sound, while the app usb_speaker_probe
(sdk/h92/examples) runs on it.
    .venv/bin/python tools/usb_speaker_probe.py            all numbers; with one that works, the camera as a USB speaker;
                                                           then the app ends
    .venv/bin/python tools/usb_speaker_probe.py stay       the same, but the app goes on for 20 s more
    .venv/bin/python tools/usb_speaker_probe.py numbers    without the speaker
    .venv/bin/python tools/usb_speaker_probe.py speaker N  only the speaker, with endpoint N
    .venv/bin/python tools/usb_speaker_probe.py leave      only ends the app
The sound output that is chosen on the computer stays as it is: a voice speaks to the camera alone, which counts the
bytes and plays nothing."""
import struct,subprocess,sys,time
import usb.core
CANDIDATES=(12,8,9,10,11,13,14,15,3,4,5,6,7,1); PACKET=96; N=50; NAME='H92 speaker probe'
REGISTERS=(0x0,0x4,0x84,0x88,0x174,0x420,0x424,0x580,0x584,0x588)
COUNTS=('packets','bytes','right','missing','rNEWEP_IF','rUDC_IRQ_FLAG','longest','loudest','+0x580','+0x584','+0x588')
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
        d=bytes(s.d.ctrl_transfer(0xC0,2,0,0,108)); return dict(zip(COUNTS,struct.unpack('<11I',d[:44]))),d[44:]
def pattern(n): return b''.join(bytes((0xA5,PACKET))+struct.pack('<H',i)+bytes(range(4,PACKET)) for i in range(n))
def say(c): return ' '.join(f'{k}={v:#x}' if k[0] in 'r+' and k!='right' else f'{k}={v}' for k,v in c.items())
def sweep(p,way,forced=False):
    """Sends to each number in turn: those with which something came, and how many packets were right."""
    found={}
    for setting,e in enumerate(CANDIDATES,1):
        try:
            p.d.set_interface_altsetting(4,setting)
            # The controller takes this request by itself, and the computer goes on with the setting above
            if forced:
                for i in range(5): p.d.ctrl_transfer(1,11,1,i)
            p.ask(5,way); p.d.write(e,pattern(N)); c,first=p.counts()
            print(f'  endpoint {e}: {say(c)}')
            if c['packets']: print('    first bytes:',first[:24].hex(' ')); found[e]=c['right']
            # A sign of life without a packet counts too
            elif c['longest']: print('    ',p.registers())
            p.ask(5,0); p.d.set_interface_altsetting(4,0)
        except usb.core.USBError as x: print(f'  endpoint {e}: FAILED {x}')
    return found
def look(p):
    print('registers at rest:\n ',p.registers())
    for title,way,forced in (('by the processor',PROCESSOR,False),('by DMA',DMA,False),('by the processor, all interfaces at setting 1',PROCESSOR,True)):
        print(f'{N} packets to each number, {title}'); found=sweep(p,way,forced); print(' ',p.registers())
        if found: return max(found,key=found.get),found,title
    return None
def speaker(p,e):
    """The computer's own sound driver must find it."""
    p.ask(6,e); time.sleep(3); p=Probe(False)
    listed=subprocess.run(['system_profiler','SPAudioDataType'],capture_output=True,text=True).stdout
    print(f'speaker with endpoint {e}: '+('in the computer\'s list of sound devices' if NAME in listed else 'NOT in the computer\'s list of sound devices'))
    if NAME in listed:
        r=subprocess.run(['say','-a',NAME,'one two three'],capture_output=True,text=True,timeout=15)
        if r.returncode: print('  the voice FAILED:',r.stderr.strip())
    print(' ',say(p.counts()[0])); print(' ',p.registers()); return p
def main(a):
    p=Probe(a[:1]!=['leave'])
    if a[:1]==['leave']: return p.ask(4)
    if a[:1]==['speaker']: speaker(p,int(a[1])).ask(4); return
    r=look(p)
    if r: print(f'RESULT: endpoint {r[0]}, {r[2]}: {r[1][r[0]]} of {N} right; all that received: {r[1]}')
    else: print('RESULT: nothing was received with any number')
    if r and a[:1]!=['numbers']: p=speaker(p,r[0])
    if a[:1]!=['stay']: p.ask(4)
if __name__=='__main__': main(sys.argv[1:])
