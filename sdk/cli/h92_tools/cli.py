"""Runs apps made with the SDK of the H92 projector camera, and drives them.
    h92 run APP.elf              in the emulator; other options go to h92emu
    h92 run APP.elf --camera     on the camera
    h92 leave                    ends the app that runs on the camera
    h92 remote COMMAND ...       looks at the screen of that app, presses its buttons, reads its text
    h92 install CARD FILE ...    puts apps and their data on a memory card
    h92 icon PICTURE.png ICON    makes the icon of an app
    h92 broker                   for `run --camera` while the stock firmware runs: leave it running in another terminal
`h92 COMMAND --help` tells more about each. None of them writes the camera's flash."""
import os,sys
from . import gpbroker,icon,install,remote,run,usb_link,usb_loader
LEAVE="""Ends the app that runs on the camera, for the H92 SDK's loader or the stock firmware's disk: h92 leave"""
BROKER="""Passes commands to the camera while the stock firmware shows its card as a disk, which macOS leaves to root only: asks for the
password through sudo, and runs until Ctrl-C.
    h92 broker
It passes only commands that read, and writes to a few places of the RAM; nothing that changes the flash. Only the user who starts it can
use it. An app that runs already takes the next one without it. GPBROKER_SOCK names another socket than """+gpbroker.PLACE
def leave(a):
    if a: sys.exit(LEAVE)
    if usb_link.present(): usb_link.Link().put(usb_link.LEAVE,value=1)
    elif port:=usb_loader.port_of(usb_loader.APP): usb_loader.touch(port)
    else: sys.exit('no app of the H92 SDK on USB')
def broker(a):
    if a: sys.exit(BROKER)
    if sys.platform!='darwin': sys.exit('the broker is for macOS only')
    if not os.geteuid(): return gpbroker.main([])
    # By its whole path: sudo may look for commands in other folders. -I: no module from the current folder; -B: no file of root's beside ours
    place=os.environ.get('GPBROKER_SOCK')
    try: os.execvp('sudo',['sudo',*(['/usr/bin/env','GPBROKER_SOCK='+os.path.abspath(place)] if place else []),sys.executable,'-IB','-m','h92_tools','broker'])
    except FileNotFoundError: sys.exit('sudo is needed')
COMMANDS={'run':(run.main,run.__doc__),'leave':(leave,LEAVE),'remote':(remote.main,remote.__doc__),'install':(install.main,install.__doc__),
    'icon':(icon.main,icon.__doc__),'broker':(broker,BROKER)}
def main():
    a=sys.argv[1:]; helps=('-h','--help')
    if a[:1] in ([h] for h in helps): print(__doc__); return
    if not a or a[0] not in COMMANDS: sys.exit(__doc__)
    f,doc=COMMANDS[a[0]]
    if a[1:2] in ([h] for h in helps): print(doc); return
    try: sys.exit(f(a[1:]))
    except KeyboardInterrupt: sys.exit(130)
    except (usb_link.Refused,AssertionError,OSError,RuntimeError,usb_loader.NoAnswer) as x: sys.exit(f'h92 {a[0]}: {x}')
