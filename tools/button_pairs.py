"""What does the ADC read when two of the five buttons are held together? Shows each pair on the queue's page, waits for it to be held twice,
and prints the values. Disk mode, patched firmware, broker running, and the camera's turn taken. Only from RAM; no flash write.
    python3 tools/button_pairs.py            the ten pairs; 12 minutes at most
    python3 tools/button_pairs.py --test     without the camera: a made-up one
Every sample goes to run/button-pairs.json."""
import itertools,json,os,signal,sys,time
ROOT=os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
BUTTONS={'screen':(1781,'⏏','top left'),'left':(2473,'◀','middle left'),'shutter':(3701,'▣','top right'),'right':(2126,'▶','middle right'),'check':(2938,'✓','bottom right')}
GRID=(('screen','shutter'),('left','right'),('power','check'))
PRESSED=600; LIMIT=720; STEADY=.7; GAP=16; N=9     # each value is the median of N readings, as one varies by 20; no button gives 435 to 530
def plateau(s,gap=GAP):
    """The longest time that the value stayed within gap: (seconds, median)"""
    best=(0,0); i=0
    for j in range(len(s)):
        while max(v for _,v in s[i:j+1])-min(v for _,v in s[i:j+1])>gap: i+=1
        d=s[j][0]-s[i][0]
        if d>best[0]: v=sorted(v for _,v in s[i:j+1]); best=(d,v[len(v)//2])
    return best
def draw(pair,n,done,say,live=''):
    cell=lambda k:'<td style="width:9em;padding:.5em;text-align:center;border:2px solid currentColor;border-radius:8px;'+('background:#1a7f37;color:#fff;font-weight:700' if k in pair else 'opacity:.4')+'">'+({'power':'⏻'}.get(k) or BUTTONS[k][1])+'<br>'+{'power':'power: leave it'}.get(k,k if k not in BUTTONS else BUTTONS[k][2])+'</td>'
    rows=''.join(f'<tr>{cell(a)}<td style="width:5em;text-align:center;opacity:.4">screen</td>{cell(b)}</tr>' for a,b in GRID)
    return f'<p style="font-size:1.6em;font-weight:700">{say}</p><p>Pair {n} of 10, {done} of 2 presses done. The camera is seen from behind.</p><p>{live}</p><table style="border-spacing:6px">{rows}</table>'
def show(html):
    p=ROOT+'/run/camera-detail.html'
    if html is None:
        if os.path.exists(p): os.remove(p)
        return
    open(p+'.new','w').write(html); os.replace(p+'.new',p)
def record(read,now=time.monotonic):
    out=[]; start=now(); last=None; at=-9; note=''; stop=[]
    signal.signal(signal.SIGINT,lambda *a:stop.append(1))      # never in the middle of a USB exchange
    def say(v,*a):
        nonlocal last,at
        if a!=last or now()-at>.5: show(draw(*a,f'Reading now: {v}. {note}')); last=a; at=now()
    for n,pair in enumerate(itertools.combinations(BUTTONS,2),1):
        got=[]; done=0
        while len(got)<2 or abs(got[-1][1]-got[-2][1])>GAP:
            s=[]; idle=None; told=False; done=min(len(got),1)
            while True:
                t=now(); v=sorted(read() for _ in range(N))[N//2]
                if t-start>LIMIT or stop: print('time is up' if not stop else 'stopped'); return out
                if v>PRESSED: s.append((round(t-start,4),v)); idle=None
                elif s:
                    idle=idle or t
                    if t-idle>.15: break
                if not told and s and s[-1][0]-s[0][0]>STEADY:
                    w=[v for t,v in s if t>s[-1][0]-STEADY]; told=max(w)-min(w)<=GAP
                say(v,pair,n,done,'Release' if told else 'Hold both green buttons')
            d,v=plateau(s); log=f'{pair[0]} + {pair[1]}: {v}, steady for {d:.2f} s of {s[-1][0]-s[0][0]:.2f}, {min(v for _,v in s)} to {max(v for _,v in s)}'
            if d>=.4: got.append((d,v,s)); note=f'Last press: {v}, good.'
            else: note='Last press: too short or not steady, please do it again.'; log+=' REJECTED'
            print(log,flush=True)
        out.append(dict(pair=pair,value=got[-1][1],presses=[dict(value=v,steady=d,samples=s) for d,v,s in got]))
        json.dump(out,open(ROOT+'/run/button-pairs.json','w'))
    return out
def table(out):
    print(); used=[(v,k) for k,(v,_,_) in BUTTONS.items()]+[(o['value'],' + '.join(o['pair'])) for o in out]
    for v,k in sorted(used): print(v,k)
    for (a,x),(b,y) in itertools.pairwise(sorted(used)):
        if b-a<=15: print(f'NOT TOLD APART: {x} ({a}) and {y} ({b})')
if __name__=='__main__':
    if sys.argv[1:]==['--test']:
        t=[0.]; pairs=list(itertools.combinations(BUTTONS,2))
        def read():
            t[0]+=.002; n,x=divmod(t[0],3); a,b=pairs[min(int(n)//2,9)]
            return 512 if x<1 else BUTTONS[a][0] if x<1.1 else (BUTTONS[a][0]+BUTTONS[b][0])//2+int(t[0]*500)%17-8
        show_=show; show=lambda h:None; out=record(read,lambda:t[0]); os.remove(ROOT+'/run/button-pairs.json')
        assert [abs(o['value']-(BUTTONS[o['pair'][0]][0]+BUTTONS[o['pair'][1]][0])//2)<8 for o in out]==[True]*10; table(out); sys.exit('test passed')
    if sys.argv[1:]: sys.exit(__doc__)
    sys.path.insert(0,ROOT+'/tools'); import run_ram; from examples import ask; from gpmem import Cam
    c=Cam()
    try:
        with run_ram.loaded(c,'examples/adc.bin'):
            def read():
                r=ask(c); assert r[0]==1,r; return r[1]
            t=time.monotonic(); v=[read() for _ in range(50)]; print(f'{50/(time.monotonic()-t):.0f} readings a second; no button: {min(v)} to {max(v)}',flush=True)
            assert max(v)<PRESSED,'a button is held already'
            out=record(read)
        table(out)
    finally: show(None); c.c.close()
