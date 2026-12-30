"""A white bar moves up and down the screen, sent in three ways: at each refresh of the panel, without waiting for it, and 3 ms late on purpose.
Is it broken anywhere? Three rounds of 8 s in an order that is not told: it goes to run/tearing.json. Small squares at the bottom left give the
number of the round. Disk mode, patched firmware, broker running, and the camera's turn taken. Only from RAM; no flash write.
    python3 tools/tear.py [ROUND ...]     all three rounds, or the ones named again, in the same order as last time
    python3 tools/tear.py --projector     in step with the projector's panel, with the screen's, and 3 ms after the projector's"""
import json,os,random,sys,time
ROOT=os.path.dirname(os.path.dirname(os.path.abspath(__file__))); sys.path.insert(0,ROOT+'/tools')
import run_ram; from examples import ask,UNIT; from gpmem import Cam
WAYS={'refresh':2,'free':3,'late':2|1688<<8,'projector':5,'projector late':5|1688<<8}      # 1688 units of 256 cycles: 3 ms
WHY={2:'time ran out',0x11:'the display is not as expected',0x12:'timer D or the CPU clock is not as expected',0x13:'interrupts are off, or the camera has just started',0x14:"the stock firmware's picture is on its way"}
def go(c,arg):
    for _ in range(5):
        r=ask(c,arg)
        if r[0]!=0x14: break
        time.sleep(.05)
    assert r[0]==1,WHY.get(r[0],hex(r[0])); return r
def show(html):
    p=ROOT+'/run/camera-detail.html'
    if html: open(p+'.new','w').write(f'<p style="font-size:1.6em;font-weight:700">{html}</p>'); os.replace(p+'.new',p)
    elif os.path.exists(p): os.remove(p)
def play(c,way,n,seconds=8):
    go(c,1|n<<8); t=time.time(); got=[]
    while time.time()-t<seconds: got.append(go(c,WAYS[way]))
    return dict(way=way,pictures=sum(r[1] for r in got),late=sum(r[2] for r in got),draw_ms=max(r[3] for r in got)*UNIT*1e3,rate=sum(r[1]-1 for r in got)/(sum(r[4] for r in got)*UNIT))
if __name__=='__main__':
    log=ROOT+'/run/tearing.json'; ways=['projector','refresh','projector late'] if '--projector' in sys.argv else ['refresh','free','late']; again=[int(a) for a in sys.argv[1:] if a!='--projector']
    if again: order=json.load(open(log))['order']
    else: order=random.sample(ways,3)
    c=Cam()
    assert any(a<=0x6f0000 and b>=0x7ff000 for a,b in run_ram.gaps(c)),'the memory from 0x700000 on is not free'
    try:
        with run_ram.loaded(c,'examples/tear.bin'):
            out=[]
            try:
                for n in again or (1,2,3):
                    show(f'Watch the white bar. Round {n} of 3: is it straight, or broken?'); out.append(play(c,order[n-1],n)); print(f'round {n} shown',flush=True)
                    show(f'Round {n} of 3 is over.'); time.sleep(2)
            finally: json.dump(dict(order=order,rounds=out),open(log,'w'),indent=1); go(c,4)
    finally: show(''); c.c.close()
