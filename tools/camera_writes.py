#!/usr/bin/env python3
"""Makes sdk/h92/src/sensor/stock.rs: what the stock firmware writes to start the image sensor and the image processor.
    camera_writes.py            writes the file (needs cargo and the dumps)
    camera_writes.py --print    prints every step, with its place in the stock firmware
The stock firmware runs in the emulator three times (emulator/examples/record_camera.rs): once as it is, then with every
read of a register giving all zeros, then all ones. A bit of a write that is the same whatever was read is the code's own;
one that follows the read is kept from the register. So nothing depends on what a register holds at reset, which the
emulator does not know."""
import difflib,os,re,subprocess,sys
TOP=os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT=TOP+'/sdk/h92/src/sensor/stock.rs'
ALL=0xffffffff
NONE=0xf8500000                                     # the stock firmware's address for "nowhere"
MEASURED_TO=(0xd0800418,0xd080041c)                 # two buffers for measurements, in the stock firmware's own memory
FLAGS=(0xd0800164,0xd080067c,0xd0f00080)            # write 1 to clear
FROM_OTHERS=(0xd08000d8,)                           # made from +0xDC and +0xE4, written just before (0x521F8)
def record(part,read=None):
    exe=TOP+'/emulator/target/release/examples/record_camera'
    text=subprocess.run([exe,part]+([read] if read else []),stdout=subprocess.PIPE,check=True,text=True).stdout
    log=[]; last={}
    for l in text.splitlines():
        step,pc,kind,a,v=l.split(); step=int(step); pc,a,v=(int(x,16) for x in (pc,a,v))
        if kind=='R': last[a]=(step,v); continue
        r=last.pop(a,None)
        log.append((pc,a,v,r[1] if r and step-r[0]<40 and a not in FLAGS else None))    # the read that the write follows
    return log
def steps(part):
    """(pc, address, bits to clear, bits to set) of each write, in the order of the first run."""
    runs=[record(part),record(part,'0'),record(part,'ffffffff')]
    key=[[(w[0],w[1]) for w in r] for r in runs]
    seen=[[w] for w in runs[0]]
    for r,k in zip(runs[1:],key[1:]):
        for m in difflib.SequenceMatcher(None,key[0],k,autojunk=False).get_matching_blocks():
            for i in range(m.size): seen[m.a+i].append(r[m.b+i])
    out=[]
    for ws in seen:
        pc,a,v,_=ws[0]
        if any(w[3] is None for w in ws):
            if any(w[2]!=v for w in ws) and a not in FROM_OTHERS: sys.exit(f'{pc:#x}: the value written to {a:#x} depends on another register')
            out.append((pc,a,ALL,v)); continue
        ones=zeros=ALL; from0=from1=0
        for _,_,w,r in ws: ones&=w; zeros&=~w; from0|=~r; from1|=r
        put,cut=ones&from0&ALL,zeros&from1&ALL
        keep=ALL&~(put|cut)
        if any((w^r)&keep for _,_,w,r in ws): sys.exit(f'{pc:#x}: a bit of {a:#x} is turned over')
        out.append((pc,a,(put|cut)&ALL,put))
    return out
def rust(ops):
    """Runs of whole words at addresses one after the other become one table."""
    ops=[o for o in ops if o[2]]                    # without the writes that put back what was read
    s=[]; i=0
    while i<len(ops):
        _,a,mask,v=ops[i]; n=1
        if mask==ALL:
            while i+n<len(ops) and ops[i+n][1]==a+4*n and ops[i+n][2]==ALL: n+=1
        if n>=4: s.append(f'Table({a:#x}, &[{", ".join(f"{o[3]:#x}" for o in ops[i:i+n])}])')
        else:
            n=1; s.append(f'Write({a:#x}, {v:#x})' if mask==ALL else f'Bits({a:#x}, {mask:#x}, {v:#x})')
        i+=n
    return ',\n'.join(s)
def sensor():
    """The sensor's settings at 0xB1E22, pairs of a register and a value up to 0xFF 0xFF, as they go over I2C."""
    flash=open(TOP+'/dumps/flash.bin','rb').read()[0x200:]
    end=0xb1e22
    while flash[end:end+2]!=b'\xff\xff': end+=2
    return list(zip(flash[0xb1e22:end:2],flash[0xb1e23:end:2]))
def main():
    subprocess.run(['cargo','build','--release','--quiet','--example','record_camera'],cwd=TOP+'/emulator',check=True)
    start=steps('start'); adjust=steps('adjust'); video=[o for o in steps('video') if o[1]>>16==0xd080]
    # The buffers for measurements are the program's: the driver sets them between the two parts
    at=max(i for i,o in enumerate(start) if o[1] in MEASURED_TO and o[3]!=NONE)
    parts=[('START','From the clocks to the measurements of the picture, whose buffers come next',
            [o for o in start[:at] if not(o[1] in MEASURED_TO and o[3]!=NONE)]),
           ('LET_IN','Measurements and flags on, then MIPI. The sensor\'s own settings follow',start[at+1:]),
           ('ADJUST','What the stock firmware sets for the exposure after the first pictures: noise, edges, colour',adjust),
           ('CROP','The middle, 960 x 720, as Video takes it',video)]
    if '--print' in sys.argv:
        for name,_,ops in parts:
            print(name)
            for pc,a,mask,v in ops: print(f'  {pc:06x}  {a:#010x}  '+(f'{v:#x}' if mask==ALL else f'bits {mask:#x} = {v:#x}'))
        return
    s='//! What the stock firmware writes to start the camera input. Made by tools/camera_writes.py: do not edit.\n'
    s+='use super::Step::{self, *};\n'
    for name,what,ops in parts: s+=f'\n/// {what}.\npub(super) const {name}: &[Step] = &[\n{rust(ops)},\n];\n'
    s+='\n/// The image sensor\'s settings, register and value.\npub(super) const SENSOR: &[(u8, u8)] = &[\n'
    s+=',\n'.join(f'({r:#04x}, {v:#04x})' for r,v in sensor())+',\n];\n'
    os.makedirs(os.path.dirname(OUT),exist_ok=True)
    open(OUT,'w').write(s)
    subprocess.run(['rustfmt','--config-path',TOP+'/sdk/rustfmt.toml',OUT],check=True)
if __name__=='__main__': main()
