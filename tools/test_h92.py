"""Tests the command h92 (../sdk/cli) as far as it needs neither camera nor USB, and that the scripts here stand for its modules.
    python3 tools/test_h92.py"""
import os,subprocess,sys,tempfile,threading,time
D=os.path.dirname(os.path.dirname(os.path.abspath(__file__))); T=tempfile.TemporaryDirectory(dir='/tmp'); t=T.name
ENV={'PATH':t+'/bin:/usr/bin:/bin','HOME':t,'PYTHONPATH':D+'/sdk/cli','PYTHONDONTWRITEBYTECODE':'1'}
def h92(*a,code=0,**env):
    p=subprocess.run([sys.executable,'-m','h92_tools',*a],cwd=t,env=ENV|env,capture_output=True,text=True)
    assert p.returncode==code,(a,p.returncode,p.stdout,p.stderr); return p.stdout+p.stderr
def program(name):
    """One that prints its arguments, a line for each"""
    os.makedirs(os.path.dirname(name),exist_ok=True)
    with open(name,'w') as f: f.write('#!/bin/sh\nprintf "%s\\n" "$@"\nexit 7\n')
    os.chmod(name,0o755)
# What each command says of itself; what does not exist
assert 'h92 broker' in h92('--help') and 'h92 run' in h92(code=1) and 'h92 run' in h92('flash',code=1)
for c in 'run','leave','remote','install','icon','broker': assert f'h92 {c}' in h92(c,'--help'),c
# The emulator: told how to get it, then found on the PATH or where cargo puts it
assert 'cargo install' in h92('run','app.elf',code=1)
for place in t+'/.cargo/bin/h92emu',t+'/bin/h92emu':
    program(place); assert h92('run','app.elf','--screen','a.ppm',code=7).split()=='--app app.elf --power 0 --log off --summary off --limit 360M --screen a.ppm'.split()
    os.remove(place)
# --camera: no app, no USB
open(t+'/x','w').write('x'); assert 'not an app' in h92('run','x','--camera',code=1)
assert 'h92 run' in h92('run','--download-mode',code=1) and 'h92 run' in h92('run','--camera',code=1)
# The broker goes through sudo with whole paths, and never takes the option for the flash
program(t+'/bin/sudo'); own=[sys.executable,'-IB','-m','h92_tools','broker']
if sys.platform=='darwin':
    assert h92('broker',code=7).split('\n')[:-1]==own
    assert h92('broker',code=7,GPBROKER_SOCK='s').split('\n')[:-1]==['/usr/bin/env','GPBROKER_SOCK='+os.path.realpath(t)+'/s',*own]
assert 'h92 broker' in h92('broker','--allow-flash-write',code=1)
# Where the broker listens: installed, in the repository, and by GPBROKER_SOCK
def said(code,**env): return subprocess.run([sys.executable,'-c',code],cwd=D+'/tools',env=ENV|env,capture_output=True,text=True,check=True).stdout.split('\n')[0]
assert said('from h92_tools import gpbroker as g; print(g.SOCK)')=='/var/run/h92-broker.sock'
assert said('import gpbroker as g; print(g.SOCK)')==D+'/gpbroker.sock'
for name in 'gpbroker','h92_tools.gpbroker': assert said(f'from importlib import import_module as i; print(i({name!r}).SOCK)',GPBROKER_SOCK='/x')=='/x'
# The scripts are the package's modules, not copies
for name in 'gpbroker','gpmem','remote','run_app','usb_link','usb_loader': assert said(f'import {name},h92_tools.{name} as p; print({name} is p)')=='True',name
# The socket is for one user only, and goes with the broker
import gpbroker as g
class Usb:
    def open(s): return {'id':'none'}
    def close(s): pass
path=t+'/s'; os.environ.update(SUDO_UID=str(os.getuid()),SUDO_GID=str(os.getgid()))
threading.Thread(target=g.serve,args=(Usb(),path),daemon=True).start()
while not os.path.exists(path): time.sleep(.01)
time.sleep(.1); assert os.stat(path).st_mode&0o777==0o600
c=g.Client(path); assert c.call('open')=={'id':'none'}; c.close()
try: g.serve(Usb(),path)
except SystemExit as x: assert 'already' in str(x)
else: raise AssertionError('two brokers')
try: g.Client(t+'/none')
except SystemExit as x: assert 'not running' in str(x)
else: raise AssertionError('no broker, and no word of it')
# Nothing that writes the flash is in the package
assert not {'write_flash.py','mkupdate.py','rescue.py','image.py'}&set(os.listdir(D+'/sdk/cli/h92_tools'))
print('PASS')
