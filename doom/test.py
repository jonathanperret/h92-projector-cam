#!/usr/bin/env python3
"""Plays DOOM in the emulator and looks at what comes out.
    python3 doom/test.py doom1.wad [folder]        the buttons, one after the other, and a door; four minutes
    python3 doom/test.py doom1.wad [folder] --tour  the game plays all nine maps by itself; ten minutes
With --wide, the build with 320 columns.
Pictures (PPM) and texts go to the folder, build/test if none is given."""
import os,re,subprocess,sys
HERE=os.path.dirname(os.path.abspath(__file__)); TOP=os.path.dirname(HERE)
S=72_000_000                # instructions in a second of the camera's time
PROJECTOR,RIGHT,LEFT,OK,SHUTTER,POWER=2,8,7,1,12,9
START=[(.6,OK,.1),(3,OK,.1),(3.6,OK,.1),(4.2,OK,.1)]    # the start screen, the title, New Game, the skill: in E1M1 at 7.5 s

WIDE=['--wide']*('--wide' in sys.argv)

def run(build,name,seconds,presses,wad,folder):
    out='%s/%s'%(folder,name); build+='-wide'*bool(WIDE)
    a=[TOP+'/emulator/target/release/h92emu','--app','%s/build/%s/doom.elf'%(HERE,build),'--power','0','--log','off','--summary','off',
       '--card-file',wad,'--limit',str(int(seconds*S)),'--screen',out+'.ppm','--projection',out+'-projected.ppm']
    for at,button,time in presses: a+=['--press','%d:%d:%d'%(at*S,button,time*S)]
    r=subprocess.run(a,capture_output=True,text=True); said=r.stdout.replace('\r','')
    open(out+'.txt','w').write(said+r.stderr)
    assert 'instruction limit' in r.stderr,'%s stopped: see %s.txt'%(name,out)
    return said

def state(said):
    """The last line about the player: map, x, y, angle, health, weapon, bullets; and what follows."""
    m=re.findall(r'^map (\d+), at (-?\d+) (-?\d+), facing (\d+), health (-?\d+), weapon (\d+), bullets (\d+)(.*)$',said,re.M)[-1]
    return [int(x) for x in m[:7]],m[7]

def buttons(wad,folder):
    go=lambda name,seconds,*p:state(run('stats',name,7.5+seconds,START+[(7.5+a,k,t) for a,k,t in p],wad,folder))
    (_,x0,y0,a0,_,w0,b0),_=go('level',1.5)
    dist=lambda s:((s[1]-x0)**2+(s[2]-y0)**2)**.5
    held,_=go('forward',2.5,(0,PROJECTOR,.6)); far=dist(held)
    assert far>100,'forward: %d'%far
    tapped,_=go('goes_on',2.5,(0,PROJECTOR,.1),(1,LEFT,.1)); assert dist(tapped)>far/2,'a tap: %d'%dist(tapped)
    turned,_=go('turned',2.5,(0,SHUTTER,.4)); assert 10<(turned[3]-a0)%360<180 and dist(turned)<5,'left: %d'%turned[3]
    both,_=go('turned_going',2.5,(0,PROJECTOR,.1),(.4,RIGHT,.3)); assert 10<(a0-both[3])%360<180 and dist(both)>100,'both'
    # Two buttons at once
    held,_=go('held_turning',2.5,(0,PROJECTOR,.8),(.4,RIGHT,.3)); assert 10<(a0-held[3])%360<180 and dist(held)>100,'forward and right held: %s'%held
    left,_=go('held_turning_left',2.5,(0,PROJECTOR,.8),(.4,SHUTTER,.3)); assert 10<(left[3]-a0)%360<180 and dist(left)>100,'forward and left held: %s'%left
    # Together they switch the projector, and nothing else happens
    for name,a,b in ('lamp_1',PROJECTOR,POWER),('lamp_2',POWER,PROJECTOR):
        lit=folder+'/'+name+'-projected.ppm'
        if os.path.exists(lit): os.remove(lit)
        same,after=go(name,2.5,(0,a,.2),(.05,b,.2)); assert dist(same)<60 and same[5]==w0 and not after,'%s: %s%s'%(name,same,after)
        assert open(lit,'rb').read()==open(folder+'/'+name+'.ppm','rb').read(),'the projector shows something else'
    fired,_=go('turn_firing',2.5,(0,SHUTTER,.5),(.2,OK,.1)); assert 10<(fired[3]-a0)%360<180 and fired[6]==b0-1,'left and fire: %s'%fired
    shot,_=go('shot',2.5,(0,OK,.1)); assert shot[6]==b0-1,'fire: %d'%shot[6]
    other,_=go('weapon',3.5,(0,POWER,.1)); assert other[5]!=w0,'weapon'
    _,after=go('menu',2.5,(0,POWER,.8)); assert ', menu' in after,'menu'
    _,after=go('map',4.5,(0,POWER,.8),(1.2,LEFT,.1),(1.5,LEFT,.1),(1.8,LEFT,.1),(2.1,LEFT,.1),(2.4,OK,.1)); assert after==', map','map'
    said=run('stats','saved',7.5+4,START+[(7.5+a,k,.1 if k!=POWER else .8) for a,k in ((0,POWER),(1.2,PROJECTOR),(1.5,PROJECTOR),(1.8,OK),(2.2,OK))],wad,folder)
    assert 'APPS/doom.sav: written' in said,'save'
    said=run('stats','no_wad',2,[],HERE+'/LICENSE',folder); assert "Copy doom1.wad to the card's folder APPS" in said,'no WAD'

