"""Can the Mac and the camera exchange data by sound that nobody hears? Quiet tones from 22 kHz down to 15, one way and the other, and how
far each is above the noise. Needs the app `sweep` (sdk/h92/examples/sweep) on the camera, and pyusb.
    .venv/bin/python tools/sweep/sweep.py --dry-run            what would be played; no sound, no recording, nothing to the camera
    .venv/bin/python tools/sweep/sweep.py --noise              no tone at all: the noise of both microphones
    .venv/bin/python tools/sweep/sweep.py --level -50          one run at this level, in dB of full scale, for both devices
        --from HZ      leaves out the tones below, which more people hear
        --chart FILE   where the chart goes: build/ beside this script if not given
One run has one level, from -80 to -30, and nothing here chooses another. The Mac's level has the system's volume on top, which is printed,
and changed as little as the choice of the output is. The camera plays at step 2 of 10. The app ends 60 s after the last request.
Take your turn with the camera first (tools/camqueue). The samples stay in the memory of the two programs, and in no file."""
import argparse,base64,json,os,subprocess,sys,time
HERE=os.path.dirname(os.path.abspath(__file__)); sys.path.insert(0,os.path.dirname(HERE))
import _h92     # makes h92_tools importable
from h92_tools import usb_link
TOP,LOWEST,STEP=22000,15000,500
SOFTEST,CEILING=-80,-30
TONE,WINDOW=.6,.3        # seconds. The window is in the middle, away from fades and delays
QUIET=1.2                # seconds of noise
ENOUGH=10                # dB above the noise
LIMIT=55                 # seconds for everything
READY=b'sweep 1 ready'
class Trouble(Exception): pass

def build():
    source,program=HERE+'/sound.swift',HERE+'/build/sound'
    if not os.path.exists(program) or os.path.getmtime(program)<os.path.getmtime(source):
        os.makedirs(HERE+'/build',exist_ok=True); print('builds the sound program',flush=True)
        subprocess.run(['swiftc','-O','-swift-version','5',source,'-o',program],check=True)
    return program
class Mac:
    """sound.swift: the Mac's sound, the analysis and the chart"""
    def __init__(s): s.p=subprocess.Popen([build()],stdin=subprocess.PIPE,stdout=subprocess.PIPE,text=True); s.over=0
    def ask(s,what,**more):
        try: s.p.stdin.write(json.dumps({'do':what}|more)+'\n'); s.p.stdin.flush(); line=s.p.stdout.readline()
        except OSError: line=''
        if not line: raise Trouble(f'the sound program has ended at "{what}", state {s.p.wait()}: if macOS stopped it, the terminal\'s app may not use the microphone')
        r=json.loads(line)
        if 'error' in r: raise Trouble(r['error'])
        return r
    def tone(s,hz,level): s.ask('tone',at=hz,level=level,seconds=TONE); s.over=time.monotonic()+TONE+.1
    def close(s):
        """After the end of a tone, which would click otherwise"""
        time.sleep(max(0,s.over-time.monotonic())); s.p.stdin.close(); s.p.wait()
class Camera:
    def __init__(s,link):
        """Only reads until it has seen that the app is this one"""
        s.link,s.text=link,b''
        try:
            while s.link.get(usb_link.PRINTED,4096): pass     # what is old
            end=time.monotonic()+2; new=b''
            while READY not in new and time.monotonic()<end: time.sleep(.05); new+=s.link.get(usb_link.PRINTED,4096)
        except usb_link.Refused: new=b''
        if READY not in new: raise Trouble('the camera does not run the app sweep: nothing was sent to it')
    def ask(s,request,answer,seconds=2):
        """All requests are short: long ones have arrived damaged at high speed"""
        s.link.put(usb_link.TEXT,request.encode()+b'\n'); return s.answer(answer,seconds,request)
    def answer(s,answer,seconds=2,request='before'):
        end=time.monotonic()+seconds
        while time.monotonic()<end:
            s.text+=s.link.get(usb_link.PRINTED,4096)
            while b'\n' in s.text:
                line,s.text=s.text.split(b'\n',1); words=line.decode('utf-8','replace').split()
                if words and words[0]==answer: return words[1:]
                if words and words[0] in ('failed:','refused'): raise Trouble(f'the camera, asked "{request}": '+' '.join(words))
            time.sleep(.005)
        raise Trouble(f'the camera has not answered "{request}"')
    def tone(s,hz,level): s.ask(f't {hz} {amplitude(level)} {round(TONE*1000)}','tone')
    def record(s,seconds):
        """The samples, the true rate, and what the camera says of them"""
        r=[int(n) for n in s.ask(f'r {round(seconds*48000)}','recorded',seconds+2)]; at,n,rate=r[:3]
        d=s.link.read(at,(2*n+3)&~3)[:2*n]
        return d,rate/1000,dict(zip(('lost','lowest','highest','mean'),r[3:]))
    def quiet(s): s.ask('q','quiet')
