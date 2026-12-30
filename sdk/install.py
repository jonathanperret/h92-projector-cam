#!/usr/bin/env python3
"""Copies apps, and the data files that they need, to a memory card in this computer.
    python3 install.py CARD FILE...       CARD: the card's folder, such as /Volumes/NO\\ NAME
    python3 install.py CARD doom.elf doom1.wad
    options: --folder GAMES               another folder than APPS
             --replace                    also over other files of the same names
An app, an ELF file as cargo makes it, becomes NAME.ELF, without what only a debugger needs; it takes the place of an older copy. Any other
file is copied as it is, beside the apps, unless another file has its name already. Nothing goes to the card's root folder, where the stock
firmware looks for an update of its own. Nothing is written unless everything fits."""
import os,shutil,struct,sys
def is_app(b): return b[:4]==b'\x7fELF' and b[4:6]==b'\1\1' and b[16:20]==struct.pack('<2H',2,40)
def slim(b):
    """The program and the sections .h92.* of an ELF file, as a new one."""
    if not is_app(b): raise ValueError('no app: not a 32-bit ARM executable')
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
def read(path):
    with open(path,'rb') as f: return f.read()
def prepare(path):
    """The name that a file gets on the card, and its contents there."""
    d=read(path); name=os.path.basename(path); stem,kind=os.path.splitext(name)
    if d[:4]==b'\x7fELF':
        try: return stem.upper()+'.ELF',slim(d)
        except (ValueError,struct.error,StopIteration,IndexError) as e: raise ValueError(str(e) if isinstance(e,ValueError) else 'a damaged ELF file')
    if kind.lower()=='.elf': raise ValueError('not an ELF file, in spite of its name')
    return name,d
def store(folder,name,d):
    """Under another name first, so that a card pulled out too early keeps the old file or gets the new one."""
    new=os.path.join(folder,f'NEW{os.getpid()}.TMP')
    with open(new,'xb') as f:
        try:
            f.write(d); f.flush(); os.fsync(f.fileno()); f.close()
            if read(new)!=d: raise OSError('the card does not keep what is written')
            os.replace(new,os.path.join(folder,name))
        except BaseException:
            f.close(); os.path.exists(new) and os.remove(new)
            raise
def main(a):
    folder='APPS'; over='--replace' in a; a=[x for x in a if x!='--replace']
    if '--folder' in a[:-1]: i=a.index('--folder'); folder=a[i+1].strip('/'); del a[i:i+2]
    if len(a)<2 or any(x.startswith('--') for x in a) or any(p in ('','.','..') for p in folder.split('/')): sys.exit(__doc__)
    card=a[0]; to=os.path.join(card,folder); files={}
    if not os.path.isdir(card): sys.exit(f'{card} is no folder: is the card in the computer?')
    for path in a[1:]:
        try: name,d=prepare(path)
        except (ValueError,OSError) as e: sys.exit(f'{path}: {e}. Nothing was copied.')
        if name.lower() in map(str.lower,files): sys.exit(f'{path}: two files would be {name}. Nothing was copied.')
        files[name]=d
    for name,d in list(files.items()):
        there=os.path.join(to,name)
        if not os.path.lexists(there): continue
        if not os.path.isfile(there): sys.exit(f'{folder}/{name} on the card is no file. Nothing was copied.')
        old=read(there)
        if old==d: print(f'{folder}/{name}: there already'); del files[name]
        elif not over and not (is_app(d) and is_app(old)):
            sys.exit(f'{folder}/{name} on the card is another file: --replace writes over it. Nothing was copied.')
    unit=max(os.statvfs(card).f_frsize,512); need=sum(-(-len(d)//unit)*unit for d in files.values())+unit    # and one for the folder
    free=shutil.disk_usage(card).free
    if files and need>free: sys.exit(f'The card has {free//1024} KB free, and {need//1024} KB are needed. Nothing was copied.')
    try:
        os.makedirs(to,exist_ok=True)
        for name,d in files.items(): store(to,name,d); print(f'{folder}/{name}: {len(d)//1024} KB')
    except OSError as e: sys.exit(f'The card: {e}')
    print('Now eject the card.')
if __name__=='__main__': main(sys.argv[1:])