DOOR='1490,-2496,0'          # in E1M1, 46 units before a door that begins at x=1536 and ends at 1552
def door(wad,folder):
    go=lambda name,seconds,*p:state(run('at-stats',name,7.5+seconds,START+[(7.5+a,k,t) for a,k,t in p],wad,folder))[0]
    walk=(2,PROJECTOR,.6)
    before=go('door',1.5); assert before[1:4]==[1490,-2496,0],'place: %s'%before
    closed=go('door_closed',4,walk); assert closed[1]<1536,'through a closed door: %d'%closed[1]
    opened=go('door_opened',4,(0,OK,.1),walk); assert opened[1]>1552,'OK opens no door: %d'%opened[1]
    assert opened[6]==before[6],'a shot at a door: %d'%opened[6]
    other=go('door_weapon',4,(0,POWER,.1),walk); assert other[1]<1536 and other[5]!=before[5],'Power opens a door, or changes no weapon: %s'%other
    shot=go('door_shot',4,(0,OK,.1),(2,OK,.1)); assert shot[6]==before[6]-1,'no shot through an open door: %d'%shot[6]

def tour(wad,folder):
    said=run('tour','tour',150,[],wad,folder)
    maps=re.findall(r'TOUR: state 0 map (\d+)',said); rate=[int(n)*1000/int(ms) for n,ms in re.findall(r'(\d+) pictures in (\d+) ms',said)]
    assert set(maps)-{'0'}==set('123456789') and 'the end' in said,'maps: %s'%maps
    draw=[(int(u),int(w)) for u,w in re.findall(r'drawing one: (\d+) us, at most (\d+)',said)]
    print('pictures a second: %.1f, at least %.1f; drawing one: %.1f ms, at most %.1f'%(sum(rate)/len(rate),min(rate),sum(d for d,_ in draw)/len(draw)/1000,max(w for _,w in draw)/1000))

def main(a):
    long='--tour' in a; a=[os.path.abspath(x) for x in a if x not in ('--tour','--wide')]
    if not a: sys.exit(__doc__)
    folder=a[1] if len(a)>1 else HERE+'/build/test'+'-wide'*bool(WIDE); os.makedirs(folder,exist_ok=True)
    env={k:v for k,v in os.environ.items() if not k.startswith(('CARGO','RUSTUP_TOOLCHAIN'))}
    subprocess.run(['cargo','build','--release','--quiet'],cwd=TOP+'/emulator',env=env,check=True)
    build=lambda *o:subprocess.run([sys.executable,HERE+'/build.py',*o,*WIDE],check=True)
    if long: build('--tour','8'); tour(a[0],folder)
    else: build('--stats'); buttons(a[0],folder); build('--stats','--at',DOOR); door(a[0],folder)
    print('all is well')
if __name__=='__main__': main(sys.argv[1:])
