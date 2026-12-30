#!/usr/bin/env python3
"""Runs a heavy command, a build or a test, when the Mac has room for it: two at a time, for all sessions and agents.
    python3 tools/heavy.py cargo test -q --test keys      waits for a free slot, then runs the command
    python3 tools/heavy.py                                who has the slots
The command gets 3 cores: CARGO_BUILD_JOBS and RUST_TEST_THREADS are set to 3. Its exit code is passed on.
A command started by one that has a slot runs in that slot. A slot is free again as soon as its command ends, or is killed.
The owner sees the slots and who waits on the page of the camera's queue (camqueue/page.py).
For a line with pipes or several commands: python3 tools/heavy.py sh -c '...'"""
import fcntl,json,os,subprocess,sys,time
SLOTS,CORES=2,3
FOLDER='/tmp/h92-heavy-%d'%os.getuid()

def slot(i): return open('%s/%d'%(FOLDER,i),'a+')

def taken(f):
    try: fcntl.flock(f,fcntl.LOCK_EX|fcntl.LOCK_NB); return True
    except BlockingIOError: return False

def entry(f): f.seek(0); return json.loads(f.read() or '{}')

def place(folder):
    """The main folder or worktree that a command runs in, by its name"""
    parts=folder.split('/.claude/worktrees/')
    return parts[1].split('/')[0] if parts[1:] else os.path.basename(folder)

def state():
    """The slots, None for a free one, and those that wait, the longest first: {command, since, where}"""
    os.makedirs(FOLDER,exist_ok=True); slots=[]; waiting=[]
    for i in range(SLOTS):
        with slot(i) as f: slots.append(None if taken(f) else entry(f))
    for name in os.listdir(FOLDER):
        if name.startswith('wait-'):
            try:
                with open(FOLDER+'/'+name,'r+') as f:
                    if taken(f): os.remove(f.name)      # its program was killed
                    else: waiting.append(entry(f))
            except (FileNotFoundError,ValueError): pass
    return dict(slots=slots,waiting=sorted((w for w in waiting if w),key=lambda w:w['since']))

def note(f,command):
    f.seek(0); f.truncate(); f.write(json.dumps(dict(command=' '.join(command)[:160],since=time.time(),where=place(os.getcwd())))); f.flush()

def main(command):
    os.makedirs(FOLDER,exist_ok=True)
    if not command:
        s=state(); say=lambda e:'%s, since %s, in %s'%(e.get('command'),time.strftime('%H:%M:%S',time.localtime(e.get('since'))),e.get('where'))
        for i,e in enumerate(s['slots']): print('slot %d: %s'%(i,say(e) if e is not None else 'free'))
        for e in s['waiting']: print('  waiting:',say(e))
        return 0
    env=dict(os.environ)
    if env.get('H92_HEAVY'): return subprocess.call(command)
    start=time.time(); mine=wait=None
    while mine is None:
        for i in range(SLOTS):
            f=slot(i)
            if taken(f): mine=f; break
            f.close()
        else:
            if not wait: wait=open('%s/wait-%d'%(FOLDER,os.getpid()),'a+'); taken(wait); note(wait,command)
            time.sleep(1)
    if wait: os.remove(wait.name); wait.close()
    if time.time()-start>2: print('heavy.py: waited %d s for a slot'%(time.time()-start),file=sys.stderr)
    note(mine,command)
    env.update(H92_HEAVY='1',CARGO_BUILD_JOBS=str(CORES),RUST_TEST_THREADS=str(CORES))
    # The command holds the slot too: it stays taken if only this script is killed
    return subprocess.call(command,env=env,pass_fds=[mine.fileno()])

if __name__=='__main__': sys.exit(main(sys.argv[1:]))
