#!/usr/bin/env python3
"""Builds the test cartridge from rom.c:
    python3 gba/test/build.py        makes gba/build/test.gba"""
import os,subprocess,sys
HERE=os.path.dirname(os.path.abspath(__file__)); GBA=os.path.dirname(HERE)
sys.path.insert(0,os.path.dirname(GBA)+'/sdk/h92-c')
import build as c

def main():
    work=GBA+'/build'; out=work+'/test.gba'; os.makedirs(work,exist_ok=True)
    flags=['-mthumb','-fno-builtin','-ffreestanding','-Wall','-Wextra']
    if not c.compile(HERE+'/rom.c',work+'/rom.o',flags): return 1
    if subprocess.run([c.linker(),'-flavor','gnu','--oformat','binary','-T',HERE+'/rom.x','-o',out,work+'/rom.o']).returncode: return 1
    print(os.path.relpath(out)); return 0
if __name__=='__main__': sys.exit(main())
