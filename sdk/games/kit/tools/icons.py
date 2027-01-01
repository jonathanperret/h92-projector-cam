#!/usr/bin/env python3
"""Writes ../src/icons_data.rs: the symbols on the camera's buttons, cut out of a disc, 2 bits a pixel, the leftmost
lowest.
    python3 icons.py          writes the file
    python3 icons.py --show   prints them as text"""
import math,os,sys
N=8   # samples a pixel, each way
def segment(x,y,a,b):
    (ax,ay),(bx,by)=a,b; dx,dy=bx-ax,by-ay
    t=max(0,min(1,((x-ax)*dx+(y-ay)*dy)/(dx*dx+dy*dy)))
    return math.hypot(x-ax-t*dx,y-ay-t*dy)
def lines(*p): return lambda x,y,w: any(segment(x,y,a,b)<w for a,b in zip(p,p[1:]))
def ring(cx,cy,r,gap=0): return lambda x,y,w: abs(math.hypot(x-cx,y-cy)-r)<w and not (y<cy and abs(x-cx)<gap)
def spot(cx,cy,r): return lambda x,y,w: math.hypot(x-cx,y-cy)<r
def either(*s): return lambda x,y,w: any(f(x,y,w) for f in s)
# In units of the disc's radius, y downwards
T=0.52
ICONS=[
 ('Projector',either(lines((-.62,-.42),(.62,-.42)),lines((-.5,-.42),(-.5,.2),(.5,.2),(.5,-.42)),lines((0,.2),(-.34,.62)),lines((0,.2),(.34,.62)))),
 ('Shutter',either(lines((-.6,-.26),(-.6,.44),(.6,.44),(.6,-.26),(.28,-.26),(.18,-.48),(-.18,-.48),(-.28,-.26),(-.6,-.26)),ring(0,.08,.22))),
 ('Left',lines((-T,0),(.3,-T),(.3,T),(-T,0),(.3,-T))),
 ('Right',lines((T,0),(-.3,-T),(-.3,T),(T,0),(-.3,-T))),
 ('Ok',lines((-.5,.02),(-.14,.4),(.52,-.4))),
 ('Power',either(ring(0,.06,.46,.2),lines((0,-.6),(0,-.02)))),
]
def picture(shape,side,stroke):
    r=side/2; out=[]
    for j in range(side):
        row=0
        for i in range(side):
            n=0
            for b in range(N):
                for a in range(N):
                    x,y=(i+(a+.5)/N-r)/r,(j+(b+.5)/N-r)/r
                    n+=math.hypot(x,y)<1 and not (shape and shape(x,y,stroke/side))
            row|=round(n*3/N/N)<<(2*i)
        out.append(row)
    return out
def table(name,kind,rows,pictures):
    s=f'pub static {name}: [[{kind}; {rows}]; {len(pictures)}] = [\n'
    for n,p in pictures: s+=f'    // {n}\n    [\n'+''.join(f'        {v:#0{10 if kind=="u32" else 14}x},\n' for v in p)+'    ],\n'
    return s+'];\n'
def main():
    sizes=[('SMALL','u32',15,1.35),('LARGE','u64',21,1.7)]
    out='//! Written by tools/icons.py: change the drawings there.\n'
    for name,kind,side,stroke in sizes:
        pictures=[(n,picture(f,side,stroke)) for n,f in ICONS]+[('The disc alone',picture(None,side,0))]
        out+=table(name,kind,side,pictures)
        if '--show' in sys.argv:
            for n,p in pictures:
                print(n)
                for v in p: print(''.join(' .o#'[v>>2*i&3]*2 for i in range(side)))
    if '--show' not in sys.argv:
        open(os.path.join(os.path.dirname(os.path.abspath(__file__)),'../src/icons_data.rs'),'w').write(out)
main()
