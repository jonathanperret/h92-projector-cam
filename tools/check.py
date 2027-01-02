#!/usr/bin/env python3
"""The short check before a push, of the commits that origin/main does not have: under a minute once the builds are warm.
    python3 tools/check.py
- No added line and no commit message holds a private detail, and no photo a GPS position.
- rustfmt, and the essential tests of what the commits change: nothing for documentation alone.
It does not push. All tests run on GitHub after a push: ../.github/workflows/tests.yml."""
import concurrent.futures,os,re,struct,subprocess,sys,time
TOP=os.path.dirname(os.path.dirname(os.path.abspath(__file__))); NEW='origin/main..HEAD'
PHOTOS=('.jpg','.jpeg','.png','.heic','.webp','.tif','.tiff')
PRIVATE=[r'/(Users|home)/\w',r'\b(10\.\d+|192\.168|172\.(1[6-9]|2\d|3[01]))\.\d+\.\d+\b',r'\b[\w.%+-]+@[\w-]+(\.[\w-]+)*\.[a-z]{2,}\b',
    r'BEGIN [A-Z ]*PRIVATE KEY',r'\b(AKIA[A-Z0-9]{12}|gh[a-z]_\w{20}|github_pat_\w|sk-[\w-]{20}|xox[a-z]-)']

def git(*a): return subprocess.run(['git',*a],cwd=TOP,check=True,capture_output=True).stdout
def text(*a): return git(*a).decode('utf-8','replace')
def setting(name): return subprocess.run(['git','config',name],cwd=TOP,capture_output=True,text=True).stdout.strip()

def people():
    """Names and mail domains, from git's settings and the authors of origin/main: they are not written here. In a cloud session
    the settings are those of a program, whose address noreply@... is nobody's, and only the history has the owner."""
    who={(setting('user.name'),setting('user.email'))}|{tuple(l.split('\t')) for l in text('log','--format=%an%x09%ae','origin/main').splitlines()}
    who={(n,m) for n,m in who if not m.startswith('noreply@')}
    return {n for n,_ in who if n},{d for _,m in who if (d:=m.rpartition('@')[2]) and d!='users.noreply.github.com'}

def private():
    names,domains=people()
    # The public addresses of the repository and of its page may hold them, and so may a copyright notice
    owner=re.search(r'([^/:]+)/[^/]+$',setting('remote.origin.url')); public=[r'\bnoreply@[\w.-]+',r'\bgit@github\.com',r'Copyright \(c\) \d{4}.*']
    if owner: public.append(r'github\.com/'+re.escape(owner[1])+r'\b')
    public+=[r'\bcode\.'+re.escape(d)+'/' for d in domains]
    public.append(r'/home/me\b')      # nobody's: a placeholder in a test of the emulator
    public.append(r'\bz@np\.exp\(')      # no address: a matrix product in tools/modem/frame.py
    look=re.compile('|'.join(PRIVATE+[r'\b'+re.escape(x)+r'\b' for x in names|domains]),re.I); public=re.compile('|'.join(public),re.I)
    # --cc: of a merge, what neither side has
    lines=[l for l in text('log','--format=','-p','--cc',NEW).split('\n') if re.match(r' *\+',l)]+text('log','--format=%B',NEW).split('\n')
    return ['private detail: '+l[:200] for l in lines if look.search(public.sub('',l))]

def position(d):
    """Whether a picture has a GPS position, in whatever kind of file: in Exif, a small TIFF file inside, or in XMP."""
    if b'GPSLatitude' in d: return True
    for m in re.finditer(rb'II\*\0|MM\0\*',d):
        t=d[m.start():]; e='<>'[t[0]==0x4d]
        try:
            at,=struct.unpack_from(e+'I',t,4); n,=struct.unpack_from(e+'H',t,at)
            for i in range(n):
                tag,_,_,gps=struct.unpack_from(e+'2H2I',t,at+2+12*i)
                if tag==0x8825 and struct.unpack_from(e+'H',t,gps)[0]: return True
        except struct.error: pass
    return False

def photos():
    found=[l.partition(' ')[::2] for l in text('rev-list','--objects',NEW).splitlines()]
    return ['GPS position: '+p for h,p in found if p.lower().endswith(PHOTOS) and position(git('cat-file','blob',h))]

def command(folder,*a):
    env=os.environ|{'CARGO_BUILD_JOBS':'3','RUST_TEST_THREADS':'3'}
    p=subprocess.run(a,cwd=os.path.join(TOP,folder),env=env,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,text=True)
    return p.stdout.split('\n') if p.returncode else []

def jobs(files):
    """What to run for these files: a name, and a function that gives the lines about what is wrong."""
    changed=lambda *start:any(f.startswith(start) and not f.endswith('.md') for f in files)
    run=lambda folder,*a:(' '.join(a).replace(sys.executable,'python3')+' in '+folder,lambda:command(folder,*a))
    r=[('private details',private),('positions in photos',photos)]
    if changed('emulator/','dumps/'):
        r+=[run('emulator','cargo','fmt','--all','--check')]
        # Neither optimised as a release nor with the window: built again in seconds after a change. The last one starts the stock firmware
        r+=[run('emulator','cargo','test','--no-default-features','--quiet',*tests) for tests in
            (('--lib','--test','cpu'),('--test','boot','home_menu_has_six_icons'))]
    if changed('sdk/'):
        r+=[run(f,'cargo','fmt','--all','--check') for f in ('sdk','sdk/tests')]
        r+=[run('.','cargo','test','--quiet','--manifest-path','sdk/Cargo.toml','--target-dir','sdk/target/host','--lib','--test','*')]
    if changed('tools/','sdk/cli/'): r+=[run('.',sys.executable,'tools/test_h92.py')]
    return r

def timed(job):
    start=time.time(); wrong=job[1](); return job[0],wrong,time.time()-start

def main():
    start=time.time(); bad=False
    with concurrent.futures.ThreadPoolExecutor() as pool:
        for done in concurrent.futures.as_completed([pool.submit(timed,j) for j in jobs(text('diff','--name-only','origin/main...HEAD').splitlines())]):
            name,wrong,seconds=done.result(); bad|=bool(wrong)
            print('%-6s %5.1f s  %s'%('FAILED' if wrong else 'ok',seconds,name),*wrong,sep='\n',flush=True)
    print('%s, %.1f s'%('STOP: do not push' if bad else 'all is well',time.time()-start)); return bad
if __name__=='__main__': sys.exit(main())
