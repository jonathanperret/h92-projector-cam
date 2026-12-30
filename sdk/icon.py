#!/usr/bin/env python3
"""Makes the icon of an app, for h92::about!, from a PNG file.
    python3 icon.py PICTURE.png ICON.565
The picture is a square of 32 pixels, or 64 at most and a multiple of 8. Pixels that are more than half transparent stay clear. The file
holds the pixels in rows from the top left corner, 16 bits each (RGB565), low byte first."""
import struct,sys,zlib
CLEAR=0xF81F
def png(b):
    """Width, height, and the pixels as (red, green, blue, alpha)."""
    if b[:8]!=b'\x89PNG\r\n\x1a\n': raise ValueError('no PNG file')
    at,data,palette,alpha=8,b'',b'',b''
    while at<len(b):
        n,kind=struct.unpack_from('>I4s',b,at); d=b[at+8:at+8+n]; at+=12+n
        if kind==b'IHDR': w,h,bits,colour,_,_,laced=struct.unpack('>2I5B',d)
        elif kind==b'PLTE': palette=d
        elif kind==b'tRNS': alpha=d
        elif kind==b'IDAT': data+=d
    if bits!=8 or laced: raise ValueError('save it with 8 bits for each colour, not interlaced')
    n={0:1,2:3,3:1,4:2,6:4}[colour]; data=zlib.decompress(data); before=bytearray(w*n); r=[]
    for y in range(h):
        f=data[y*(w*n+1)]; line=bytearray(data[y*(w*n+1)+1:(y+1)*(w*n+1)])
        for i in range(w*n):
            a,u,c=(line[i-n] if i>=n else 0),before[i],(before[i-n] if i>=n else 0); p=a+u-c
            near=min((abs(p-a),0,a),(abs(p-u),1,u),(abs(p-c),2,c))[2]
            line[i]=(line[i]+(0,a,u,(a+u)//2,near)[f])&255
        before=line
        for x in range(w):
            p=line[x*n:x*n+n]
            if colour==3: r.append((*palette[3*p[0]:3*p[0]+3],alpha[p[0]] if p[0]<len(alpha) else 255))
            else: r.append((*(p[:1]*3 if n<3 else p[:3]),p[-1] if n in (2,4) else 255))
    return w,h,r
def icon(b):
    w,h,pixels=png(b)
    if w!=h or w%8 or w>64: raise ValueError(f'{w} x {h} pixels: it must be a square of 32, or 64 at most and a multiple of 8')
    r=b''
    for red,green,blue,alpha in pixels:
        v=red>>3<<11|green>>2<<5|blue>>3
        r+=struct.pack('<H',CLEAR if alpha<128 else v-1 if v==CLEAR else v)     # magenta itself moves by one step
    return r
if __name__=='__main__':
    if len(sys.argv)!=3: sys.exit(__doc__)
    with open(sys.argv[1],'rb') as f:
        try: d=icon(f.read())
        except ValueError as e: sys.exit(f'{sys.argv[1]}: {e}')
    with open(sys.argv[2],'wb') as f: f.write(d)
