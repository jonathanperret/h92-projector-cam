"""Tests sweep.py with a made-up camera and made-up sound; the analysis is the real one. No sound, no recording, no USB.
    python3 tools/sweep/test_sweep.py"""
import array,base64,contextlib,io,math,os,random,struct,sys,tempfile,time
sys.path.insert(0,os.path.dirname(os.path.abspath(__file__)))
import sweep
from h92_tools import usb_link
sweep.TONE,sweep.LIMIT=.05,60
mac=sweep.Mac(); noise=random.Random(1); HZ=sweep.frequencies(15000,48000)
def samples(rate,tones=(),seconds=.3,loud=30):
    """Noise, and tones of (hz, amplitude); a frequency above half the rate is mirrored, as by a converter without a filter"""
    steps=[(2*math.pi*hz/rate,a) for hz,a in tones]
    return array.array('h',[round(noise.gauss(0,loud)+sum(a*math.sin(w*i) for w,a in steps)) for i in range(int(rate*seconds))]).tobytes()
def levels(d,rate,hz): return mac.ask('levels',samples=base64.b64encode(d).decode(),rate=rate,hz=hz)
# Order and choice of the frequencies
assert HZ==list(range(22000,14999,-500)) and sweep.frequencies(18000,48000)[-1]==18000 and sweep.frequencies(15000,44100)[0]==21500
# A tone in noise at each frequency: its level, and nothing at the others. The clocks may differ by 2 Hz
silent=levels(samples(47872.34,seconds=.9),47872.34,HZ)['levels']
assert all(-90<l['band']<-82 and abs(l['band']-l['beside'])<5 for l in silent),silent
for hz in HZ:
    got=levels(samples(47872.34,[(hz+2,104)]),47872.34,HZ)['levels']; points=[sweep.point(*x) for x in zip(HZ,silent,got)]
    for p in points:
        if p['hz']==hz: assert abs(p['tone']+50)<1 and sweep.above(p)>18,p
        else: assert sweep.above(p)<sweep.ENOUGH,(hz,p)
    assert sweep.verdict(points).startswith('PASS: 1 of 15')
# Silence passes nowhere, a dead microphone is told, and so is a sudden wide noise not taken for a tone
again=levels(samples(47872.34),47872.34,HZ); assert not again['dead']
assert sweep.verdict([sweep.point(*x) for x in zip(HZ,silent,again['levels'])]).startswith('FAIL')
assert levels(bytes(20000),48000,[20000])['dead']
bang=levels(samples(47872.34,loud=1000),47872.34,HZ)['levels']; assert sweep.verdict([sweep.point(*x) for x in zip(HZ,silent,bang)]).startswith('FAIL')
# An aliased tone, 23500 Hz at 44100 a second, is at 20600: at none of ours. What is above half the rate is refused, not guessed
low=sweep.frequencies(15000,44100); quiet=levels(samples(44100),44100,low)['levels']; alias=samples(44100,[(23500,1000)])
assert sweep.verdict([sweep.point(*x) for x in zip(low,quiet,levels(alias,44100,low)['levels'])]).startswith('FAIL')
assert abs(levels(alias,44100,[20600])['levels'][0]['band']+30.3)<1
try: levels(alias,44100,[22000])
except sweep.Trouble as e: assert '22000' in str(e)
else: raise AssertionError('above half the rate')
class Link:
    """A camera with the app, or with another"""
    def __init__(s,app=True): s.app,s.out,s.sent,s.heard=app,b'',[],0
    def get(s,request,most):
        assert request==usb_link.PRINTED; time.sleep(.001); s.count=getattr(s,'count',0)+1; r,s.out=s.out,b''
        return r or (b'sweep 1 ready\r\n' if s.app and s.count%5==0 else b'')
    def put(s,request,data):
        assert request==usb_link.TEXT and len(data)<=64; s.sent.append(data.decode().strip()); w=s.sent[-1].split()
        s.out+={'t':b'tone 1 2 3\r\n','q':b'quiet\r\n','r':b'recorded 4096 %s 47872340 0 -90 90 1\r\n'%w[-1].encode()}[w[0]]
        if w[0]=='r': s.n=int(w[1])
    def read(s,at,length): assert at==4096; return samples(47872.34,[(Fake.now,104)] if Fake.now else [],s.n/47872.34+.001)[:length]
class Fake:
    """The Mac without its sound: what would be played is kept"""
    now,made=0,[]
    def __init__(s): s.over=0; s.played=[]; Fake.made.append(s)
    def tone(s,hz,level): Fake.now=hz; s.played.append((hz,level))
    def ask(s,what,**more):
        assert what!='tone'
        if what=='start': return {'microphone':48000,'speakers':48000}
        if what=='devices': return {'speakers':{'name':'S','rate':48000,'volume':.5,'db':-20,'muted':False},'microphone':{'name':'M','rate':48000},'chosen':'other','permission':'granted'}
        if what=='hear': Fake.now=0; return levels(samples(48000),48000,more['hz'])
        return mac.ask(what,**more)
    def close(s): s.closed=True
def run(*a,link=None):
    text=io.StringIO(); sweep.Mac=Fake; Fake.now=0; usb_link.Link=lambda wait:link
    with contextlib.redirect_stdout(text): sweep.main(a)
    assert Fake.made[-1].closed; return text.getvalue(),Fake.made[-1].played
with tempfile.TemporaryDirectory() as t:
    # A whole run: one level, downwards; only the way in which the tones come is a PASS
    link=Link(); text,played=run('--level','-50','--from','20000','--chart',t+'/a.png',link=link); hz=[22000,21500,21000,20500,20000]
    assert played==[(f,-50) for f in hz] and [s for s in link.sent if s[0]=='t']==[f't {f} 104 50' for f in hz] and link.sent[-1]=='q'
    assert 'camera to Mac  FAIL' in text and 'Mac to camera  PASS: 5 of 5' in text,text
    assert open(t+'/a.png','rb').read(4)==b'\x89PNG' and os.listdir(t)==['a.png']
    link=Link(); text,played=run('--noise','--chart',t+'/b.png',link=link); assert not played and not any(s[0]=='t' for s in link.sent)
    text,played=run('--dry-run'); assert not played and 'nothing was played' in text
# Another app: nothing is sent
link=Link(False); real,time_=time.monotonic,[0]
def fast(): time_[0]+=.1; return time_[0]
sweep.time=type('T',(),{'monotonic':staticmethod(fast),'sleep':staticmethod(lambda s:None)})
try: run('--level','-50',link=link)
except sweep.Trouble as e: assert 'nothing was sent' in str(e) and not link.sent
else: raise AssertionError('another app')
sweep.time=time
# An error in the middle: silence is asked for
link=Link(); link.read=lambda *a:1/0
try: run('--level','-50',link=link)
except ZeroDivisionError: assert link.sent[-1]=='q'
# Levels that are refused
for a in ['--level','-29'],['--level','0'],[],['--noise','--level','-50'],['--level','-50','--from','14000']:
    with contextlib.redirect_stderr(io.StringIO()):
        try: sweep.options(a)
        except SystemExit: continue
    raise AssertionError(a)
try: mac.ask('tone',at=20000,level=-29,seconds=.1)
except sweep.Trouble as e: assert 'refused' in str(e)
else: raise AssertionError('too loud')
mac.close(); print('PASS')
