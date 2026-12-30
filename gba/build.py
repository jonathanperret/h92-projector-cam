#!/usr/bin/env python3
"""Builds the Game Boy Advance for the H92 projector camera.
    python3 gba/build.py                           makes build/gba.elf in this folder
    python3 gba/build.py --stats                   prints what a picture costs, for tests
    python3 gba/build.py --run --card-file game.gba --screen a.ppm --limit 700M
                                                   and runs it: what follows --run goes to sdk/run.py
Needs what sdk/h92-c/build.py needs. Games go to the card's folder APPS: README.md."""
import glob,os,subprocess,sys
HERE=os.path.dirname(os.path.abspath(__file__)); SDK=os.path.dirname(HERE)+'/sdk'
sys.path.insert(0,SDK+'/h92-c')
import build as c

FLAGS=['-I'+HERE+'/port/include','-I'+HERE+'/port','-I'+HERE+'/engine','-DH92','-DARM_ARCH','-DHAVE_DYNAREC','-fno-strict-aliasing']
# The engine is written in an older C, with ways of its own
ENGINE=['-w','-std=gnu17']
FAST={'video.c':['-O3']}
ASM=['-x','assembler-with-cpp','-Wno-unused-command-line-argument']

def main(a):
    run=None
    if '--run' in a: run=a[a.index('--run')+1:]; a=a[:a.index('--run')]
    stats='--stats' in a; a=[x for x in a if x!='--stats']
    if a: sys.exit(__doc__)
    out=os.path.join(HERE,'build','stats' if stats else '','gba.elf')
    sources=[(p,ENGINE+FAST.get(os.path.basename(p),[])) for p in sorted(glob.glob(HERE+'/engine/*.c'))]
    sources+=[(HERE+'/engine/arm/arm_stub.S',ASM),(HERE+'/engine/bios_data.S',ASM+['-I'+HERE+'/engine'])]
    sources+=[(p,['-Wall','-Wextra','-Wno-unused-parameter','-Wno-sign-compare']) for p in sorted(glob.glob(HERE+'/port/*.c'))]
    if not c.build(sources,out,FLAGS+['-DGBA_STATS=%d'%stats]): return 1
    print(os.path.relpath(out))
    return 0 if run is None else subprocess.call([sys.executable,SDK+'/run.py',out,*run])
if __name__=='__main__': sys.exit(main(sys.argv[1:]))
