#!/usr/bin/env python3
"""Runs a heavy command, a build or a test, when the Mac has room for it: two at a time, for all sessions and agents.
    python3 tools/heavy.py cargo test -q --test keys      waits for a free slot, then runs the command
    python3 tools/heavy.py                                who has the slots
The command gets 3 cores: CARGO_BUILD_JOBS and RUST_TEST_THREADS are set to 3. Its exit code is passed on.
A command started by one that has a slot runs in that slot. A slot is free again as soon as its command ends, or is killed.
For a line with pipes or several commands: python3 tools/heavy.py sh -c '...'"""
import fcntl,os,subprocess,sys,time
SLOTS,CORES=2,3
FOLDER='/tmp/h92-heavy-%d'%os.getuid()

def slot(i): return open('%s/%d'%(FOLDER,i),'a+')

def taken(f):
    try: fcntl.flock(f,fcntl.LOCK_EX|fcntl.LOCK_NB); return True
    except BlockingIOError: return False

def main(command):
    os.makedirs(FOLDER,exist_ok=True)
    if not command:
        for i in range(SLOTS):
            f=slot(i)
            if taken(f): print('slot %d: free'%i)
            else: f.seek(0); print('slot %d: %s'%(i,f.read().strip()))
        return 0
    env=dict(os.environ)
    if env.get('H92_HEAVY'): return subprocess.call(command)
    start=time.time(); mine=None
    while mine is None:
        for i in range(SLOTS):
            f=slot(i)
            if taken(f): mine=f; break
            f.close()
        else:
            time.sleep(1)
    if time.time()-start>2: print('heavy.py: waited %d s for a slot'%(time.time()-start),file=sys.stderr)
    mine.truncate(0); mine.write('%s, since %s, in %s'%(' '.join(command)[:120],time.strftime('%H:%M:%S'),os.getcwd())); mine.flush()
    env.update(H92_HEAVY='1',CARGO_BUILD_JOBS=str(CORES),RUST_TEST_THREADS=str(CORES))
    # The command holds the slot too: it stays taken if only this script is killed
    return subprocess.call(command,env=env,pass_fds=[mine.fileno()])

if __name__=='__main__': sys.exit(main(sys.argv[1:]))
