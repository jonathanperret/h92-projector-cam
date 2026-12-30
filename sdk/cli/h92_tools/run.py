"""Runs an app, an ELF file as cargo makes it: in the emulator h92emu, or on the camera. Cargo can call it for `cargo run`: runner = "h92 run".
    h92 run APP.elf                      in the emulator, for 5 s of the camera's time
    h92 run APP.elf --screen a.ppm       other options go to h92emu: h92emu --help
    h92 run APP.elf --camera             on the camera, in the place of what runs there; nothing is written to its flash
    h92 run APP.elf --camera --look      sends nothing: tells what the camera shows on USB, and the room for the app"""
import os,shutil,subprocess,sys
from . import run_app
MISSING='''the emulator h92emu is not installed. Outside of the app's folder, run:
    cargo install --locked --git https://github.com/jonathanperret/h92-projector-cam h92emu'''
def emulator():
    """The h92emu that cargo has installed"""
    cargo=os.environ.get('CARGO_HOME') or os.path.expanduser('~/.cargo')
    return shutil.which('h92emu') or shutil.which('h92emu',path=os.path.join(cargo,'bin')) or sys.exit(MISSING)
def emulate(h92emu,app,rest):
    """Its exit code. `rest`: options of h92emu"""
    if '--limit' not in rest: rest=['--limit','360M']+rest
    # The stock firmware starts only with the power key held; an app would take the key for its own
    key=['--release-power','100M'] if '--takeover' in rest else ['--power','0']
    return subprocess.call([h92emu,'--app',app]+key+['--log','off','--summary','off']+rest)
def main(a):
    if not a or a[0].startswith('-'): sys.exit(__doc__)
    if '--camera' in a: return run_app.main([x for x in a if x!='--camera'])
    return emulate(emulator(),a[0],a[1:])
