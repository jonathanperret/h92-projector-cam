#!/usr/bin/env python3
"""Makes ../assets/*.bin and ../src/art.rs: the letters and the pictures of our firmware, smooth, 4 bits a pixel.
    python3 tools/make_art.py Fredoka.ttf [SHEET.png]     needs Pillow; run it only to change a letter size or a drawing
The font is Fredoka, https://github.com/google/fonts/tree/main/ofl/fredoka, under the licence in ../assets/Fredoka-OFL.txt.
The pictures are our own. Those marked VPC were drawn for the owner's vision-print-cam project."""
import math,struct,sys
from pathlib import Path
from PIL import Image,ImageChops,ImageDraw,ImageFont
HERE=Path(__file__).resolve().parent.parent
CHARS=''.join(map(chr,range(32,127)))+'°·×÷ÀÂÄÇÈÉÊËÎÏÔÖÙÛÜßàâäçèéêëîïôöùûü…'
FONTS=(('SMALL',500,15,CHARS),('TEXT',500,20,CHARS),('BIG',600,30,CHARS),('HUGE',600,64,'-0123456789:.'))
N=800
S=N/100
def rr(d,b,r,f=255): d.rounded_rectangle([v*S for v in b],r*S,fill=f)
def el(d,c,r,f=255): d.ellipse([(c[0]-r)*S,(c[1]-r)*S,(c[0]+r)*S,(c[1]+r)*S],fill=f)
def poly(d,p,f=255): d.polygon([(x*S,y*S) for x,y in p],fill=f)
def line(d,p,w,f=255):
    d.line([(x*S,y*S) for x,y in p],fill=f,width=int(w*S),joint='curve')
    for q in p: el(d,q,w/2,f)
def arc(d,c,r,a,b,w,f=255):
    line(d,[(c[0]+r*math.cos(math.radians(t)),c[1]+r*math.sin(math.radians(t))) for t in range(a,b+1,5)],w,f)
# VPC
def camera(d):
    rr(d,(30,14,62,34),7); rr(d,(4,26,96,86),14); el(d,(50,56),23,0); el(d,(50,56),15); el(d,(44,50),4,0); el(d,(82,39),5,0)
def video(d): rr(d,(4,26,66,76),13); poly(d,[(70,44),(96,28),(96,74),(70,58)]); el(d,(21,42),7,0)
def gear(d):
    for k in range(8):
        a=k*math.pi/4; line(d,[(50,50),(50+38*math.cos(a),50+38*math.sin(a))],17)
    el(d,(50,50),33); el(d,(50,50),14,0)
def computer(d): rr(d,(6,10,94,70),10); rr(d,(16,20,84,60),2,0); rr(d,(42,68,58,84),0); rr(d,(24,82,76,92),5)
def apps(d):
    for x,y in ((6,6),(54,6),(6,54)): rr(d,(x,y,x+40,y+40),11)
    el(d,(74,74),22)
def speech(d):
    rr(d,(6,12,94,72),18); poly(d,[(24,68),(20,94),(48,70)])
    for x in (30,50,70): el(d,(x,42),7,0)
def moon(d): el(d,(48,52),42); el(d,(68,36),34,0)
def power(d): el(d,(50,54),42); el(d,(50,54),28,0); rr(d,(38,0,62,48),0,0); line(d,[(50,10),(50,48)],13)
def card(d):
    poly(d,[(34,6),(84,6),(84,94),(16,94),(16,24)])
    for x in (40,52,64): rr(d,(x,14,x+7,34),2,0)
def clock(d): el(d,(50,50),46); el(d,(50,50),34,0); line(d,[(50,50),(50,26)],9); line(d,[(50,50),(68,60)],9)
# Drawn for this camera
def album(d):
    rr(d,(22,6,96,66),9); rr(d,(0,24,82,96),13,0); rr(d,(4,28,78,92),9); el(d,(26,46),8,0)
    poly(d,[(12,84),(36,58),(48,70),(58,60),(72,76),(72,84)],0)
