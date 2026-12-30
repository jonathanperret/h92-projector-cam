#!/usr/bin/env python3
"""Makes an image for the whole flash, with our firmware in it. Writes a file on the computer and nothing else.
    python3 sdk/image.py beside FIRMWARE.elf OUT.bin [--flash FLASH.bin] [--number N]
        our firmware beside the stock firmware: the projector's key, held when the camera is switched on, starts the stock one
    python3 sdk/image.py alone FIRMWARE.elf OUT.bin [--number N]
        our firmware alone, with room for a second version of it
    python3 sdk/image.py rehearse OUT.elf [--flash FLASH.bin]
        for tools/run_app.py: the first stage as an app that runs from RAM and starts the stock firmware from the flash. It checks the
        stock firmware as it would from the flash, then takes the sound out of the copy in RAM: nothing is heard, whatever is opened
FLASH.bin is what the camera's flash holds now, as tools/write_flash.py saves it in build/ (default: dumps/flash.bin, of one camera, before
its USB patch). FIRMWARE.elf: cargo build --release -p firmware. The first stage (boot/) is built if need be.
Putting an image in the flash needs the owner's go-ahead, each time (AGENTS.md). How it works: firmware/README.md, "In the flash"."""
import argparse,os,struct,subprocess,sys,zlib
SDK=os.path.dirname(os.path.abspath(__file__)); TOP=os.path.dirname(SDK)
sys.path.insert(0,os.path.join(TOP,'tools'))
from run_app import NotAnApp,parse,silent
SIZE,SECTOR=0x800000,0x1000
STAGE=0x7FC000                  # beyond what the stock firmware writes
PLACE=0x300000                  # boot/link.x: the first stage runs there, and programs end below
STOCK_CODE=0x200                # of its program, in the flash
OURS=0x700000                   # beside the stock firmware
SLOTS=(0x100000,0x400000)       # alone
# The stock firmware asks for the flash's size here and fills all that follows its settings with photos: told 7 MiB, it stops at 0x6FB000
ASKS,WAS,NOW=STOCK_CODE+0x716D4,0xEBFFCC6C,0xE3A00B07       # bl 0x6488C; mov r0,#0x1C00 (KiB)
PHOTOS,PHOTOS_END=0x5DA000,0x6FB000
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
def slot(number,at,program): return record(number,at+0x100,program).ljust(0x100,b'\xff')+program
def stage(fixed,slots,rehearse=False):
    """The first stage, with what it must know. The one for the rehearsal is built apart, and never goes to the flash."""
    target,more=('target/rehearse',['--features','boot/rehearse']) if rehearse else ('target',[])
    subprocess.run(['cargo','build','--release','--quiet','-p','boot','--target-dir',target]+more,cwd=SDK,check=True)
    name=f'{SDK}/{target}/armv4t-none-eabi/release/boot'
    if silent(open(name,'rb').read())!=rehearse: fail(f'{name}: not the build that was asked for')
    b,entry=flat(name,{'FIXED':struct.unpack('<6I',fixed),'SLOTS':slots},PLACE)
    if len(b)>SECTOR or entry!=PLACE: fail('the first stage is too large, or does not start at its beginning')
    return b
def header(length):
    """For the BootROM (docs/hardware/soc/boot.md). It loads the first stage only."""
    source=0x30000000+STAGE
    h=struct.pack('<6I',0x49495053,source,0x20000000+PLACE,PLACE,length,source^0x49495053)+bytes([0x10,len(PAIRS),0,1,1,0,1,0])
    return h+b''.join(struct.pack('<2I',*p) for p in PAIRS)
def silent_app(b,at):
    """A program without sound as an ELF file: one segment, and the section by which run_app.py knows that it is mute."""
    names=b'\0.h92.sound\0.names\0'; mute=84+len(b); table=mute+4+len(names)
    h=b'\x7fELF\1\1\1'.ljust(16,b'\0')+struct.pack('<2H5I6H',2,40,1,at,52,table,0,52,32,1,40,3,2)
    h+=struct.pack('<8I',1,84,at,at,len(b),len(b),7,4)+b+b'mute'+names+bytes(40)
    return h+struct.pack('<10I',1,1,0,0,mute,4,0,0,1,0)+struct.pack('<10I',12,3,0,0,mute+4,len(names),0,0,1,0)
