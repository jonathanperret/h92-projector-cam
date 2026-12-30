"""Build the SD-card update file that unlocks the USB memory commands, from our own flash dump.

    python3 tools/mkupdate.py OUT        the whole 8 MiB image, one byte changed

The stock firmware looks for C:\\xno_upgrade.bin on the card and writes it to flash with no size,
header, model or checksum check (code 0x72518). On this camera's Puya flash it first erases the
WHOLE chip, so the file must hold the whole image: anything left out would be blank afterwards.

The patch: code 0x10794 `mov r0,#1` -> `mov r0,#2`, i.e. flash/file offset 0x10994, 0x01 -> 0x02.
It makes the F0F0 handshake set the USB command lock to 2 instead of 1; the memory commands
(FD28/FD2A/FF28/FF2A) require 2 (checked at code 0x107c8). See docs/notes/firmware.md.

This tool only writes OUT. It does NOT touch the camera or any card. Writing the file to a card and
letting the camera flash it needs the owner's explicit go-ahead (AGENTS.md)."""
import os,sys
D=os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))),'dumps')
PATCH_OFF=0x10994; WAS=0x01; NOW=0x02; BLOCK=0x1000
def main():
    if len(sys.argv)<2: sys.exit(__doc__)
    out=sys.argv[1]
    img=bytearray(open(os.path.join(D,'flash.bin'),'rb').read())
    if img[PATCH_OFF]!=WAS:
        sys.exit(f'refusing: byte at {PATCH_OFF:#x} is {img[PATCH_OFF]:#04x}, expected {WAS:#04x} '
                 '(not the stock image this patch was made for)')
    img[PATCH_OFF]=NOW
    data=bytes(img)
    assert len(data)==0x800000, 'the file must be the whole 8 MiB: the updater erases the whole chip'
    assert data[:4]==b'SPII', 'the image must start with the SPII boot header'
    open(out,'wb').write(data)
    print(f'{out}: {len(data)} bytes ({len(data)//BLOCK} blocks of 4 KiB), byte {PATCH_OFF:#x} '
          f'set {WAS:#04x}->{NOW:#04x}')
    print('This file is NOT on any card yet. Flashing it needs the owner\'s explicit go-ahead.')
if __name__=='__main__': main()
