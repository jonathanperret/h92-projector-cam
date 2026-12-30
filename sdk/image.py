#!/usr/bin/env python3
"""Makes an image for the whole flash, with our firmware in the place of the stock firmware. Writes a file on the computer and nothing else.
    python3 sdk/image.py image FIRMWARE.elf OUT.bin [--flash FLASH.bin] [--one]
        the first stage and our firmware, the same in both slots (--one: the second one stays empty). Nothing of the stock firmware stays
    python3 sdk/image.py update FIRMWARE.elf H92.UPD
        a new version for a camera that has ours: the file goes to the card's folder SYSTEM, then Settings, Update
    python3 sdk/image.py rehearse FIRMWARE.elf OUT.elf
        for tools/run_app.py: the first stage as an app that runs from RAM. It passes over a damaged version, checks our firmware, which it has
        brought along, and starts it. It does not read the flash
    python3 sdk/image.py rehearse-flash OUT.elf [--flash FLASH.bin]
        for tools/run_app.py too, before the installation: the first stage reads and checks a program in the flash as it will later. What is there
        is still the stock firmware: that starts, with its sound
FLASH.bin is what the camera's flash holds now, as tools/write_flash.py saves it in build/ (default: dumps/flash.bin, of one camera). The image
takes from it the first day that the clock counts from, so that the date stays right. FIRMWARE.elf: cargo build --release -p firmware. The first
stage (boot/) is built if need be. run_app.py asks for --sound where a sound may come.
Putting an image in the flash needs the owner's go-ahead, each time (AGENTS.md). How it works: firmware/README.md, "In the flash"."""
import argparse,os,struct,subprocess,sys,zlib
SDK=os.path.dirname(os.path.abspath(__file__)); TOP=os.path.dirname(SDK)
sys.path.insert(0,os.path.join(TOP,'tools'))
from run_app import NotAnApp,parse,silent
SIZE,SECTOR=0x800000,0x1000
STAGE=0x7FC000
PLACE=0x300000                  # boot/link.x: the first stage runs there, and programs end below
STOCK_CODE=0x200                # of its program, in the flash
SLOTS=(0x100000,0x400000)       # one version of our firmware in each
SETTINGS=0x1000                 # what the clock of the SDK reads (h92/src/clock.rs), found by the word at 0x1EC as in the stock firmware
RAM,WINDOW,MOST=0x20000000,0xB0000000,0x500000      # MOST: tools/run_app.py takes no more
# The stock firmware's header: wait 5 ms, watchdog on, and an unknown register
PAIRS=((0xD0667802,5),(0xD0000088,0xA12B),(0xD000008C,0x2495),(0xD0000028,0x8005),(0xD00000AC,0x104))
def fail(why): sys.exit('image.py: '+why)
def u32(b,at): return struct.unpack_from('<I',b,at)[0]
def symbol(elf,name):
    """The address of a variable, from the ELF file's table of symbols."""
    table,=struct.unpack_from('<I',elf,32); size,count=struct.unpack_from('<2H',elf,46)
    parts=[struct.unpack_from('<10I',elf,table+i*size) for i in range(count)]
    for p in parts:
        if p[1]!=2: continue
        names=parts[p[6]][4]
        for at in range(p[4],p[4]+p[5],16):
            n=names+u32(elf,at)
            if elf[n:elf.index(b'\0',n)]==name.encode(): return u32(elf,at+4)
    fail(f'no {name} in the ELF file')
def flat(name,values,base=0):
    """The program as it lies in memory from `base` on, its variables set: {name: words}. Gives its entry point too."""
    try: elf=open(name,'rb').read(); segments,entry=parse(elf)
    except (OSError,NotAnApp) as x: fail(f'{name}: {x}')
    b=bytearray(max(a+len(d) for a,d in segments)-base)
    for a,d in segments:
        if a<base: fail(f'{name}: starts below {base:#x}')
        b[a-base:a-base+len(d)]=d
    for v,words in values.items():
        at=symbol(elf,v)-base
        if at+4*len(words)>len(b): fail(f'{name}: {v} has no place in the file')
        struct.pack_into(f'<{len(words)}I',b,at,*words)
    b+=bytes(-len(b)%16)
    return bytes(b),entry
def record(number,source,program):
    r=struct.pack('<4s4I',b'H92F',number,source,len(program),zlib.crc32(program)); return r+struct.pack('<I',zlib.crc32(r))
def update(ours,version):
    """The file that the firmware takes from the card: firmware/src/update.rs."""
    h=struct.pack('<4sI8s16s2I',b'H92U',1,b'H92',version,len(ours),zlib.crc32(ours)).ljust(60,b'\0')
    return h+struct.pack('<I',zlib.crc32(h))+ours
def slot(number,at,program): return record(number,at+0x100,program).ljust(0x100,b'\xff')+program
def stage(slots,rehearse=False):
    """The first stage, with what it must know. The one for a rehearsal is built apart, and never goes to the flash."""
    target,more=('target/rehearse',['--features','boot/rehearse']) if rehearse else ('target',[])
    subprocess.run(['cargo','build','--release','--quiet','-p','boot','--target-dir',target]+more,cwd=SDK,check=True)
    name=f'{SDK}/{target}/armv4t-none-eabi/release/boot'
    b,entry=flat(name,{'SLOTS':slots},PLACE)
    if len(b)>SECTOR or entry!=PLACE: fail('the first stage is too large, or does not start at its beginning')
    return b