def photos_beyond(flash):
    """Photos that the stock firmware keeps in the flash, past the end that it gets."""
    if flash[PHOTOS:PHOTOS+4]!=b'nuph': return 0
    n=min(u32(flash,PHOTOS+4)&0xFFFF,SECTOR//8-1)
    return sum(PHOTOS+SECTOR+sum(struct.unpack_from('<2I',flash,PHOTOS+8*i))>PHOTOS_END for i in range(1,n+1))
def stock(flash):
    """The size of the stock firmware's program."""
    if len(flash)!=SIZE: fail(f'the flash is {len(flash):#x} bytes, not {SIZE:#x}')
    if flash[:4]!=b'SPII' or u32(flash,4)!=0x30000000+STOCK_CODE: fail('this flash does not start the stock firmware')
    return u32(flash,0x10)
def rehearsal(flash):
    n=stock(flash); return silent_app(stage(record(0,STOCK_CODE,flash[STOCK_CODE:STOCK_CODE+n]),(0,0),True),PLACE)
def beside(ours,number,flash):
    length=stock(flash); img=bytearray(flash)
    if (was:=u32(img,ASKS)) not in (WAS,NOW): fail(f'another stock firmware than the one we know: {was:#x} at {ASKS:#x}')
    if n:=photos_beyond(flash): fail(f'the stock firmware keeps {n} photos where ours goes: copy them to a card, delete them')
    struct.pack_into('<I',img,ASKS,NOW)
    b=slot(number,OURS,ours)
    if OURS+len(b)>STAGE: fail(f'our firmware is too large: {len(ours):#x} bytes')
    if number<1: fail('the number must be at least 1: the stock firmware is 0')
    img[OURS:STAGE]=b.ljust(STAGE-OURS,b'\xff')
    s=stage(record(0,STOCK_CODE,bytes(img[STOCK_CODE:STOCK_CODE+length])),(OURS,0))
    img[STAGE:STAGE+SECTOR]=s.ljust(SECTOR,b'\xff')
    h=header(len(s)); img[:len(h)]=h
    return img
def alone(ours,number):
    img=bytearray(b'\xff'*SIZE); b=slot(number,SLOTS[0],ours)
    if len(b)>SLOTS[1]-SLOTS[0]: fail(f'our firmware is too large: {len(ours):#x} bytes')
    img[SLOTS[0]:SLOTS[0]+len(b)]=b
    s=stage(bytes(24),SLOTS); img[STAGE:STAGE+len(s)]=s
    h=header(len(s)); img[:len(h)]=h
    return img
def main():
    p=argparse.ArgumentParser(description=__doc__,formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument('what',choices=('beside','alone','rehearse')); p.add_argument('files',nargs='+')
    p.add_argument('--flash',default=TOP+'/dumps/flash.bin'); p.add_argument('--number',type=int,default=1)
    a=p.parse_args()
    if len(a.files)!=(1 if a.what=='rehearse' else 2): p.error('which files?')
    out=a.files[-1]
    if os.path.basename(out).lower()=='xno_upgrade.bin': fail('on a card, a file of this name is written to the flash without a question')
    try: old=open(a.flash,'rb').read()
    except OSError as x: fail(str(x))
    if a.what=='rehearse': open(out,'wb').write(rehearsal(old)); print(f'{out}: the first stage, for tools/run_app.py'); return
    ours,entry=flat(a.files[0],{'FROM_FLASH':[1]})
    if entry: fail('our firmware must start at address 0')
    img=beside(ours,a.number,old) if a.what=='beside' else alone(ours,a.number)
    n=sum(img[i:i+SECTOR]!=old[i:i+SECTOR] for i in range(0,SIZE,SECTOR))
    open(out,'wb').write(img)
    print(f'{out}: our firmware, {len(ours):#x} bytes, number {a.number}; {n} sectors of 4 KiB differ from {a.flash}. Nothing was written to a camera.')
if __name__=='__main__': main()
