#!/usr/bin/env python3
"""Runs a heavy command, a build or a test, when the Mac has room for it: two at a time, for all sessions and agents.
    python3 tools/heavy.py cargo test -q --test buttons   waits for a free slot, then runs the command
    python3 tools/heavy.py                                who has the slots
The command gets 3 cores: CARGO_BUILD_JOBS and RUST_TEST_THREADS are set to 3. Its exit code is passed on.
A command started by one that has a slot runs in that slot. A slot is free again as soon as its command ends, or is killed.
Each is shown with the title of its Claude session and, for a subagent, the subagent's title.
The owner sees the slots and who waits on the page of the camera's queue (camqueue/page.py).
For a line with pipes or several commands: python3 tools/heavy.py sh -c '...'"""
import fcntl,glob,json,os,re,subprocess,sys,time
SLOTS,CORES=2,3
FOLDER='/tmp/h92-heavy-%d'%os.getuid()
CLAUDE=os.path.expanduser('~/.claude')

def slot(i): return open('%s/%d'%(FOLDER,i),'a+')

def taken(f):
    try: fcntl.flock(f,fcntl.LOCK_EX|fcntl.LOCK_NB); return True
    except BlockingIOError: return False

def entry(f):
    f.seek(0); e=json.loads(f.read() or '{}')
    # Written by a copy of this script that did not find who runs it: an agent's worktree has the agent's ID as its name
    if e and not e.get('session') and e.get('where','').startswith('agent-'): e.update(of_worktree(e['where']))
    return e

def load(path):
    try:
        with open(path) as f: return json.load(f)
    except (OSError,ValueError): return {}

def title(agent):
    """The title of a subagent, from its transcript's path without .jsonl"""
    return load(agent+'.meta.json').get('description','')

def of_worktree(name):
    for meta in glob.glob('%s/projects/*/*/subagents/%s.meta.json'%(CLAUDE,glob.escape(name))):
        ID=meta.split('/')[-3]
        names=[s.get('name') for s in map(load,glob.glob(CLAUDE+'/sessions/*.json')) if s.get('sessionId')==ID]
        return dict(session=(names or [''])[0] or 'session '+ID[:8],agent=title(meta[:-len('.meta.json')]))
    return {}

def shell(top):
    """The command line of the shell that Claude Code, process `top`, started and that this script runs in"""
    out=subprocess.run(['ps','-axww','-o','pid=,ppid=,command='],capture_output=True,text=True,errors='replace').stdout
    all={int(l[0]):(int(l[1]),l[2]) for l in (line.split(None,2) for line in out.splitlines()) if len(l)==3}
    pid=os.getpid()
    while pid in all:
        parent,command=all[pid]
        if parent==top: return command
        pid=parent
    return ''

def calls(path):
    """The last Bash commands in a transcript: (time, command)"""
    with open(path,'rb') as f:
        f.seek(max(0,os.path.getsize(path)-1000000)); lines=f.read().splitlines()
    for line in lines:
        if b'"tool_use"' not in line: continue
        try: d=json.loads(line)
        except ValueError: continue       # the first line, cut
        content=(d.get('message') or {}).get('content')
        for c in content if isinstance(content,list) else []:
            if c.get('type')=='tool_use' and c.get('name')=='Bash': yield d.get('timestamp',''),c['input'].get('command','')

def who():
    """{session, agent}: the titles of the Claude session and of the subagent that run this, as far as they are found.
    A subagent has the same environment as its session: the one that runs this is the one whose transcript has the command."""
    ID,pid=os.environ.get('CLAUDE_CODE_SESSION_ID'),os.environ.get('CLAUDE_PID','')
    if not ID or not pid.isdigit(): return {}
    found=dict(session=load('%s/sessions/%s.json'%(CLAUDE,pid)).get('name') or 'session '+ID[:8])
    try:
        bare=lambda text: re.sub(r'\W','',text)       # the shell's command line has it quoted
        line=bare(shell(int(pid))); best=('','')
        for path in glob.glob('%s/projects/*/%s.jsonl'%(CLAUDE,ID))+glob.glob('%s/projects/*/%s/subagents/**/agent-*.jsonl'%(CLAUDE,ID),recursive=True):
            for when,command in calls(path):
                if bare(command) and bare(command) in line: best=max(best,(when,path))
        if '/subagents/' in best[1]: found['agent']=title(best[1][:-len('.jsonl')])
    except (OSError,ValueError,KeyError,TypeError,AttributeError): pass     # only a title: never in the way of the command
    return found

def label(e):
    """Who has a slot or waits, for people"""
    names=[n for n in (e.get('session'),e.get('agent')) if n]
    return ' > '.join(names) or 'in '+e.get('where','?')

def place(folder):
    """The main folder or worktree that a command runs in, by its name"""
    parts=folder.split('/.claude/worktrees/')
    return parts[1].split('/')[0] if parts[1:] else os.path.basename(folder)

def state():
    """The slots, None for a free one, and those that wait, the longest first: {command, since, where, session, agent}"""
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

def note(f,command,names):
    f.seek(0); f.truncate(); f.write(json.dumps(dict(command=' '.join(command)[:160],since=time.time(),where=place(os.getcwd()),**names))); f.flush()

def main(command):
    os.makedirs(FOLDER,exist_ok=True)
    if not command:
        s=state(); say=lambda e:'%s: %s, since %s'%(label(e),e.get('command'),time.strftime('%H:%M:%S',time.localtime(e.get('since'))))
        for i,e in enumerate(s['slots']): print('slot %d: %s'%(i,say(e) if e is not None else 'free'))
        for e in s['waiting']: print('  waiting:',say(e))
        return 0
    env=dict(os.environ)
    if env.get('H92_HEAVY'): return subprocess.call(command)
    start=time.time(); mine=wait=None; names=who()
    while mine is None:
        for i in range(SLOTS):
            f=slot(i)
            if taken(f): mine=f; break
            f.close()
        else:
            if not wait: wait=open('%s/wait-%d'%(FOLDER,os.getpid()),'a+'); taken(wait); note(wait,command,names)
            time.sleep(1)
    if wait: os.remove(wait.name); wait.close()
    if time.time()-start>2: print('heavy.py: waited %d s for a slot'%(time.time()-start),file=sys.stderr)
    note(mine,command,names)
    env.update(H92_HEAVY='1',CARGO_BUILD_JOBS=str(CORES),RUST_TEST_THREADS=str(CORES))
    # The command holds the slot too: it stays taken if only this script is killed
    return subprocess.call(command,env=env,pass_fds=[mine.fileno()])

if __name__=='__main__': sys.exit(main(sys.argv[1:]))