def header(length):
    """For the BootROM (docs/hardware/soc/boot.md). It loads the first stage only."""
    source=0x30000000+STAGE
    h=struct.pack('<6I',0x49495053,source,0x20000000+PLACE,PLACE,length,source^0x49495053)+bytes([0x10,len(PAIRS),0,1,1,0,1,0])
    return h+b''.join(struct.pack('<2I',*p) for p in PAIRS)
def app(parts,mute):
    """An ELF file that starts with the first of these programs, {address: bytes}, and says whether it is mute, in the section that run_app.py
    looks at."""
    names=b'\0.h92.sound\0.names\0'; at=52+32*len(parts); heads=body=b''
    for a,d in parts.items():
        d+=bytes(-len(d)%4)
        if a+len(d)>MOST: fail('too large for a rehearsal')
        heads+=struct.pack('<8I',1,at+len(body),a,a,len(d),len(d),7,4); body+=d
    mark=at+len(body); table=mark+8+len(names)
    h=b'\x7fELF\1\1\1'.ljust(16,b'\0')+struct.pack('<2H5I6H',2,40,1,next(iter(parts)),52,table,0,52,32,len(parts),40,3,2)
    h+=heads+body+(b'mute' if mute else b'sound').ljust(8,b'\0')+names+bytes(40)
    return h+struct.pack('<10I',1,1,0,0,mark,8,0,0,1,0)+struct.pack('<10I',12,3,0,0,mark+8,len(names),0,0,1,0)
def rehearsal(ours,mute):
    """The newer of the two versions is damaged."""
    good,bad=PLACE+0x10000,PLACE+SECTOR
    b=slot(1,RAM+good,ours); r=struct.pack('<4s4I',b'H92F',2,RAM+good+0x100,len(ours),zlib.crc32(ours)^1)
    return app({PLACE:stage((RAM+good,RAM+bad),True),bad:r+struct.pack('<I',zlib.crc32(r)),good:b},mute)
def flash_rehearsal(flash):
    if len(flash)!=SIZE or flash[:4]!=b'SPII' or u32(flash,4)!=0x30000000+STOCK_CODE: fail('this flash does not start the stock firmware')
    n=u32(flash,0x10); at=PLACE+SECTOR
    return app({PLACE:stage((RAM+at,0),True),at:record(1,WINDOW+STOCK_CODE,flash[STOCK_CODE:STOCK_CODE+n])},False)
def settings(flash):
    """The first day of the clock, from the settings in the flash, stock or ours."""
    at=u32(flash,0x1EC) if len(flash)==SIZE and flash[:4]==b'SPII' else SIZE
    if at>SIZE-0x100 or flash[at:at+4]!=b'OJE\0' or sum(flash[at:at+0x41])!=u32(flash,at+0x44): fail('no settings in this flash: the first day of the clock is not known')
    b=flash[at:at+8].ljust(0x44,b'\0'); return b+struct.pack('<I',sum(b[:0x41]))
def image(ours,one,flash):
    img=bytearray(b'\xff'*SIZE)
    s=stage(SLOTS); h=header(len(s))
    for at,d in ((0,h),(0x1EC,struct.pack('<I',SETTINGS)),(SETTINGS,settings(flash)),(SLOTS[0],slot(2,SLOTS[0],ours)),
        (SLOTS[1],b'' if one else slot(1,SLOTS[1],ours)),(STAGE,s)): img[at:at+len(d)]=d
    return img
def main():
    p=argparse.ArgumentParser(description=__doc__,formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument('what',choices=('image','update','rehearse','rehearse-flash')); p.add_argument('files',nargs='+')
    p.add_argument('--flash',default=TOP+'/dumps/flash.bin'); p.add_argument('--one',action='store_true')
    a=p.parse_args()
    if len(a.files)!=(1 if a.what=='rehearse-flash' else 2): p.error('which files?')
    out=a.files[-1]
    if os.path.basename(out).lower()=='xno_upgrade.bin': fail('on a card, the stock firmware writes a file of this name to the flash without a question')
    def old():
        try: return open(a.flash,'rb').read()
        except OSError as x: fail(str(x))
    if a.what=='rehearse-flash': b=flash_rehearsal(old()); said='the first stage, which starts the stock firmware from the flash, with sound'
    else:
        ours,entry=flat(a.files[0],{'FROM_FLASH':[a.what!='rehearse']}); mute=silent(open(a.files[0],'rb').read())
        if entry: fail('our firmware must start at address 0')
        if len(ours)>SLOTS[1]-SLOTS[0]-0x100: fail(f'our firmware is too large: {len(ours):#x} bytes')
        if a.what=='rehearse':
            b=rehearsal(ours,mute); said=f'the first stage, which starts our firmware from RAM, {"mute" if mute else "with sound"}'
        elif a.what=='update':
            at=symbol(open(a.files[0],'rb').read(),'VERSION'); v=ours[at:at+16]
            b=update(ours,v); said=f'our firmware {v.rstrip(bytes(1)).decode()}, {"mute" if mute else "with sound"}, for the card: SYSTEM/H92.UPD'
        else:
            f=old(); b=image(ours,a.one,f); n=sum(b[i:i+SECTOR]!=f[i:i+SECTOR] for i in range(0,SIZE,SECTOR))
            said=f'our firmware, {"mute" if mute else "with sound"}, {len(ours):#x} bytes, {"once" if a.one else "twice"}; {n} sectors of 4 KiB differ from {a.flash}'
    open(out,'wb').write(b); print(f'{out}: {said}. Nothing was written to a camera.')
if __name__=='__main__': main()
