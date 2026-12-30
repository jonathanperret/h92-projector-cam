#!/usr/bin/env python3
"""Copies apps to a memory card in this computer, for the launcher.
    python3 install.py CARD APP...        CARD: the card's folder, such as /Volumes/NO\\ NAME
    python3 install.py CARD --folder GAMES APP...
APP is an ELF file as cargo makes it. It goes to the folder APPS of the card as NAME.ELF, without what only a debugger needs. Nothing
goes to the card's root folder, where the stock firmware looks for an update of its own."""
import os,struct,sys
def slim(b):
    """The program and the sections .h92.* of an ELF file, as a new one."""
    if b[:4]!=b'\x7fELF' or b[4:6]!=b'\1\1' or struct.unpack_from('<2H',b,16)!=(2,40): raise ValueError('no app: not a 32-bit ARM executable')
    entry,programs,sections,flags=struct.unpack_from('<4I',b,24); count=struct.unpack_from('<H',b,44)[0]; n,names=struct.unpack_from('<2H',b,48)
    load=[h for h in (struct.unpack_from('<8I',b,programs+32*i) for i in range(count)) if h[0]==1]
    head=[struct.unpack_from('<10I',b,sections+40*i) for i in range(n)]
    out=bytearray(52+32*len(load)); place=[]
    for i,h in enumerate(load):
        out+=bytes(-len(out)%4); place.append((h[1],h[4],len(out)))
        struct.pack_into('<8I',out,52+32*i,h[0],len(out),*h[2:7],4); out+=b[h[1]:h[1]+h[4]]
    text=b'\0'; kept=[(0,)*10]
    for h in head:
        at=head[names][4]+h[0]; name=b[at:b.index(b'\0',at)]
        if not name.startswith(b'.h92.'): continue
        where=next(new+h[4]-old for old,size,new in place if old<=h[4] and h[4]+h[5]<=old+size)     # they are part of the program
        kept.append((len(text),*h[1:4],where,*h[5:])); text+=name+b'\0'
    kept.append((len(text),3,0,0,len(out),len(text)+10,0,0,1,0)); out+=text+b'.shstrtab\0'
    out+=bytes(-len(out)%4); table=len(out)
    for h in kept: out+=struct.pack('<10I',*h)
    struct.pack_into('<16s2H5I6H',out,0,b[:16],2,40,1,entry,52,table,flags,52,32,len(load),40,len(kept),len(kept)-1)
    return bytes(out)
def main(a):
    folder='APPS'
    if '--folder' in a: i=a.index('--folder'); folder=a[i+1].strip('/'); del a[i:i+2]
    if len(a)<2 or not folder or folder in ('.','..'): sys.exit(__doc__)
    card,apps=a[0],a[1:]
    if not os.path.isdir(card): sys.exit(f'{card} is no folder: is the card in the computer?')
    files=[]
    for app in apps:
        with open(app,'rb') as f:
            try: files.append((os.path.splitext(os.path.basename(app))[0].upper()+'.ELF',slim(f.read())))
            except (ValueError,struct.error,StopIteration) as e: sys.exit(f'{app}: {e or "damaged"}')
    to=os.path.join(card,folder); os.makedirs(to,exist_ok=True)
    for name,d in files:
        with open(os.path.join(to,name),'wb') as f: f.write(d); f.flush(); os.fsync(f.fileno())
        print(f'{folder}/{name}: {len(d)//1024} KB')
    print('Now eject the card.')
if __name__=='__main__': main(sys.argv[1:])