def music(d): line(d,[(36,76),(36,18),(84,10),(84,66)],9); poly(d,[(36,16),(84,8),(84,28),(36,36)]); el(d,(25,77),15); el(d,(73,67),15)
def tools(d):
    line(d,[(30,30),(80,80)],17); el(d,(28,28),24); poly(d,[(28,28),(-6,14),(14,-6)],0); el(d,(24,24),9,0); el(d,(80,80),4,0)
def speaker(d):
    poly(d,[(6,36),(24,36),(48,14),(48,86),(24,64),(6,64)]); arc(d,(48,50),20,-45,45,8); arc(d,(48,50),38,-45,45,8)
def loop(d): arc(d,(50,52),36,-30,250,13); poly(d,[(66,14),(98,26),(72,50)])
def picture(d): rr(d,(6,14,94,86),10); rr(d,(15,23,85,77),3,0); el(d,(34,40),8); poly(d,[(18,75),(42,50),(54,62),(66,50),(82,68),(82,75)])
def info(d): el(d,(50,50),46); el(d,(50,27),8,0); line(d,[(50,48),(50,74)],13,0)
def reset(d): arc(d,(50,52),36,-70,210,13); poly(d,[(34,14),(2,26),(28,50)])
def calendar(d):
    rr(d,(8,16,92,92),10); rr(d,(16,38,84,84),3,0); line(d,[(30,8),(30,26)],9); line(d,[(70,8),(70,26)],9)
    for i in range(3):
        for j in range(2): rr(d,(24+20*i,46+19*j,36+20*i,58+19*j),2)
def beam(d): rr(d,(2,34,36,70),8); poly(d,[(42,44),(96,14),(96,90),(42,60)])
def bolt(d): poly(d,[(60,2),(18,58),(46,58),(38,98),(82,40),(54,40)])
def check(d): line(d,[(16,54),(40,78),(84,26)],17)
def left(d): poly(d,[(74,10),(74,90),(18,50)])
def right(d): poly(d,[(26,10),(26,90),(82,50)])
def back(d): arc(d,(56,58),28,-90,90,13); line(d,[(56,86),(30,86)],13); line(d,[(56,30),(34,30)],13); poly(d,[(36,6),(36,54),(6,30)])
def wrench_hat(d): poly(d,[(50,8),(74,82),(26,82)]); rr(d,(10,80,90,94),5); poly(d,[(41,40),(59,40),(63,54),(37,54)],0)
def nocard(d): card(d); line(d,[(8,8),(92,92)],20,0); line(d,[(8,8),(92,92)],8)
def bye(d): el(d,(50,50),46); arc(d,(32,42),9,10,170,6,0); arc(d,(68,42),9,10,170,6,0); arc(d,(50,56),17,20,160,7,0)
def calculator(d):
    rr(d,(14,4,86,96),11); rr(d,(24,14,76,34),4,0)
    for i in range(3):
        for j in range(3): rr(d,(24+19*i,44+16*j,38+19*i,55+16*j),3,0)
def stopwatch(d): rr(d,(40,0,60,12),4); line(d,[(50,8),(50,20)],9); line(d,[(82,22),(88,28)],9); el(d,(50,58),40); el(d,(50,58),29,0); line(d,[(50,58),(64,42)],9)
def hourglass(d):
    rr(d,(16,2,84,14),5); rr(d,(16,86,84,98),5); poly(d,[(24,14),(76,14),(76,28),(54,50),(76,72),(76,86),(24,86),(24,72),(46,50),(24,28)])
    poly(d,[(33,18),(67,18),(67,27),(33,27)],0); poly(d,[(50,56),(64,71),(36,71)],0)
def rub(d): poly(d,[(4,50),(32,18),(32,82)]); rr(d,(26,18,96,82),10); line(d,[(50,38),(74,62)],9,0); line(d,[(74,38),(50,62)],9,0)
def screen_button(d): rr(d,(6,6,94,18),4); rr(d,(14,14,86,66),3); rr(d,(22,24,78,58),2,0); line(d,[(50,66),(50,78)],8); line(d,[(50,76),(28,94)],8); line(d,[(50,76),(72,94)],8)
def star(d): poly(d,[(50+r*math.sin(k*math.pi/5),53-r*math.cos(k*math.pi/5)) for k in range(10) for r in [50 if k%2==0 else 22]])
def bin_(d):
    rr(d,(36,4,64,20),5); rr(d,(10,14,90,26),5); poly(d,[(18,32),(82,32),(76,96),(24,96)])
    for x in (38,50,62): rr(d,(x-3,42,x+3,86),2,0)
