#!/usr/bin/env python3
"""Runs an app, an ELF file as cargo makes it. Cargo calls this for `cargo run`.
    cargo run --release --example hello                      in the emulator, for 5 s of the camera's time
    cargo run --release --example hello -- --screen a.ppm    other options go to h92emu (../emulator/README.md)
    cargo run --release --example hello -- --camera          on the camera: ../tools/run_app.py"""
import os,subprocess,sys
TOP=os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
def main(a):
    if not a: sys.exit(__doc__)
    app,rest=os.path.abspath(a[0]),a[1:]
    if '--camera' in rest: return subprocess.call([sys.executable,TOP+'/tools/run_app.py',app]+[x for x in rest if x!='--camera'])
    env={k:v for k,v in os.environ.items() if not k.startswith(('CARGO','RUSTUP_TOOLCHAIN'))}    # the emulator has its own toolchain
    if subprocess.call(['cargo','build','--release','--quiet'],cwd=TOP+'/emulator',env=env): return 1
    if '--limit' not in rest: rest=['--limit','360M']+rest
    # The stock firmware starts only with the power key held; an app would take the key for its own
    key=['--release-power','100M'] if '--takeover' in rest else ['--power','0']
    return subprocess.call([TOP+'/emulator/target/release/h92emu','--app',app]+key+['--log','off','--summary','off']+rest)
if __name__=='__main__': sys.exit(main(sys.argv[1:]))
