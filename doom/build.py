#!/usr/bin/env python3
"""Builds DOOM for the H92 projector camera.
    python3 doom/build.py                          makes build/doom.elf in this folder
    python3 doom/build.py --mute                   with a loudspeaker that stays silent: build/mute/doom.elf
    python3 doom/build.py --stats                  prints pictures a second
    python3 doom/build.py --tour 8                 plays by itself, 8 seconds in each map, for tests
    python3 doom/build.py --wide                   draws walls and things in 320 columns, not 160: finer and slower
    python3 doom/build.py --at 1490,-2496,0        starts each map at that place, facing that angle, for tests
    python3 doom/build.py --run --card-file doom1.wad --screen a.ppm --limit 700M
                                                   and runs it: what follows --run goes to sdk/run.py
Needs what sdk/h92-c/build.py needs. The game's data, doom1.wad, is not in it, and goes to the card's folder APPS: README.md."""
import glob,os,subprocess,sys
HERE=os.path.dirname(os.path.abspath(__file__)); SDK=os.path.dirname(HERE)+'/sdk'
sys.path.insert(0,SDK+'/h92-c')
import build as c

ZONE=512*1024
FLAGS=['-I'+HERE+'/engine/include','-I'+HERE+'/port','-DDOOM_ZONE=%d'%ZONE,'-DPORTAL_DEPTH=3','-fno-strict-aliasing']
# The engine is old code with ways of its own
ENGINE=['-w','-include',HERE+'/port/compat.h']
HOT=['-O3']

def main(a):
    run=None
    if '--run' in a: run=a[a.index('--run')+1:]; a=a[:a.index('--run')]
    mute,stats,wide,tour,at='--mute' in a,'--stats' in a,'--wide' in a,0,None
    a=[x for x in a if x not in ('--mute','--stats','--wide')]
    if '--tour' in a: i=a.index('--tour'); tour=int(a[i+1]); del a[i:i+2]
    if '--at' in a: i=a.index('--at'); at=','.join(str(int(x)) for x in a[i+1].split(',')); del a[i:i+2]
    if a: sys.exit(__doc__)
    name='-'.join(['tour']*bool(tour)+['at']*bool(at)+['stats']*stats+['wide']*wide+['mute']*mute)
    out=os.path.join(HERE,'build',name,'doom.elf')
    flags=FLAGS+['-DDOOM_TOUR=%d'%tour,'-DDOOM_STATS=%d'%(stats or tour>0),'-DDOOM_WIDE=%d'%wide]+['-DDOOM_AT=%s'%at]*bool(at)
    sources=[(p,ENGINE+(HOT if 'hotpath' in p else [])+(['-Dmain=doom_main'] if p.endswith('i_main.c') else [])) for p in sorted(glob.glob(HERE+'/engine/source/*.c'))]
    sources+=[(p,['-Wall','-Wextra','-Wno-unused-parameter','-Wno-sign-compare']) for p in sorted(glob.glob(HERE+'/port/*.c'))]
    if not c.build(sources,out,flags,['mute'] if mute else ()): return 1
    print(os.path.relpath(out),'%d KiB'%(size(out)//1024))
    return 0 if run is None else subprocess.call([sys.executable,SDK+'/run.py',out,*run])

def size(elf):
    """Bytes of the image: what is copied to the camera."""
    d=open(elf,'rb').read(); u=lambda at,n:int.from_bytes(d[at:at+n],'little')
    return max(u(h+8,4)+u(h+16,4) for h in range(u(0x1c,4),u(0x1c,4)+32*u(0x2c,2),32) if u(h,4)==1)
if __name__=='__main__': sys.exit(main(sys.argv[1:]))