def play(d): poly(d,[(20,6),(20,94),(92,50)])
def pause(d): rr(d,(16,8,42,92),6); rr(d,(58,8,84,92),6)
def update(d): line(d,[(50,8),(50,46)],15); poly(d,[(22,40),(78,40),(50,72)]); line(d,[(10,66),(10,90),(90,90),(90,66)],11)
PICTURES=[('Camera',camera),('Video',video),('Album',album),('Music',music),('Apps',apps),('Tools',tools),('Settings',gear),('Computer',computer),
    ('Language',speech),('Speaker',speaker),('Photo',picture),('Loop',loop),('Moon',moon),('Power',power),('Calendar',calendar),('Clock',clock),('Card',card),
    ('Reset',reset),('Info',info),('Beam',beam),('Bolt',bolt),('Check',check),('Left',left),('Right',right),('Back',back),('Cone',wrench_hat),('NoCard',nocard),('Bye',bye),('Calculator',calculator),
    ('StopWatch',stopwatch),('Hourglass',hourglass),('Rub',rub),('Up',screen_button),('Shutter',camera),('Star',star),('Bin',bin_),('Play',play),('Pause',pause),('Update',update)]
SIZES=(18,26,48)
def pack(im):
    w,h=im.size; px=im.load(); out=bytearray()
    for y in range(h):
        row=[(px[x,y]*15+127)//255 for x in range(w)]+[0]
        out+=bytes(row[x]|row[x+1]<<4 for x in range(0,w,2))
    return bytes(out)
def main():
    ttf=sys.argv[1]
    rs=['//! Made by `tools/make_art.py`: do not edit.','','use crate::draw::{Font, Glyph};','']
    for name,weight,size,chars in FONTS:
        font=ImageFont.truetype(ttf,size); font.set_variation_by_axes([weight,100])
        bits=bytearray(); glyphs=[]
        for c in sorted(chars):
            x0,y0,x1,y1=font.getbbox(c); w,h=max(0,x1-x0),max(0,y1-y0)
            glyphs.append((ord(c),len(bits),w,h,x0,y0,round(font.getlength(c))))
            if w and h:
                im=Image.new('L',(w,h)); ImageDraw.Draw(im).text((-x0,-y0),c,font=font,fill=255); bits+=pack(im)
        assert len(bits)<65536
        (HERE/f'assets/{name.lower()}.bin').write_bytes(bits)
        asc,desc=font.getmetrics()
        rs.append('#[rustfmt::skip] // a table')
        rs.append(f'pub static {name}: Font = Font {{\n    height: {asc+desc},\n    glyphs: &[')
        rs+=[f'        Glyph {{ code: {c}, at: {a}, w: {w}, h: {h}, x: {x}, y: {y}, advance: {v} }},' for c,a,w,h,x,y,v in glyphs]
        rs.append(f'    ],\n    bits: include_bytes!("../assets/{name.lower()}.bin"),\n}};')
    rs+=['','#[derive(Clone, Copy, Debug, PartialEq, Eq)]','pub enum Picture {']+[f'    {n},' for n,_ in PICTURES]+['}','']
    drawn=[]
    for _,f in PICTURES:
        im=Image.new('L',(N,N)); f(ImageDraw.Draw(im)); drawn.append(im)
    for s in SIZES:
        (HERE/f'assets/pictures{s}.bin').write_bytes(b''.join(pack(im.resize((s,s),Image.LANCZOS)) for im in drawn))
        rs.append(f'pub static PICTURES_{s}: &[u8] = include_bytes!("../assets/pictures{s}.bin");')
    (HERE/'src/art.rs').write_text('\n'.join(rs)+'\n')
    if len(sys.argv)>2:
        sheet=Image.new('L',(7*110,-(-len(drawn)//7)*110))
        for i,im in enumerate(drawn): sheet.paste(im.resize((96,96),Image.LANCZOS),(i%7*110+7,i//7*110+7))
        sheet.save(sys.argv[2])
main()