def amplitude(level): return max(1,round(32767*10**(level/20)))

def frequencies(lowest,rate):
    """From the highest down, so that what is heard best comes last; only what a device with this rate can tell"""
    return [hz for hz in range(TOP,LOWEST-1,-STEP) if hz>=lowest and hz+150<rate/2]
def of_camera(mac,camera,seconds,hz):
    d,rate,said=camera.record(seconds)
    r=mac.ask('levels',samples=base64.b64encode(d).decode(),rate=rate,hz=hz); return r['levels'],rate,said,r['dead']
def point(hz,noise,tone=None):
    """The noise is what was there in silence, or what is beside the tone if that is more: a sound that came just then is no tone"""
    if tone is None: return {'hz':hz,'noise':noise['band']}
    return {'hz':hz,'noise':max(noise['band'],tone['beside']),'tone':tone['band']}
def above(p): return p['tone']-p['noise']
def verdict(points):
    good=[p for p in points if above(p)>=ENOUGH]; best=max(points,key=above)
    if good: return f"PASS: {len(good)} of {len(points)} tones are {ENOUGH} dB above the noise; {best['hz']/1000:g} kHz by {above(best):.0f} dB"
    return f"FAIL: no tone is {ENOUGH} dB above the noise; the best, {best['hz']/1000:g} kHz, by {above(best):.0f} dB"
def table(to_mac,to_camera,noise_only):
    if noise_only:
        print('\n   Hz   noise at the Mac   noise at the camera   (dB of full scale, in 40 Hz)')
        for a,b in zip(to_mac,to_camera): print(f"{a['hz']:5}{a['noise']:15.1f}{b['noise']:21.1f}")
        return
    print('\n        camera to Mac             Mac to camera      (dB of full scale, in 40 Hz)\n   Hz    tone  noise  above       tone  noise  above')
    for a,b in zip(to_mac,to_camera): print(f"{a['hz']:5}"+'    '.join(f"{p['tone']:8.1f}{p['noise']:7.1f}{above(p):7.1f}" for p in (a,b)))
def devices(d):
    s,m=d['speakers'],d['microphone']; percent='volume unknown' if s.get('volume') is None else f"system volume {s['volume']*100:.0f} %"
    if s.get('db') is not None: percent+=f" ({s['db']:.0f} dB)"
    print(f"Mac plays on: {s['name']}, {s['rate']:g} samples a second, {percent}{', MUTED' if s.get('muted') else ''}. Records from: {m['name']}, {m['rate']:g}. Neither is changed")
    print(f"The chosen output is {d['chosen']}, and stays so. Microphone permission: {d['permission']}")
def measure(mac,camera,level,hz):
    """The points of the two ways; no level: noise only"""
    late=time.monotonic()+LIMIT-10
    mac_noise=mac.ask('hear',after=.1,seconds=QUIET,hz=hz); cam_noise,rate,said,dead=of_camera(mac,camera,QUIET,hz)
    print(f"The camera's microphone: {rate:.1f} samples a second, {said['lost']} lost, from {said['lowest']} to {said['highest']}, mean {said['mean']}")
    for who,d in ('Mac',mac_noise['dead']),('camera',dead):
        if d: raise Trouble(f"the {who}'s microphone gives the same value all the time: it does not record"+(', probably for lack of the permission' if who=='Mac' else ''))
    noises=list(zip(hz,mac_noise['levels'],cam_noise))
    if level is None: return [point(f,a) for f,a,_ in noises],[point(f,b) for f,_,b in noises]
    to_mac,to_camera=[],[]
    for f,a,b in noises:
        if time.monotonic()>late: raise Trouble('this takes too long: stopped')
        camera.tone(f,level); end=time.monotonic()+TONE+.1
        to_mac.append(point(f,a,mac.ask('hear',after=.15,seconds=WINDOW,hz=[f])['levels'][0]))
        time.sleep(max(0,end-time.monotonic()))
        mac.tone(f,level); time.sleep(.12)
        got,_,said,_=of_camera(mac,camera,WINDOW,[f]); to_camera.append(point(f,b,got[0]))
        if said['lost']: print(f"{f} Hz: the camera lost {said['lost']} samples")
        time.sleep(max(0,mac.over-time.monotonic()))
    return to_mac,to_camera
