"""Tests of the bench, without sound, recording or camera:  $PY tools/modem/test_modem.py"""
import contextlib,io,json,os,struct,subprocess,sys,tempfile,threading,zlib
sys.path.insert(0,os.path.dirname(os.path.abspath(__file__)))
import numpy as np,modem,dsp,data
T=tempfile.TemporaryDirectory(); PLAY=modem.program(); modem.BUILD=T.name; modem.STATE=T.name+'/state.json'; modem.program=lambda:PLAY
WIDE,LOUD=dsp.Band(17000,22000),dsp.Band(18000,21500)
# The player: mute and a lower volume stop it, before, during and after the sound; so does a higher one that breaks the limit
def player(start,change=None,after=.3,limit=-37,level=.001,record=()):
    f=T.name+'/volume'; open(f,'w').write(start); p=subprocess.Popen([PLAY,str(limit),'0','both','.3',*record],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE,env=os.environ|{'H92_FAKE_VOLUME':f})
    if change: threading.Timer(after,lambda:open(f,'w').write(change)).start()
    e=p.communicate(struct.pack('<9600f',*[level]*9600))[1]; return p.returncode,json.loads(e.splitlines()[-1]).get('error','')
assert player('0 0')==(0,'')
for a in ['0 1'],['-3 0'],['0 0','0 1'],['0 0','-1 0'],['0 0','0 1',.8]: assert player(*a)[0]==3 and 'EMERGENCY' in player(*a)[1],a
assert player('0 0',limit=-61)[0]==1 and player('0 0',limit=0,level=.05)[0]==1       # without --record the camera's ceiling holds, whatever is asked
assert player('0 0',limit=0,level=.9,record=['--record'])[0]==0
# What may sound
s=dsp.Sounding(WIDE,-57); quiet=s.x; no=lambda level,camera=False,clean=None,band=WIDE,x=quiet,volume=0.:modem.objection(x,level,volume,band,camera,clean)
assert not no(-57) and not no(-57,True) and not no(-37,True) and 'refused' in no(-36,True) and 'refused' in no(-29,True,volume=-20.)
assert 'step' in no(-47) and not no(-47,clean=-57) and 'step' in no(-36.9,clean=-47) and '18 to 21.5' in no(-30,clean=-37) and not no(-30,clean=-37,band=LOUD) and 'refused' in no(1,clean=0,band=LOUD)
assert 's of sound' in no(-30,clean=-37,band=LOUD,x=np.tile(quiet,2)) and 'below 16' in no(-57,x=np.r_[quiet,np.ones(100)*.001,np.zeros(100)]) and '17 and 22' in no(-57,band=dsp.Band(16000,20000))
assert modem.cleanest({'clean':{repr(WIDE):-47.,repr(LOUD):-37.}},LOUD)==-37 and modem.cleanest({'clean':{repr(LOUD):-37.}},WIDE) is None
# The sounding finds what the simulation has put in
for spread,ppm in (.001,40),(.005,-150),(.02,80):
    r=s.receive(dsp.simulate(s.x,47872.34,spread=spread,ppm=ppm,bonus=20),47872.34); true=dsp.simulate.true(WIDE,10**(-57/20))
    assert abs(r['ppm']-ppm)<1 and .7<r['rms_ms']/spread/1000<1.4 and abs(r['capacity']/true['capacity']-1)<.05 and all(abs(a-b)<.6 for a,b in r['steps']),(spread,r['ppm'],r['rms_ms'],r['capacity'],true)
s=dsp.Sounding(WIDE,-57,(4.4,.8,.8)); r=s.receive(dsp.simulate(s.x,47872.34,ppm=40),47872.34); true=dsp.simulate.true(WIDE,10**(-57/20)); assert abs(r['ppm']-40)<2 and abs(r['capacity']/true['capacity']-1)<.15
# Distortion is seen, and products below 16 kHz are too, in a room that is not quiet
r=s.receive(dsp.simulate(s.x,48000,bonus=30,clip=.0007),48000); assert r['distortion_db']>-25
g=np.random.default_rng(1); room=g.normal(size=len(s.x))*1e-4; sound=(s.x!=0)*g.normal(size=len(s.x))*2e-4; w=[(.05,.55)],[(1.1,4.)]
assert dsp.audible(room,48000,*w)['worst_db']<3<dsp.audible(room+sound,48000,*w)['worst_db']
# The code, and a ladder
b=g.integers(0,2,(3,200))
for rate in data._PUNCTURE: assert (data.decode(1-2.*np.array([data.encode(q,rate) for q in b]),200,rate)==b).all()
l=data.Ladder(WIDE,-57,[data.Burst(str(k),WIDE,*k,seed=i) for i,k in enumerate([('mfsk',3,30,6,'1/2',.8,3),('dpsk',1,40,8,'1/2',.4,5),('dpsk',3,40,8,'3/4',.4,8),('qam',4,40,8,'1/2',.5,9)])]); assert dsp.leak(l.x)<-60
r=l.receive(dsp.simulate(l.x,47872.34,ppm=-90,spread=.002,bonus=45),47872.34); assert abs(r['ppm']+90)<5 and not sum(b['failed'] for b in r['bursts']),r
print('PASS')
