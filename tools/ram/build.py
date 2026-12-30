"""Assembles each .s file here, in examples/ and in ../../emulator/tests/data into a .bin with clang. The code must need no relocation but `bl` in the file.
flash.inc is the common part of flash_rom.s and flash_disk.s.
    python3 tools/ram/build.py"""
import os,struct,subprocess,tempfile
D=os.path.dirname(os.path.abspath(__file__))
def assemble(src):
    with tempfile.TemporaryDirectory() as t:
        o=t+'/o'; subprocess.run(['clang','--target=armv4t-none-eabi','-I',D,'-I',os.path.dirname(src),'-c',src,'-o',o],check=True); e=open(o,'rb').read()
    at,=struct.unpack_from('<I',e,32); size,n,names=struct.unpack_from('<HHH',e,46)
    h=[struct.unpack_from('<10I',e,at+i*size) for i in range(n)]
    name=lambda s:e[h[names][4]+s[0]:].split(b'\0')[0]
    text=next(i for i,s in enumerate(h) if name(s)==b'.text'); s=h[text]; b=bytearray(e[s[4]:s[4]+s[5]])
    for r in h:
        if r[1] not in(4,9) or r[7]!=text: continue
        for o in range(r[4],r[4]+r[5],8):    # clang leaves every `bl` to be linked, even to a label of the same file
            p,info=struct.unpack_from('<2I',e,o); value,_,_,_,where=struct.unpack_from('<IIBBH',e,h[r[6]][4]+16*(info>>8)+4)
            w,=struct.unpack_from('<I',b,p); assert r[1]==9 and info&255==28 and where==text,'relocation that is not a local bl'
            struct.pack_into('<I',b,p,w&0xff000000|(((w&0xffffff)*4+value-p)//4)&0xffffff)
    return bytes(b)+bytes(-len(b)%4)
if __name__=='__main__':
    for d in(D,D+'/examples',os.path.join(D,'../../emulator/tests/data')):
        for f in sorted(os.listdir(d)):
            if f.endswith('.s'): b=assemble(d+'/'+f); open(d+'/'+f[:-1]+'bin','wb').write(b); print(f[:-1]+'bin',len(b),'bytes')
