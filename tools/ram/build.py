"""Assembles each .s file here into a .bin with clang. The code must need no relocation.
    python3 tools/ram/build.py"""
import os,struct,subprocess,tempfile
D=os.path.dirname(os.path.abspath(__file__))
def assemble(src):
    with tempfile.TemporaryDirectory() as t:
        o=t+'/o'; subprocess.run(['clang','--target=armv4t-none-eabi','-c',src,'-o',o],check=True); e=open(o,'rb').read()
    at,=struct.unpack_from('<I',e,32); size,n,names=struct.unpack_from('<HHH',e,46)
    h=[struct.unpack_from('<10I',e,at+i*size) for i in range(n)]
    name=lambda s:e[h[names][4]+s[0]:].split(b'\0')[0]
    assert not any(s[1] in(4,9) and name(s).endswith(b'.text') for s in h),'relocations'
    s=next(s for s in h if name(s)==b'.text'); b=e[s[4]:s[4]+s[5]]
    return b+bytes(-len(b)%4)
if __name__=='__main__':
    for f in sorted(os.listdir(D)):
        if f.endswith('.s'): b=assemble(D+'/'+f); open(D+'/'+f[:-1]+'bin','wb').write(b); print(f[:-1]+'bin',len(b),'bytes')
