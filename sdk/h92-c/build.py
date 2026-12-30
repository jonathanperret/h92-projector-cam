#!/usr/bin/env python3
"""Builds an app written in C: an ELF file like that of an app in Rust.
    python3 h92-c/build.py hello.c more.c                 makes hello.elf in ../target/c/hello
    python3 h92-c/build.py hello.c -o a.elf               makes a.elf
    python3 h92-c/build.py hello.c --run                  and runs it in the emulator
    python3 h92-c/build.py hello.c --run --screen a.ppm   what follows --run goes to ../run.py: --camera, h92emu's options
    python3 h92-c/build.py hello.c --mute                 with a loudspeaker that stays silent, whatever the app does
Other options that begin with - go to clang: -O3 -DNAME=1 -Iinclude.
Needs clang (any that knows ARM: on a Mac the one of Xcode's command line tools) and rustup."""
import concurrent.futures,os,shlex,subprocess,sys
HERE=os.path.dirname(os.path.abspath(__file__)); SDK=os.path.dirname(HERE)
CLANG=os.environ.get('CLANG','clang')
FLAGS=['--target=armv4t-none-eabi','-mcpu=arm7tdmi','-std=gnu23','-O2','-g','-ffunction-sections','-fdata-sections',
       '-nostdlibinc','-I'+HERE+'/include']
WARNINGS=['-Wall','-Wextra']
# What a cargo around this one has set is not for the SDK, which has its own toolchain
ENV={k:v for k,v in os.environ.items() if not k.startswith(('CARGO','RUSTUP_TOOLCHAIN')) and k!='RUSTC'}

def library(features=()):
    """Builds the library; its path. Each set of features has a folder of its own."""
    target=SDK+'/target'+''.join('/'+f for f in features)
    subprocess.run(['cargo','build','--release','--quiet','-p','h92-c']+['--features='+f for f in features]+['--target-dir',target],cwd=SDK,env=ENV,check=True)
    return target+'/armv4t-none-eabi/release/libh92_c.a'

def linker():
    """The linker that comes with the Rust toolchain."""
    ask=lambda *a:subprocess.run(['rustc',*a],cwd=SDK,env=ENV,check=True,capture_output=True,text=True).stdout
    host=next(l.split()[1] for l in ask('-vV').splitlines() if l.startswith('host:'))
    return ask('--print','sysroot').strip()+'/lib/rustlib/'+host+'/bin/rust-lld'

def compile(source,obj,flags):
    """Compiles one file, unless its object is newer than all that it is made of."""
    command=[CLANG,*FLAGS,*flags,'-MMD','-MF',obj+'.d','-c',source,'-o',obj]; said=shlex.join(command)
    try:
        needs=shlex.split(open(obj+'.d').read().replace('\\\n',' ').split(':',1)[1])
        if open(obj+'.cmd').read()==said and all(os.path.getmtime(n)<os.path.getmtime(obj) for n in needs): return True
    except OSError: pass
    if subprocess.run(command).returncode: return False
    open(obj+'.cmd','w').write(said); return True

def build(sources,out,flags=(),features=(),work=None):
    """`sources` are paths, or pairs of a path and flags for it alone. False if something did not compile or link."""
    work=work or os.path.dirname(out)
    for d in (work,os.path.dirname(out)): os.makedirs(d,exist_ok=True)
    pairs=[(s,()) if isinstance(s,str) else s for s in sources]
    objects=[work+'/'+os.path.basename(s)+'.o' for s,_ in pairs]
    if len(set(objects))<len(objects): sys.exit('build.py: two source files have the same name')
    lib=library(features)
    with concurrent.futures.ThreadPoolExecutor(os.cpu_count()) as pool:
        if not all(list(pool.map(lambda j:compile(j[0][0],j[1],[*flags,*j[0][1]]),zip(pairs,objects)))): return False
    return not subprocess.run([linker(),'-flavor','gnu','--gc-sections','-T',SDK+'/h92/link.x','-Map',work+'/app.map','-o',out,*objects,lib]).returncode

def main(a):
    if not a or a[0] in ('-h','--help'): sys.exit(__doc__)
    run=None
    if '--run' in a: run=a[a.index('--run')+1:]; a=a[:a.index('--run')]
    mute='--mute' in a; a=[x for x in a if x!='--mute']
    out=None
    if '-o' in a: i=a.index('-o'); out=os.path.abspath(a[i+1]); del a[i:i+2]
    sources=[os.path.abspath(x) for x in a if not x.startswith('-')]; flags=[x for x in a if x.startswith('-')]
    if not sources: sys.exit('build.py: no source file')
    name=os.path.splitext(os.path.basename(sources[0]))[0]; work=SDK+'/target/c/'+name+('-mute' if mute else ''); out=out or work+'/'+name+'.elf'
    if not build(sources,out,WARNINGS+flags,['mute'] if mute else (),work): return 1
    print(os.path.relpath(out))
    return 0 if run is None else subprocess.call([sys.executable,SDK+'/run.py',out,*run])
if __name__=='__main__': sys.exit(main(sys.argv[1:]))
