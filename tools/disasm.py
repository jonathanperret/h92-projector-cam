"""Disassemble the H92 dumps (needs capstone). Mirrors the K27 tool.
    disasm.py rom START END        BootROM, Thumb, addresses without the 0xF0000000
    disasm.py fw  START END        firmware, ARM, address = offset in flash.bin - 0x200
    disasm.py refs ADDR            firmware instructions and words that refer to ADDR
    disasm.py callers ADDR         firmware branches (b/bl) to ADDR
    disasm.py str SUBSTR           flash offsets of printable strings containing SUBSTR
The firmware image is loaded to 0x20000000 and runs mirrored at 0; code address = file offset - 0x200."""
import os,re,struct,sys
import capstone as C
D=os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))),'dumps')
ROM=open(D+'/bootrom.bin','rb').read(); FLASH=open(D+'/flash.bin','rb').read()
FWSIZE=struct.unpack_from('<I',FLASH,0x10)[0]           # size field in the SPII header
FW=FLASH[0x200:0x200+FWSIZE]                              # code addr = file offset - 0x200
def text(d,a):
    m=re.match(rb'[\x20-\x7e\r\n]{4,80}',d[a:a+80]) if 0<=a<len(d) else None
    return repr(m.group().decode()) if m else ''
def lines(d,a,b,base=0,thumb=False):
    k=C.Cs(C.CS_ARCH_ARM,C.CS_MODE_THUMB if thumb else C.CS_MODE_ARM); k.skipdata=True; pc=4 if thumb else 8
    for i in k.disasm(d[a:b],base+a):
        at=i.address-base; here=(at+pc)&~3; x=''
        if i.mnemonic.startswith('ldr') and '[pc' in i.op_str:
            m=re.search(r'#(-?0x[0-9a-f]+|-?\d+)\]',i.op_str); o=here+(int(m.group(1),0) if m else 0)
            if 0<=o<=len(d)-4: v=struct.unpack_from('<I',d,o)[0]; x=f'; ={v:#x} {text(d,v-base)}'
        elif i.mnemonic=='adr':
            v=here+int(i.op_str.split('#')[1],0); x=f'; &{v+base:#x} {text(d,v)}'
        else:
            m=re.match(r'\w+, pc, #(0x[0-9a-f]+|\d+)(?:, #(\d+))?$',i.op_str)
            if i.mnemonic in('add','sub') and m:
                n=int(m.group(1),0); r=int(m.group(2) or 0); n=((n>>r)|(n<<(32-r)))&0xffffffff if r else n
                v=here+(n if i.mnemonic=='add' else -n); x=f'; &{v+base:#x} {text(d,v)}'
        yield at,f'{at:06x}  {i.mnemonic} {i.op_str} {x}'.rstrip()
def callers(t):
    for a in range(0,len(FW)-3,4):
        w=struct.unpack_from('<I',FW,a)[0]
        if w>>28<15 and (w>>24)&15 in(10,11):
            o=w&0xffffff; o-=(o>>23)<<24
            if a+8+o*4==t: yield f'{a:06x}  {"bl" if w>>24&1 else "b"}'
def strings(sub):
    sub=sub.encode()
    for m in re.finditer(rb'[\x20-\x7e]{4,100}',FLASH):
        if sub in m.group(): yield f'{m.start():#08x}  (code {m.start()-0x200:#x})  {m.group().decode()!r}'
if __name__=='__main__':
    if len(sys.argv)<3: sys.exit(__doc__)
    what=sys.argv[1]
    if what=='str': r=strings(sys.argv[2])
    else:
        n=[int(x,16) for x in sys.argv[2:]]
        if what=='rom': r=(l for _,l in lines(ROM,*n,base=0xF0000000,thumb=True))
        elif what=='fw': r=(l for _,l in lines(FW,*n))
        elif what=='callers': r=callers(n[0])
        elif what=='refs': r=(l for _,l in lines(FW,0,len(FW)) if f'={n[0]:#x}' in l.split() or f'&{n[0]:#x}' in l.split())
        else: sys.exit(__doc__)
    print(*r,sep='\n')