def options(a):
    p=argparse.ArgumentParser(description=__doc__,formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument('--level',type=float); p.add_argument('--noise',action='store_true'); p.add_argument('--dry-run',action='store_true')
    p.add_argument('--from',type=int,default=LOWEST,dest='lowest'); p.add_argument('--chart')
    o=p.parse_args(a)
    if o.noise and o.level is not None: p.error('--noise plays nothing, so it takes no --level')
    if not o.noise and not o.dry_run and o.level is None: p.error('--level or --noise. Begin with --noise, then --level -50')
    if o.level is not None and not SOFTEST<=o.level<=CEILING: p.error(f'--level is from {SOFTEST} to {CEILING}')
    if not LOWEST<=o.lowest<=TOP: p.error(f'--from is from {LOWEST} to {TOP}')
    return o
def main(a):
    o=options(a); mac=Mac(); camera=None
    try:
        d=mac.ask('devices'); devices(d); hz=frequencies(o.lowest,min(d['speakers']['rate'],d['microphone']['rate'],47872))
        left=len(range(TOP,o.lowest-1,-STEP))-len(hz)
        if left: print(f'{left} frequencies are left out: too high for the rate of a device, which is not changed')
        if not hz: raise Trouble('no frequency is left')
        if o.dry_run:
            print(f'\nWould listen for {QUIET} s in silence with each microphone.')
            if not o.noise:
                level=-50 if o.level is None else o.level
                print(f'Would then play {len(hz)} tones from each side, {TONE} s each, with fades of 30 ms, some {2*len(hz)*(TONE+.15)+6:.0f} s in all:')
                print(f'  level {level:g} dB: amplitude {10**(level/20):.5f} of 1 on the Mac, {amplitude(level)} of 32767 at step 2 of 10 on the camera')
                print('  '+', '.join(map(str,hz))+' Hz, at each first the camera, then the Mac')
            print('Dry run: nothing was played, recorded or sent.'); return 0
        if d['speakers'].get('muted') and not o.noise: raise Trouble("the Mac's speakers are muted, which this program does not change")
        camera=Camera(usb_link.Link(wait=3))
        rates=mac.ask('start',play=not o.noise)
        print(f"Measured: the microphone gives {rates['microphone']:.1f} samples a second"+('' if o.noise else f", the speakers take {rates['speakers']:.1f}"),flush=True)
        to_mac,to_camera=measure(mac,camera,None if o.noise else o.level,hz)
        table(to_mac,to_camera,o.noise); name='noise' if o.noise else f'level{o.level:g}'
        remarks=['nothing played']*2 if o.noise else [verdict(to_mac),verdict(to_camera)]
        if not o.noise: print(f'\ncamera to Mac  {remarks[0]}\nMac to camera  {remarks[1]}')
        file=os.path.abspath(o.chart or f'{HERE}/build/{name}.png')
        mac.ask('chart',file=file,title='Noise of the two microphones' if o.noise else f'Tones at {o.level:g} dB of full scale, and the noise',
            ways=[{'title':t,'remark':r,'points':p} for t,r,p in zip(("Mac's microphone","Camera's microphone") if o.noise else ('Camera to Mac','Mac to camera'),remarks,(to_mac,to_camera))])
        print('Chart:',file); return 0
    finally:
        try:
            if camera: camera.quiet()
        except (Trouble,OSError,usb_link.Refused): print('the camera does not answer; its tone ends by itself within a second')
        finally: mac.close()
if __name__=='__main__':
    try: sys.exit(main(sys.argv[1:]))
    except (Trouble,usb_link.Refused,RuntimeError,OSError) as e: sys.exit(f'STOPPED: {e}')
    except KeyboardInterrupt: sys.exit('STOPPED')
