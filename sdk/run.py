#!/usr/bin/env python3
"""Runs an app, an ELF file as cargo makes it. Cargo calls this for `cargo run`.
    cargo run --release --example hello                      in the emulator, for 5 s of the camera's time
    cargo run --release --example hello -- --screen a.ppm    other options go to h92emu (../emulator/README.md)
    cargo run --release --example hello -- --camera          on the camera: ../tools/run_app.py
As `h92 run` (cli/), but with the emulator of this repository, built if need be."""
import os,subprocess,sys
SDK=os.path.dirname(os.path.abspath(__file__)); TOP=os.path.dirname(SDK)
sys.path.insert(0,SDK+'/cli')
from h92_tools.run import emulate
def main(a):
    if not a: sys.exit(__doc__)
    app,rest=os.path.abspath(a[0]),a[1:]
    if '--camera' in rest: return subprocess.call([sys.executable,TOP+'/tools/run_app.py',app]+[x for x in rest if x!='--camera'])
    env={k:v for k,v in os.environ.items() if not k.startswith(('CARGO','RUSTUP_TOOLCHAIN'))}    # the emulator has its own toolchain
    if subprocess.call(['cargo','build','--release','--quiet'],cwd=TOP+'/emulator',env=env): return 1
    return emulate(TOP+'/emulator/target/release/h92emu',app,rest)
if __name__=='__main__': sys.exit(main(sys.argv[1:]))
