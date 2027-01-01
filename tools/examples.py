"""Runs the examples of docs/hardware/examples.md (ram/examples/) from the camera's RAM and prints what they find. Disk mode, patched firmware, broker running.
    python3 tools/examples.py [NAME ...]     clock timer loop adc dma rtc square turn refresh lines sprite invalidate; all of them if none is named
                                             sensor, projector, backlight, alternate, tone, handler, pace, rtcbits and timers run only if named
                                             cache, cost, replace and extrtc likewise, and what the first three left open: single tags counters cost2 buffer window sram writeback flashcache lock readahead readahead2
    python3 tools/examples.py --owner-there NAME     panel irqs alarmflags pllen wake wakeoff: could freeze the camera or switch it off, so only when the owner is there
    python3 tools/examples.py extrtc --save=FILE       keeps the registers of the power unit in a new file
    python3 tools/examples.py extrtc --compare=FILE    compares them with those of a file
    python3 tools/examples.py --look         only reads: the state of the camera and where the code would go
The code and the pointer are put back (see run_ram.py). Does not touch the flash."""
import json,os,struct,sys,time
import run_ram,screen
RATE={2:32768,3:8192,4:4096}
def ask(c,arg=0):
    if not 0<=arg<1<<24: raise ValueError('the first byte of the argument must be 0: others are flash operations of flash.inc')
    d=c.xfer(b'\xf1\xf1'+struct.pack('>I',arg).ljust(12,b'\0')+b'GP',32)
    assert len(d)==32 and d[:4]==b'H92E','answer '+d.hex(' ')
    return struct.unpack('<7I',d[4:])
def clock(c,at):
    for s,hz in RATE.items():
        r=ask(c,s); assert r[0]==1,r
        pll=(18*(r[3]&63)+54)/4
        print(f'source {s}: {r[1]} ticks in {r[2]*256} cycles; R_SYSTEM_PLLEN {r[3]:#x}: {pll} MHz, so {pll*1e6*r[1]/r[2]/256:.0f} Hz ({hz} expected)')
def timer(c,at):
    r=ask(c); assert r[0]==1,r
    print(f'count after a start {r[1]:#x} (preload 0x8000, count was 0x1234); 0x12345678 reads back {r[2]:#x} in the count, preload 0x87654321 reads back {r[3]:#x}')
def loop(c,at):
    code=c.read(at,64); same=c.read(at|0xa0000000,64)==code; print(f'the code is also at {at|0xa0000000:#x}: {same}'); assert same
    for n in(100,1000):
        r=ask(c,n); assert r[0]==1,r
        print(f'{n} turns: {r[1]} cycles with the cache, {r[2]} without; R_CACHE_CTRL {r[3]:#x}')
def adc(c,at):
    v=[]
    for _ in range(20): r=ask(c); assert r[0]==1,r; v.append(r[1])
    print(f'values {v}; R_ADC_MADC_CTRL {r[2]:#x} before, {r[3]:#x} after; R_SYSTEM_POWER_CTRL1 {r[4]:#x}')
def dma(c,at):
    for ch in(3,4):
        r=ask(c,ch); print(f'channel {ch}: '+{0:'in use',1:'done',2:'does not end'}[r[0]]+f'; of 64 words {r[1]} copied as last written, {r[2]} as first written; {r[3]} read wrong through the cache; R_DMA_INT {r[4]:#x} after {r[5]} reads')
        if ch==3: assert r[0]==1,r
def rtc(c,at):
    f=lambda r:r[1]*3600+r[2]*60+r[3]
    a=ask(c); t=time.time(); time.sleep(5); b=ask(c); t=time.time()-t
    for r in(a,b): assert r[0]==1,r; print(f'{r[1]:02}:{r[2]:02}:{r[3]:02}; R_RTC_CTRL {r[4]:#x}, R_RTC_BUSY {r[5]:#x}')
    print(f'{(f(b)-f(a))%86400} s for {t:.1f} s of the computer')
def square(c,at):
    fb=run_ram.word(c,screen.FRAME)&0x7fffff
    assert run_ram.word(c,run_ram.HEAP+4)<=fb<=0x800000-screen.SIZE and not any(a<fb+screen.SIZE and fb<b for a,b in run_ram.gaps(c)),f'framebuffer {fb:#x} is not in a used part of the heap'
    assert run_ram.word(c,screen.SENDING)==0,'the firmware is drawing: not touched'
    p=fb+(160*240+120)*2&~3; old=c.read(p,4)
    for want in(bytes(255-b for b in old),old):
        r=ask(c); assert r[0]==1 and r[1]&0x7fffff==fb,r
        now=c.read(p,4); print(f'pixels 0x{now[::-1].hex()}; sent in {r[2]*256} cycles; bit 0 of R_TFT2_CTRL down after {r[3]*256}'); assert now==want
        time.sleep(1)
# What the sensor example may change, with the bits compared after it; then what it only reads, with the values of the stock firmware in the emulator
SENSOR={0xc00b0000:0x2f,0xc00b0004:0xf0,0xc00b0010:~0,0xc00b0014:~0,0xc00b0018:~0,0xd0000008:~0,0xd000000c:~0,0xd0500244:~0,0xd0f00000:~0,0xd0f00004:~0}
AROUND={0xc0000024:None,0xc0000028:0xf,0xc000002c:0xf,0xc0000064:None,0xc0000068:None,0xc000006c:None,0xc0000108:0x1000200,0xc000010c:0x400000,0xd0000010:0x7fff,0xd0000014:0xefff,0xd000001c:0x8008,0xd0000050:0x1a,0xd0000058:None,0xd00000e0:0x193e}
def sensor(c,at):
    regs=lambda:[run_ram.word(c,a)&m for a,m in SENSOR.items()]
    before=regs(); print('before: '+', '.join(f'{a:#x} = {v:#x}' for a,v in zip(SENSOR,before)))
    w=run_ram.word(c,0xbca18); print(f"  the stock firmware's I2C state, 0xBCA18: {w&255} time-outs, a transfer under way {w>>14&1}, an acknowledge was missing since the start {w>>8&1}")
    b=dict(zip(SENSOR,before)); after=dict(b); on=b[0xd0000008]&0x19==0x19 and b[0xd000000c]&0x2900==0x2900 and b[0xd0500244]&0x4800==0x4800 and b[0xd0f00000]&1
    if b[0xc00b0018]&1: after|={0xc00b0000:2,0xc00b0004:0x90,0xc00b0018:b[0xc00b0018]&~0x80}; print('  the I2C is set up: it will be left as the stock firmware leaves it after its own reads, with the queue off')
    after=list(after.values())
    for a,want in AROUND.items():
        v=run_ram.word(c,a); print(f'  {a:#x} = {v:#x}'+('' if want in(None,v) else f', but {want:#x} in the emulator'))
    for arg,what in((0,'everything already' if on else 'nothing more'),(1,'the clock'),(3,"the clock and the image processor's input"),(7,"the clock, the image processor's input and MIPI")):
        r=ask(c,arg); v=[r[1]>>s&255 for s in(0,8,16)]; w=r[2]
        print(f'with {what} on: '+{0:'the I2C or IOC4 is not as expected, nothing done',1:'all acknowledged',2:'an acknowledge is missing',3:'a step did not end, as may happen after a missing acknowledge, or the stock firmware took the I2C'}[r[0]])
        for i in range(3):
            f=w>>8*i&255; print(f'  register {9+i:#04x}: {v[i]:#04x}; acknowledged: address {f&1}, number {f>>1&1}, address to read {f>>2&1}; '+('a step did not end; ' if f&8 else '')+f'tries {f>>4}')
        print(f'  R_I2C_ICSR after the first byte {w>>24:#x}; IOC4 {r[3]&15:#06b}; IOB5, IOB4 before {r[3]>>4&3:#04b}, after {r[3]>>6&3:#04b}; R_SYSTEM_CTRL {r[4]:#x}, R_SYSTEM_MIPI_CTRL {r[5]:#x}, R_CSI_TG_CTRL1 {r[6]:#x}')
        now=regs(); assert now==(before if r[0]==0 else after),'not put back: '+' '.join(map(hex,now))
        if v[1:]==[0x08,0x48]: print('  0x08 0x48 is the number of the JX-H63P')
        if r[0]==1: return
        if on: break
    raise AssertionError('the sensor did not acknowledge everything')
PORT_C=(0xc0000044,0xc0000048,0xc000004c)    # output, direction, attribute; IOC6, bit 6, is the projector's
REFUSED={0x10:'unknown argument',0x11:'IOC6 is not a plain output at 0',0x12:'timer D or the CPU clock is not as expected',0x13:'interrupts or the change of task are off, or the camera has just started'}
def projector(c,at):
    print('WARNING: this switches the projector on, for 0.2 s, then 3 s later for 1 s. Do not look into its lens. Watch the lamp and the fan; if the lamp stays on, switch the camera off at once')
    port=lambda:[run_ram.word(c,a) for a in PORT_C]
    before=port(); print('before: '+', '.join(f'{a:#x} = {v:#x}' for a,v in zip(PORT_C,before)))
    assert [v>>6&1 for v in before]==[0,1,1],'IOC6 is not a plain output at 0: nothing done'
    try:
        for arg,s in((1,0.2),(2,1)):
            if arg==2: time.sleep(3)
            r=ask(c,arg); assert r[0] in(1,2,3),'nothing done: '+REFUSED.get(r[0],hex(r[0]))
            t=(r[6]&0xffffff)*256/144e6
            print(f'{s} s: on for {t:.4f} s, {r[6]>>24} ticks, ended by '+{1:'timer D',2:'the ticks',3:'the number of turns'}[r[0]]+f'; before {r[1]:#x}, {r[2]:#x}, {r[3]:#x}; IOC6 while on: output {r[4]>>22&1}, level {r[4]>>6&1}; after: output {r[5]>>22&1}, level {r[5]>>6&1}')
            now=port(); assert not now[0]&0x40,'IOC6 IS STILL 1'
            # but IOC5, the screen's light: the stock firmware may switch it meanwhile
            assert [v&~0x20 for v in now]==[v&~0x20 for v in before],'not as before: '+' '.join(map(hex,now))
            assert r[4]>>22&1 and not r[5]>>6&1,'IOC6 did not follow'
            assert r[0]==1 and abs(t/s-1)<0.05,'the time is not as expected'
    except BaseException: print('if the lamp is on, switch the camera off now'); raise
def backlight(c,at):
    def light(on):
        r=ask(c,1+on); assert r[0]==1,'nothing done: '+{0x10:'unknown argument',0x11:'IOC5 is not a plain output'}.get(r[0],hex(r[0]))
        print(f'IOC5 = {on}: output {r[1]:#x} before, {r[4]:#x} after; the pin reads {r[5]>>5&1}'); assert r[4]>>5&1==on,'IOC5 did not follow'
        return r
    assert run_ram.word(c,PORT_C[0])>>5&1,'the screen is dark already: press a button first'
    print('watch the screen: dark for 2 s, three times')
    try:
        for i in range(3):
            if i: time.sleep(2)
            light(0); time.sleep(2); light(1)
    finally:
        light(1)
def alternate(c,at):
    def light(which):
        r=ask(c,which); assert r[0]==1,'nothing done: '+{0x10:'unknown argument',0x11:'IOC5 or IOC6 is not a plain output'}.get(r[0],hex(r[0]))
        print(['','screen','projector','both'][which]+f': output {r[1]:#x} before, {r[4]:#x} after'); assert r[4]>>5&3==which,'the pins did not follow'
    before=run_ram.word(c,PORT_C[0])>>5&3
    print('WARNING: this switches the projector on and off. Do not look into its lens. The screen and the projection take turns, 2 s each, five times')
    try:
        for i in range(5):
            for which in(1,2): light(which); time.sleep(2)
    finally:
        light(before or 1)
TURNED=('a quarter to the right','half a turn','a quarter to the left','mirrored','flipped','lines and columns exchanged','the same, half a turn on')
def turn(c,at):
    W,H=32,16
    assert any(a+0x10000<=0x700000 and b>=0x7ff000 for a,b in run_ram.gaps(c)),'the memory from 0x700000 on is not free'
    regs=lambda:[run_ram.word(c,0xc0240000+o) for o in(0,4,8,12,16,0x20)]
    before=regs()
    for m,(name,(w,f)) in enumerate(zip(TURNED,((H,lambda x,y:(y,H-1-x)),(W,lambda x,y:(W-1-x,H-1-y)),(H,lambda x,y:(W-1-y,x)),(W,lambda x,y:(W-1-x,y)),(W,lambda x,y:(x,H-1-y)),(H,lambda x,y:(y,x)),(H,lambda x,y:(W-1-y,H-1-x))))):
        r=ask(c,0x12800|m); assert r[0]==1,'result '+hex(r[0])
        p=struct.unpack('<576H',c.read(0xa0000000+r[2],1152))
        want=[0x100+f(i%w,i//w)[1]*W+f(i%w,i//w)[0] for i in range(W*H)]+[0xffff]*64
        print(f'mode {m}: {r[3]*256} cycles; '+(name if list(p)==want else 'NOT '+name)); assert list(p)==want and regs()==before
UNIT=256/144e6    # the time unit of refresh and tone, in seconds
COMMON={0x10:'unknown argument',0x12:'timer D, the CPU clock or, for tone, timer 4 or the sound output is not as expected',0x13:'interrupts or the change of task are off, or the camera has just started'}
# Compared after refresh, without the flags: line 0, the two interrupts that it masks, the display's control and interrupts; its two TE registers, of which the stock firmware writes neither, are only printed
REFRESH={0xd0100020:0x3f,0xd0100030:1<<26|1<<5,0xd05002c0:~0,0xd0500188:~0}
def refresh(c,at):
    regs=lambda:[run_ram.word(c,a)&m for a,m in REFRESH.items()]
    before=regs(); print('before: '+', '.join(f'{a:#x} = {v:#x}' for a,v in zip(REFRESH,before))+f'; R_TFT_TE_CTRL {run_ram.word(c,0xd0500180):#x}, R_TFT_TE_HS_WIDTH {run_ram.word(c,0xd0500184):#x}')
    def go(arg):
        r=ask(c,arg); now=regs(); assert now==before,'not put back: '+' '.join(map(hex,now))
        assert r[0] in(1,2),'nothing done: '+(COMMON|{0x11:'the display, the line or their interrupts are not as expected',0x14:"the stock firmware's picture did not end"}).get(r[0],hex(r[0]))
        return r
    ms=lambda n:n*UNIT*1e3
    r=go(1); n,close=r[1]&0xffff,r[1]>>16; print(f'external line 0: {n} edges in {ms(r[2]):.3f} ms'+(' (time ran out)' if r[0]==2 else ''))
    if n>1: print(f'  period {ms(r[2])/(n-1):.4f} ms on average, {(n-1)/(r[2]*UNIT):.3f} Hz'+(f'; {ms(r[3]&0xffff):.4f} to {ms(r[3]>>16):.4f} ms in the {close} periods timed within 28 us' if close else '; none timed within 28 us'))
    for pin,s,high in((12,0,r[5]),(13,16,r[6])): print(f'  IOC{pin}: at 1 just after {r[4]>>s&255} of the edges, rose {r[4]>>s+8&255} times, was at 1 for {ms(high):.3f} ms in all')
    q=go(2); rises=q[3]>>16; at_=[t for t in(q[2]&0xffff,q[2]>>16,q[3]&0xffff) if t]
    print(f'a second start {ms(q[1]&0xffff):.3f} ms after the first: bit 19 of R_PPU_IRQ_STATUS rose {rises} times in 60 ms, at '+(', '.join(f'{ms(t):.3f}' for t in at_) or '-')+f' ms (looks {ms(q[1]>>16):.3f} ms apart at most)')
    print(f'  new bits of it after the second start {q[4]:#x}; R_TFT2_CTRL after each start {q[5]&0xffff:#x}, {q[5]>>16:#x}; the picture after that took {ms(q[6]):.3f} ms'+(' (time ran out)' if q[0]==2 else ''))
    assert n>1 and r[0]==1,'external line 0 is slow or silent'
    assert q[0]==1,'a picture was not sent'
def lines(c,at):
    regs=lambda:[run_ram.word(c,a)&m for a,m in {0xd0100020:0x3f,0xd0100030:1<<26,0xd0100054:3<<10}.items()]
    before=regs(); four=lambda w:struct.unpack('4B',struct.pack('<I',w)); found=[]
    for arg in(1,2):
        r=ask(c,arg); now=regs(); assert now==before,'not put back: '+' '.join(map(hex,now))
        assert r[0] in(1,2),'nothing done: '+(COMMON|{0x11:'the lines or their interrupts are not as expected'}).get(r[0],hex(r[0]))
        *n,on=four(r[1]); print(f'edge bits {2-arg} for lines 1 and 2, R_INT_KECON {on:#x}, {r[5]*UNIT*1e3:.1f} ms'+(' (time ran out)' if r[0]==2 else ''))
        print('  rises and falls of IOC12, then of IOC13: '+' '.join(map(str,four(r[2]))))
        for i,w in enumerate((r[6],r[3],r[4])): print(f'  line {i}: {n[i]} flags, of which with each of those: '+' '.join(map(str,four(w))))
        assert r[0]==1 and n[0]>5 and on==(before[0]&0xf|6|(0x30 if arg==1 else 0)),'not as expected'
        found+=n[1:]
    print('lines 1 and 2 stay silent' if not any(found) else 'line 1 follows IOC13, as seen before' if found[0] and found[2] and not found[1] and not found[3] else 'not as seen before')
def handler(c,at):
    regs=lambda:[run_ram.word(c,a)&m for a,m in {0xd0100020:0x2f,0xd0100030:1<<26,0xd0100054:3<<10,0xbca10:~0,0xbca70:~0}.items()]
    before=regs(); r=ask(c,1); now=regs(); assert now==before,'not put back: '+' '.join(map(hex,now))
    assert r[0] in(1,2),'nothing done: '+(COMMON|{0x11:'the lines, their interrupts or the stock firmware\'s tables are not as expected'}).get(r[0],hex(r[0]))
    print(f'{r[1]} interrupts of line 1 in {r[5]*UNIT*1e3:.1f} ms, {r[2]} with IOC13 at 1, {r[4]} not in interrupt mode; {r[3]} rises of IOC13 seen; R_INT_KECON {r[6]:#x}')
    assert r[0]==1 and abs(r[1]-r[3])<=1 and r[2]==r[1]>5,'not one interrupt for each rise'
SETTINGS=((0x0f,2),(0x17,2),(0x1f,2),(0x3f,2),(0x0f,0x0a),(0x0f,0x1f),(0x3f,0x1f))    # of command 0xB1; the first is the stock firmware's. Not below them: the screen went dim during such a test (docs/hardware/camera/screen.md)
def pace(c,at):
    def go(arg):
        r=ask(c,arg); assert r[0]==1,'nothing done: '+(COMMON|{2:'time ran out',0x11:'the pins or the display are not as expected'}).get(r[0],hex(r[0]))
        return r
    def put(h,v):
        r=go(0x10000|h<<8|v); assert r[1:4]==(11,0,0x2c),f'{r[2]} of {r[1]} bytes not seen on the pins, the last as {r[3]:#x}'
    def rates():
        r=go(0); f=[(n-1)/(t*UNIT) if n>1 else 0 for n,t in((r[1],r[2]),(r[3],r[4]))]
        assert min(f)>20,f'a panel is silent: {r}'
        return f
    print('before: screen {:.3f} Hz, projector {:.3f} Hz'.format(*rates()))
    try:
        for h,v in SETTINGS:
            put(h,v); time.sleep(.5); a,b=rates(); print(f'0xB1 {h:#04x} {v:#04x} 0x04: screen {a:.3f} Hz, {1e3/a:.3f} ms; projector {b:.3f} Hz, {1e3/b:.3f} ms',flush=True); time.sleep(1)
    finally:
        put(*SETTINGS[0]); time.sleep(.5); print('stock values again: screen {:.3f} Hz, projector {:.3f} Hz'.format(*rates()))
# Compared after rtcbits: control, interrupts and alarm of the real-time clock; its interrupt, 0x11
RTC={0xc0040050:~0,0xc0040058:~0,0xc0040010:~0,0xc0040014:~0,0xc0040018:~0,0xd0100054:1<<15}
def rtcbits(c,at):
    regs=lambda:[run_ram.word(c,a)&m for a,m in RTC.items()]
    day=lambda p:(p>>16)*3600+(p>>8&255)*60+(p&255); hms=lambda p:f'{p>>16:02}:{p>>8&255:02}:{p&255:02}'
    def go(arg,ok=(1,2)):
        r=ask(c,arg); assert r[0] in ok,'nothing done: '+(COMMON|{2:'time ran out',3:'the clock stayed busy, or midnight went by',4:"the stock firmware's copy of the time does not agree",0x11:'the clock is not as expected, its two times differ, midnight is near, or a start is missing or was not put back'}).get(r[0],hex(r[0]))
        return r
    def since(a,b):    # seconds between two moments: the ticks tell how often the 16 bits of timer D went round
        d=(b[1]-a[1])&0xffff; return (d+65536*round(((b[0]-a[0])*5625-d)/65536))*UNIT
    def edge():
        for _ in range(6):
            r=go(0x10000)
            if r[0]==1 and since(r[5:7],r[1:3])<.01: return r
        raise AssertionError('the seconds do not change')
    def start(bit):
        while go(0x10000)[3]&255>40: time.sleep(1)    # the write adds 10 seconds within the minute
        for _ in range(4):
            r=go(0x20000|bit)
            if r[0]==1: return r
        raise AssertionError('no new second came')
    def watch(a,s):    # the changes of the time in s seconds after the moment a: when, how exactly known, from, to
        found=[]
        while True:
            r=go(0x10000); t=since(a,r[1:3])
            if r[0]==1: found.append((t,since(r[5:7],r[1:3]),r[4],r[3])); print(f'  {hms(r[4])} became {hms(r[3])} after {t:.4f} s'+(f', up to {found[-1][1]:.4f} s earlier' if found[-1][1]>.001 else ''))
            if t>s: return found
    def back():
        for _ in range(5):
            r=go(0x40000,(1,2,3,4,0x11))
            if r[0]==0x11: print('  nothing to put back'); return
            if r[0]==1: break
        else: raise AssertionError(f'NOT PUT BACK, result {r[0]}: switching the camera off and on sets its clock again')
        print(f'  put back: {hms(r[1])} once R_RTC_CTRL was back, {hms(r[2])} before the correction, {hms(r[3])} expected, {hms(r[4])} after; written: '+{0:'nothing',1:'the clock',2:"the stock firmware's copy",3:"the clock and the stock firmware's copy"}[r[6]])
        assert day(r[4])-day(r[3]) in(0,1),'the time was not put back'
    def test(bit,then):
        try: return then(start(bit))
        finally: back()    # also when an answer was lost
    before=regs(); print('before: '+', '.join(f'{a:#x} = {v:#x}' for a,v in zip(RTC,before)))
    first=edge(); print(f'the time: {hms(first[3])}')
    def bits(r):
        print(f'  R_RTC_CTRL {r[5]:#x}, R_RTC_BUSY {r[6]:#x}; {hms(r[3])}, then {hms(r[4])} just after')
        f=watch(r[1:3],1.3); return any(day(b)==day(a)+1 and .9<t<1.3 for t,_,a,b in f),bool(f)
    result={}
    for bit in(0,0x8000,0x200):
        print(f'bit {bit.bit_length()-1} of R_RTC_CTRL at 0:' if bit else 'R_RTC_CTRL as it is:'); moves,other=result[bit]=test(bit,bits)
        print('  the seconds go on' if moves else '  the time changes, but not as usual' if other else '  the seconds stand still')
        assert bit or moves,'the clock does not run as expected'
    def written(n):
        def then(r):
            for _ in range(9):    # it waits 0.55 s at most, and answers 2 at once if there is more to wait
                w=go(0x30000|n)
                if w[0]==1: break
                time.sleep(.05)
            else: raise AssertionError('time ran out')
            d=since(r[1:3],w[1:3]); print(f'  written {d:.4f} s after a new second: {hms(w[4])} became {hms(w[5])}; R_RTC_BUSY {w[6]:#x}, bit 15 at 1 for {w[3]*UNIT*1e6:.0f} us at most')
            f=watch(w[1:3],1.4); assert f,'no change after the write'
            t=f[0][0]; print('  a new second starts with the write' if abs(t-1)<.05 else '  the second goes on as before' if abs(t+d-1)<.05 else '  neither a new second nor the old one')
        return then
    for n in(30,70):
        print(f'the seconds written {n/100} s after a new second:'); test(0,written(n))
    last=edge(); lost=since(first[1:3],last[1:3])-(day(last[3])-day(first[3]))
    print(f'the time: {hms(last[3])}; the clock '+('lost' if lost>=0 else 'gained')+f' {abs(lost):.3f} s in all')
    p=c.read(0xccb50,8); print(f"the stock firmware's copy: {p[2]:02}:{p[3]:02}:{p[4]:02}")
    assert p[2]*3600+p[3]*60+p[4]-day(last[3]) in(0,1),"the stock firmware's copy is not right"
    now=regs(); assert now==before,'not put back: '+' '.join(map(hex,now))
    assert abs(lost)<1.05,'the clock is off by more than a second'
SOURCE_B=('2048 Hz','1024 Hz','256 Hz','time base B','time base A','0','1','external input B')    # the Generalplus SDK's names
RAISED=(0x1c,0x18,0x17)    # the IRQs of timers F, G, H
def timers_ask(c):
    # Not compared: the counts of the timers, which a start changes, and their overflow flags
    regs=lambda:[run_ram.word(c,a)&m for a,m in ({0xc00200a0+i*0x20+o:m for i in range(3) for o,m in((0,0x7fff),(8,~0))}|{0xc0030000:0x7fff,0xc0030004:0x7fff,0xd0100030:1<<30,0xd0100054:0x1310}).items()]
    before=regs(); ms=lambda n:n*UNIT*1e3
    def go(arg):
        r=ask(c,arg); now=regs(); assert now==before,'not put back: '+' '.join(map(hex,now))
        assert r[0] in(1,2),'nothing done: '+(COMMON|{0x11:'timers F to H, time bases A and B or their interrupts are not as expected'}).get(r[0],hex(r[0]))
        if r[0]==2: late.append(arg); print(f'{arg:#x}: time ran out')
        return r
    late=[]
    return go,ms,late
def timers(c,at):
    go,ms,late=timers_ask(c)
    for a,name in((1,'clock / 256'),(5,'5, constantly 1 in the Generalplus SDK')):
        print(f'timer F, source A {name}:')
        for b in range(16):
            r=go(0x100|a<<4|b); print(f'  source B {b:2} ({SOURCE_B[b] if b<8 else "not in the Generalplus SDK"}): {r[1]} counts in {ms(r[2]):.2f} ms, {r[1]/r[2] if r[2] else 0:.4f} of the clock / 256, {r[1]/(r[2]*UNIT) if r[2] else 0:.1f} a second; stood still {r[3]} times, {ms(r[4]):.3f} ms at most; control {r[5]:#x}',flush=True)
    for i,p in enumerate((0xfff0,0x1fff0,0xfffffff0)):
        r=go(0x200+i); n=r[6]&0xffff; print(f'preload {p:#x}, 4096 Hz: first count {r[1]:#x}, highest {r[2]:#x}; '+(f'went down {n} times, first to {r[3]:#x} after {ms(r[4]):.3f} ms' if n else 'never went down')+'; flag '+(f'seen after {ms(r[5]):.3f} ms' if r[5] else 'not seen')+f'; control {r[6]>>16:#x}')
    for b,s in((1,0),(1,1),(1,2),(1,3)):    # B only: A runs already, started before any program of ours
        r=go(0x300|b<<4|s); print(f'time base {"AB"[b]}, setting {s} ({(8<<s) if b else 4} Hz in the Generalplus SDK), control {r[6]:#x}: {r[1]} flags in {ms(r[5]):.1f} ms'+(f', the first after {ms(r[2]):.2f} ms' if r[1] else '')+(f', {(r[1]-1)/(r[3]*UNIT):.3f} Hz' if r[1]>1 and r[3] else '')+f'; {r[4]} still at 1 after being cleared',flush=True)
    assert not late,'time ran out: '+' '.join(map(hex,late))
def panel(c,at):    # which panel's refresh source B 7 is
    go,ms,late=timers_ask(c); four=lambda w:struct.unpack('4B',struct.pack('<I',w)); fits=[0]*4; n=0; edges=[0]*4
    for _ in range(8):    # the two panels drift past each other, so that chance matches do not last
        r=go(0x500); n+=r[1]; e,f=four(r[2]),four(r[3]); fits=[a+b for a,b in zip(fits,f)]; edges=[a+b for a,b in zip(edges,e)]
        print(f'{r[1]} counts in {ms(r[4]):.1f} ms; rises and falls of IOC12, then of IOC13: {" ".join(map(str,e))}; counts just after each of them: {" ".join(map(str,f))}')
    assert not late and n>8*8,'too few counts, or time ran out'
    best=[k for k in range(4) if fits[k]>=.97*n and abs(edges[k]-n)<=8]
    print('source B 7 is '+' and '.join(('the rise of IOC12, the screen','the fall of IOC12, the screen','the rise of IOC13, the projector','the fall of IOC13, the projector')[k] for k in best) if best else 'source B 7 follows neither pin')
def irqs(c,at):    # with the owner beside the camera: a wrong guess about the interrupt controller could hang it
    go,ms,late=timers_ask(c)
    rules=dict(lowest=min,highest=max,first=lambda w:w[0],last=lambda w:w[-1]); fits=set(rules); clean=0
    for k in range(4):
        order=RAISED[::-1] if k&1 else RAISED; drops=RAISED if k&2 else RAISED[::-1]
        for _ in range(5):
            r=go(0x400+k)
            if r[0]!=1: break
            one,two=(struct.pack('<I',w) for w in r[2:4])
            print(f'raised in the order {" ".join(map(hex,order))}, dropped in the order {" ".join(map(hex,drops))}: R_INT_IRQNUM '+' '.join(map(hex,one))+(', the same again' if one==two else ', then '+' '.join(map(hex,two)))+f'; {r[1]&0xff:#x} before, {r[1]>>8&0xff:#x} after; flags {r[5]:#05b}; interrupts off for {ms(r[4])*1e3:.0f} us')
            if r[1]==0 and r[5]==7 and set(one+two)<=set(RAISED)|{0}: break
            print('  another interrupt waited, or a flag is missing: again')
        else: continue
        if r[0]!=1: continue
        clean+=1; left=[tuple(n for n in order if n not in drops[:i]) for i in range(4)]
        if one!=two or one[3]: fits=set()
        fits={f for f in fits if all(rules[f](w)==n for w,n in zip(left[:3],one))}
    print('of several IRQs that wait, the one that wins: '+(' or '.join(sorted(fits)) or 'none of lowest, highest, first and last raised') if clean==4 else 'which IRQ wins: not all four orders were seen without another interrupt')
    assert not late,'time ran out: '+' '.join(map(hex,late))
WINDOW=('R_EXT_RTC_CTRL','R_EXT_RTC_ADDR','R_EXT_RTC_WR_DATA','R_EXT_RTC_REQ','R_EXT_RTC_READY','R_EXT_RTC_RD_DATA')
REGISTERS=((0,1),(2,5),(8,2),(0x10,6),(0x21,5),(0x30,6),(0x40,1),(0x50,1),(0x60,1),(0x62,8),(0x81,2))    # those of clocks-power.md
WRITTEN={0x00:'0x15 at each start',0x02:'0x15 at each start',0x03:'bit 4 at each start',0x40:'0 at each start',0x50:'0 at each start',0x60:'bits 3:0 at each start'}    # by the stock firmware
REFILLED=(4,5,6,8,9,0x63,0x64,0x65,0x66)    # by the BootROM, always with the same values, when 2, 4, 5 and 6 are 0
DUMP=dict(save=None,compare=None)
def extrtc_ask(c,arg,ok=(1,)):
    for _ in range(5):
        r=ask(c,arg)
        if r[0]!=2: break
        time.sleep(.1)    # another task is in the window: let it end
    assert r[0] in ok,{2:'the window stays in use',3:'an access did not end in 3 ms',4:'NOT ALL PUT BACK',5:'register 0 stayed busy',6:'the counter does not hold still, or R_SYSTEM_POWER_STATE stayed at 0',0x11:'nothing done: the alarm, the semaphore or R_SYSTEM_PLLEN is not as expected'}.get(r[0],'nothing done: '+COMMON.get(r[0],hex(r[0])))
    return r
def ext_rtc(c):
    r=extrtc_ask(c,0x10000); print('the window: '+', '.join(f'{n} {v:#x}' for n,v in zip(WINDOW,r[1:]))); return r
def trimming(a,b):    # what the BootROM copies from the words at +0x4 and +0x8 (0x3880 to 0x3988): {register: (bits, value)}
    if a>>20&1: return {8:(0x7f,b>>25),9:(7,a>>21&7),0x63:(0xff,(b>>14&1)<<7),0x64:(0xff,b>>1&15|(b>>8&3)<<4|(b>>13&1)<<6)}
    return {8:(0x7f,a>>1&0x7f),9:(7,a>>21&7),0x63:(0xff,(a>>15&1)<<7),0x64:(0xff,a>>8&0x7f)}
def counter(v): return sum(v[0x30+i]<<8*i for i in range(6))/32768
def compare(old,new):
    a,b=({int(k,16):v for k,v in d['registers'].items()} for d in(old,new)); wall=new['time']-old['time']; went=counter(b)-counter(a)
    print(f'compared with {wall:.0f} s earlier: the counter went on by {went:.0f} s'+('' if abs(went-wall)<5+wall/1000 else ': NOT the time that passed; it was set, stopped or lost'))
    for n in sorted(set(a)|set(b)):
        if n in range(0x30,0x36): continue
        note='; '.join(([f'the stock firmware writes {WRITTEN[n]}'] if n in WRITTEN else [])+(['the BootROM would write the same again after a loss'] if n in REFILLED else []))
        x,y=(f'{d[n]:#04x}' if n in d else 'not read' for d in(a,b)); print(f'  {n:#04x}: {x} '+('kept' if x==y else f'became {y}')+(f' ({note})' if note else ''))
    print('  the counter, 0x10 to 0x15, 0x21 to 0x25, 0x62 and 0x67 to 0x69 tell most, where they were not 0')
def extrtc(c,at):
    ext_rtc(c); f=extrtc_ask(c,0x30000)[1:4]; print('0xC0150004, 0xC0150008, 0xC015000C: '+' '.join(map(hex,f)))
    regs={}; longest=0; unlike=[]
    for first,n in REGISTERS:
        r=extrtc_ask(c,0x20000|n<<8|first); b=struct.pack('<6I',*r[1:]); one,two=b[:n],b[8:8+n]; longest=max(longest,r[5])
        regs.update({first+i:v for i,v in enumerate(two)}); before,back,after,ready=b[20:24]
        if one!=two and first not in(0x10,0x30):    # 0x10 to 0x15 read as the counter as well
            unlike.append(first)
        print(f'  {first:#04x}: {two.hex(" ")}'+('' if one==two else f', and {one.hex(" ")} just before')+f'; R_EXT_RTC_ADDR {before:#x}, {back:#x} during the last access ({first+n-1:#x} written), {after:#x} after; bit 0 of R_EXT_RTC_READY was {ready}',flush=True)
    print(f'longest access {longest*UNIT*1e6:.0f} us; the counter: {counter(regs):.0f} s')
    for n,(mask,v) in trimming(*f[:2]).items(): print(f'  register {n:#x}, bits {mask:#x}: {regs[n]&mask:#x}, {"as" if regs[n]&mask==v else "NOT as"} the BootROM copies them ({v:#x})')
    print(f'  registers 0x65 and 0x66: {regs[0x65]:#x} {regs[0x66]:#x} (0x2d 0xc7 from the BootROM)')
    now=dict(time=time.time(),window=f,registers={f'{k:#04x}':v for k,v in regs.items()})
    if DUMP['save']:
        json.dump(now,DUMP['save'],indent=1); DUMP['save'].flush(); print('kept in '+DUMP['save'].name)
    if DUMP['compare']: compare(DUMP['compare'],now)
    assert not unlike,'read twice with two results: '+' '.join(map(hex,unlike))
def alarmflags(c,at):    # with the owner beside the camera: nothing read shows that an alarm leaves it on
    print('do not touch the buttons meanwhile')
    def put_back():
        for _ in range(5):
            r=ask(c,0x40002)
            if r[0]==0x11: return    # nothing to put back
            if r[0]==1: print('  put back at the second try'); return
            time.sleep(.2)
        raise AssertionError(f'NOT ALL PUT BACK, result {r[0]}: switching the camera off and on clears the alarm')
    mask=lambda:run_ram.word(c,0xd0100030)>>29&1
    before=mask(); ext_rtc(c); came=[]
    for k,name in enumerate(('0.25 s ahead','2 s ago')):
        print(f'the alarm {name}:')
        try: r=extrtc_ask(c,0x40000|k)
        finally: put_back()    # also when an answer was lost
        s=struct.pack('<2I',*r[1:3]); rang=r[4]>>16; came.append(rang)
        print(f'  R_EXTRTC_INT_STATUS {s[0]:#x} before, {s[1]:#x} once the alarm was written, {s[2]:#x} after {(r[4]&0xffff)*10} ms with bit 1 of R_EXTRTC_INT_ENABLE at 1: '+('the alarm came' if rang else 'no alarm'))
        if rang: print(f'  after a 1 was written to bit 1: {s[3]:#x}'+('' if s[4]==0xff else f'; after a 0: {s[4]:#x}')+'; so '+('a 1 clears it' if not s[3]&2 else 'a 0 clears it, a 1 does not' if not s[4]&2 else 'neither clears it while the alarm is set'))
        print(f'  {s[5]:#x} at the end; R_EXTRTC_CTRL {s[6]:#x}; IRQ 0x23 was {"masked" if s[7] else "not masked"}; the counter went on by {(r[5]-r[3]&0xffffffff)/128:.2f} s in {(r[6]>>16)*10} ms; longest access {(r[6]&0xffff)*UNIT*1e6:.0f} us')
        assert mask()==before,'the mask of IRQ 0x23 is not put back'
    print('an alarm already past '+('rings' if came[1] else 'does not ring')+' within 0.4 s'); assert came[0],'the alarm ahead did not come: this shows nothing'
AHEAD=90    # seconds
def wake(c,at):    # leaves the alarm on: unplug the cable, and the stock firmware switches off with it
    r=extrtc_ask(c,0x60000|AHEAD); assert r[3]&255==2,'the alarm is not on'
    print(f'the alarm is {(r[2]-r[1])/128:.0f} s ahead, at {time.strftime("%H:%M:%S",time.localtime(time.time()+AHEAD))} by the computer; `wakeoff` takes it off')
def wakeoff(c,at):
    r=extrtc_ask(c,0x60000); print(f'R_EXTRTC_INT_ENABLE {r[3]&255:#x}, R_EXTRTC_INT_STATUS {r[3]>>8&255:#x}'); assert not r[3]&0xffff
def pllen(c,at):    # with the owner beside the camera: the register sets the CPU's clock
    r=extrtc_ask(c,0x50000,(1,4)); p=[r[5]>>8*i&255 for i in range(3)]
    print(f'R_SYSTEM_PLLEN {r[1]:#x}; {r[6]>>16:#x} (bits 15:0) after its own value was written; with bit 15 written 0: {r[2]:#x} at once, {r[3]:#x} once R_SYSTEM_POWER_STATE was not 0; {r[4]:#x} after the old value was written')
    print(f'  R_SYSTEM_POWER_STATE {p[0]:#x}, {p[1]:#x}, {p[2]:#x}; {(r[6]&0xffff)*UNIT*1e6:.0f} us by timer D, whose clock comes from the same PLL')
    print('  bit 15 '+('can be written' if not (r[2]|r[3])>>15&1 else 'stays 1: not a plain bit' if r[2]&r[3]&0x8000 else 'changed by itself'))
    assert r[0]==1 and run_ram.word(c,0xd000005c)==r[1],'R_SYSTEM_PLLEN is not as before'
# Compared after tone, without the flags: the sound output, the volume, timer 4, the mask of the DMA's interrupt, the table of DMA channels taken
SOUND={0xc00e0000:0x7fff,0xc00e0020:0x7fff,0xc00e002c:~0,0xc0020080:0x7fff,0xc0020088:~0,0xd0100030:1<<8,0xbc9b4:~0}
def tone(c,at):
    regs=lambda:[run_ram.word(c,a)&m for a,m in SOUND.items()]
    before=regs(); print('before: '+', '.join(f'{a:#x} = {v:#x}' for a,v in zip(SOUND,before)))
    print('a tone of 440 Hz for half a second, not loud: listen'); time.sleep(2)
    r=ask(c,1); assert r[0]<0x10,'nothing done: '+(COMMON|{0x11:'a sound is playing'}).get(r[0],hex(r[0]))
    n=r[5]&255; print({1:'done',2:'time ran out',3:'the stock firmware began a sound',4:'the DMA failed',5:'no DMA channel'}[r[0]]+f'; DMA channel {r[5]>>8&255}, {n} buffers ended in {r[5]>>16&255} ticks')
    if n>1: t=r[6]*UNIT; print(f'  {n-1} buffers of 400 samples in {t:.5f} s: {(n-1)*400/t:.1f} samples a second (16000 expected), so {(n-1)*11/t:.2f} Hz')
    now=regs(); print('after: '+' '.join(map(hex,now)))
    if r[0]!=3: assert now==before,'not put back'
    assert r[0]==1,'the tone did not end as expected'
KEY=0xf81f
def sprite(c,at):
    W,H,TW,TH=32,16,48,18; line=lambda:[run_ram.word(c,a) for a in(0xd03001f0,0xd03000d0,0xd03000d4,0xd03000d8)]
    before=line()
    src=[KEY if (i%W+i//W)%3==0 else 0x1000+i for i in range(W*H)]
    for arg,name in((1,'the whole rectangle'),(2,'all but the transparent colour'),(3,'filled with one pixel')):
        r=ask(c,arg); assert r[0]!=0,'channel 3 is in use'
        p=list(struct.unpack(f'<{TW*TH}H',c.read(0xa0000000+r[1],TW*TH*2))); want=[0x5555]*(TW*TH)
        for i,v in enumerate(src):
            v=src[1] if arg==3 else v
            if arg!=2 or v!=KEY: want[(i//W+1)*TW+i%W+8]=v
        bad=sum(a!=b for a,b in zip(p,want))
        print(f'{name}: '+{1:'done',2:'does not end'}.get(r[0],hex(r[0]))+f', {bad} pixels wrong of {len(p)}; {r[2]*256} cycles for {W*H} pixels; R_DMA_INT {r[3]:#x}, line {r[4]}, sprite {r[5]}, control {r[6]:#x}')
        if bad: print('  rows: '+'; '.join(' '.join(f'{v:04x}' for v in p[y*TW:y*TW+12]) for y in range(4)))
        assert line()==before,'not put back'
        assert arg==3 or (r[0]==1 and not bad)
def invalidate(c,at):
    assert any(a+0x10000<=0x700000 and b>=0x7ff000 for a,b in run_ram.gaps(c)),'the memory from 0x700000 on is not free'
    for n in(64,1024,4096):
        for arg,name in enumerate(('nothing','each line, four ways','the range of addresses','the four ways whole')):
            r=ask(c,n<<8|arg); assert r[0]==1,'result '+hex(r[0])
            print(f'{n*4} bytes, {name}: {r[1]} of {n} words copied as written just before; then {r[2]} stale through the cache, {r[3]} wrong without it; R_CACHE_CTRL {r[4]:#x}; {r[5]*256} cycles for the command')
            assert r[1]==n and r[3]==0 and (arg==0 or r[2]==0)
def cache(c,at):
    say=('of 16 sets, those where A, B, C, D are still there after a fifth line (0 0 0 0 in turn, 16 0 0 0 the oldest use, 16 16 0 x a tree, 16 0 16 16 the way after the last used one, as seen)',
         'of 16 lines: brought in by a write; not found at 0x20000000; stale there after a write from 0; not invalidated there by a command from 0',
         'code and data shared: 1 if so; after a normal write (3 is new); after one past the cache (3 is stale, 4 new); after its line was invalidated',
         'tags of the four ways; accesses and hits counted for 16 reads')
    for arg,name in enumerate(say):
        r=ask(c,arg); print(f'{name}: '+' '.join(hex(v) for v in r[1:])); assert r[0]==1,'result '+hex(r[0])
def replace(c,at):
    say=('of 16 sets, those where A, B, C, D are still there once C is invalidated and E read (16 16 0 16 an invalid way first, as seen, 16 0 0 16 the way after the last used one)',
         'the same after a write to A, then E (16 0 16 16 the write is a use, as seen, 0 0 0 0 not)',
         'the same after a read of A, then E and F (16 0 0 16 a line fill is a use, 16 0 16 16 not, as seen)',
         'of 8 lines, brought in by running the last instruction of the line before, and the first (8 0 the fetches ahead bring lines in, as seen)')
    for arg,name in enumerate(say):
        r=ask(c,arg); print(f'{name}: '+' '.join(str(v) for v in r[1:5])); assert r[0]==1,'result '+hex(r[0])
def cost(c,at):
    base=None
    for arg,name in enumerate(('empty','read, in the cache','read, a new line each time','read through 0xA0000000','write, in the cache','write, a new line each time','write through 0xA0000000','read of the internal RAM','read of R_CACHE_CTRL','read of a timer register','multiplication')):
        r=ask(c,arg); assert r[0]==1,'result '+hex(r[0]); base=base or r
        print(f'{name}: {r[1]} cycles, then {r[2]}; {(r[1]-base[1])/64:.2f} and {(r[2]-base[2])/64:.2f} each')
def each(c,args):
    base=ask(c,0); assert base[0]==1,'result '+hex(base[0])
    for arg,name in args:
        r=ask(c,arg); assert r[0]==1,f'result {r[0]:#x}'+(f', CTRL of the flash controller {r[3]:#x}' if arg==15 else '')
        print(f'{name}: {r[1]} cycles, then {r[2]}; {(r[1]-base[1])/64:.2f} and {(r[2]-base[2])/64:.2f} each'+(f'; CTRL of the flash controller {r[3]:#x}' if arg==15 else ''),flush=True)
def single(c,at):
    for arg,name in((4,'one word of E fetched'),(5,'two words of E fetched')):
        r=ask(c,arg); assert r[0]==1,'result '+hex(r[0]); v=r[1:5]
        print(f'{name}: of 8 sets, A, B, C, D still there: '+' '.join(map(str,v))+f'; E there without F: {r[5]}. '+('E did not come in: this says nothing' if r[5]!=8 else {(8,0,0,8):'The line fill of a fetch, or the hit after it, is a use of the way',(8,0,8,8):'It is not a use'}.get(v,'Neither of the two expected results')))
def tags(c,at):
    for arg,name in((4,'the page of the program'),(5,'another page'))*2:
        r=ask(c,arg); assert r[0]==1,'result '+hex(r[0])
        print(f'read by code in {name}: {r[1]} valid; invalid with the page of the code that reads {r[2]}, with the other page {r[3]}, with 0 {r[4]}, with another value {r[5]}, the last {r[6]:#x}')
def counters(c,at):
    for _ in range(2):
        r=ask(c,6); assert r[0]==1,'result '+hex(r[0]); a=[v&0xffff for v in r[1:]]; h=[v>>16 for v in r[1:]]
        print(f'16 turns with nothing: {a[0]} accesses, {h[0]} hits; more than that with '+'; '.join(f'{n} {x-a[0]}, {y-h[0]}' for n,x,y in zip(('a write that hits','a write that misses','a read past the cache','a write past it','a read of a register'),a[1:],h[1:])))
def cost2(c,at): each(c,((11,'write to the internal RAM'),(12,'write to a timer register'),(13,'write to R_CACHE_CFG'),(14,'read of R_SYSTEM_PLLEN')))
def buffer(c,at):
    for kind,name in((0x100,'through the cache'),(0x200,'through 0xA0000000')):
        t=[]
        for n in(*range(25),32,48,64):
            r=ask(c,kind+n); assert r[0]==1,'result '+hex(r[0]); t.append((n,r[1],r[2]))
        print(f'n writes in a row {name}, cycles beyond those of none: '+', '.join(f'{n}: {a-t[0][1]}/{b-t[0][2]}' for n,a,b in t))
def window(c,at): each(c,((15,'read of the flash through 0xB0000000'),))
def sram(c,at):
    r=ask(c,16); assert r[0]==1 and r[1],f'result {r[0]:#x}, or the internal RAM did not keep the code'
    print(f'64 instructions: {r[1]} cycles from the internal RAM, then {r[2]}, {r[3]} from the cache: {1+(r[2]-r[3])/67:.2f} for a fetch from the internal RAM')
def writeback(c,at):
    r=ask(c,0); print(f'R_CACHE_CTRL in the mode {r[1]:#x}; A in the memory after a write {r[2]} (1 it stayed in the cache), after the command 2 {r[3]} (2 written back); B in the memory after a write that misses {r[4]} (1 its line came in); A after the command 1 alone {r[5]} (2 the write is lost); at the end R_CACHE_CTRL {r[6]&255:#x}, B in the memory {r[6]>>8}')
    assert r[0]==1,'result '+hex(r[0]); assert run_ram.word(c,0xff000000)==3,'R_CACHE_CTRL is not 3: switch the camera off'
def flashcache(c,at):
    r=ask(c,1); assert r[0]==1,'result '+hex(r[0])
    print(f'read of 0x30001C00: {r[1]} cycles, again {r[2]}, the next word {r[3]}; 16 new lines {r[4]} cycles; tags with that line {r[5]}; words equal to those at 0xB0001C00 {r[6]} of 4')
def readahead(c,at):
    def go(arg):
        r=ask(c,arg); assert r[0]==1,f'{arg:#x}: result {r[0]:#x}'; return r[1:]
    for k,name in enumerate(('the same word','words upwards','words downwards','words 16 bytes apart','words 0x1C710 bytes apart')):
        a,b,base,ctrl,_,_=go(0x50000|k); print(f'32 reads at 0xB0000000, {name}: {a} cycles, {b} from another address, {base} for reads that hit; {(a-base)/32+3:.1f} and {(b-base)/32+3:.1f} each; CTRL of the flash controller {ctrl:#x}')
    kinds=('the same word','last word of the line','first word of the next line','past the cache, the next word','past the cache, 0x10000 further'); seen=[[] for _ in kinds]
    print('two reads, twice, as cycles of the first + from its end to the second + of the second. The second is: '+'; '.join(kinds))
    for n in range(0,497,8):
        row=[]
        for k in range(len(kinds)):
            r=go(k<<16|n); two=(r[:3],r[3:]); seen[k]+=two; row.append(' '.join('+'.join(map(str,t)) for t in two))
        print(f'wait of {4*n+4:4}: '+' | '.join(row),flush=True)
    span=lambda v:f'{min(v)} to {max(v)}' if v else 'none'
    for k,(name,s) in enumerate(zip(kinds,seen)):
        slow=[w for _,w,t in s if t>20]; late=[w for _,w,_ in s if w>max(slow,default=-1)]
        print(f'{name}: first read {span([f for f,_,_ in s])} cycles; second {span([t for _,w,t in s if w<100])} after less than 100, {span([t for _,w,t in s if w>=1800])} after 1800 or more'+(f'; always a hit from {min(late)} on' if late else '; still not always a hit at the end')+f'; both and the wait, where the second is no hit: {span([f+w+t for f,w,t in s if t>20])}')
def readahead2(c,at):
    def go(arg):
        r=ask(c,arg); assert r[0]==1,f'{arg:#x}: result {r[0]:#x}'; return r[1:]
    halves=lambda r:struct.unpack('<12H',struct.pack('<6I',*r)); pack=lambda kind,start,d,n=0:kind<<22|start<<19|(d&255)<<11|n
    starts=(0,4,8,0xc,0xfc); groups=(-4,0,4,8,12,16,24,32,64); ds=[g+i for g in groups for i in range(4)]; firsts=[]
    print('Through 0xB0000000, in CPU cycles. A. One read, a wait, one read d words further: what the second costs'); print('d, in words:   '+' '.join(f'{d:3}' for d in ds))
    for s,at in enumerate(starts):
        print(f'the first word at {at:#x} of 256 bytes')
        for n in((0,24,49,99) if s==0 else (49,99))+(199,399,749,1249):
            row=[]; waits=[]
            for g in groups:
                v=halves(go(pack(0,s,g,n))); firsts+=v[::3]; waits+=v[1::3]; row+=v[2::3]
            print(f'wait {min(waits):4}-{max(waits):4}: '+' '.join(f'{v:3}' for v in row)+'; at most 20 for d = '+(' '.join(str(d) for d,v in zip(ds,row) if v<=20) or 'none'),flush=True)
    print(f'the first reads: {min(firsts)} to {max(firsts)}')
    print('B. One read, a wait, then 24 reads in a row, d words from each to the next: from the end of each to the end of the next, some 17 for one that takes no time')
    for s,d,n in((0,1,49),(0,1,199),(0,1,1249),(4,1,1249),(0,1,0),(0,2,0),(0,4,0),(0,8,0),(0,64,0),(0,-4,0)):
        v=halves(go(pack(1,s,d,n)))+halves(go(pack(2,s,d,n))); print(f'first word at {starts[s]:#4x}, d {d:2}, wait of {4*n+4:4}: '+' '.join(f'{x:3}' for x in v)+f'; sum {sum(v)}',flush=True)
    print('C. 32 reads in a row, d bytes apart: cycles each, twice')
    for d in(*range(4,65,4),128,256,1024):
        row=[]
        for x in(d,-d):
            a,b,base,*regs=go(3<<22|(x//4&0x7ff)); row.append(f'{x:5}: {(a-base)/32+3:5.1f} {(b-base)/32+3:5.1f}')
        print('   '.join(row),flush=True)
    print('the flash controller: '+', '.join(f'{n} {v:#x}' for n,v in zip(('CTRL','CMD','PARA'),regs)))
def lock(c,at):
    r=ask(c,2); print(f'tag after the lockdown command {r[1]:#x}; still there after ten other lines {r[2]}; unlocked by '+{1:'the command 1 on its range',2:'the command 1 on the line',3:'the command 1 on the way',4:"the stock firmware's start of the cache",5:'nothing'}.get(r[3],'?')+f'; tag then {r[4]:#x}; {r[5]} ways filled again, 4 expected; the first line gives {r[6]}, 2 expected')
    assert r[0]==1,'still locked: switch the camera off and on' if r[0]==2 else 'result '+hex(r[0])
ALL=dict(clock=clock,timer=timer,loop=loop,adc=adc,dma=dma,rtc=rtc,square=square,turn=turn,refresh=refresh,lines=lines,sprite=sprite,invalidate=invalidate)
NAMED=dict(sensor=sensor,projector=projector,backlight=backlight,alternate=alternate,tone=tone,handler=handler,pace=pace,rtcbits=rtcbits,timers=timers,extrtc=extrtc,cache=cache,replace=replace,cost=cost,single=single,tags=tags,counters=counters,cost2=cost2,buffer=buffer,window=window,sram=sram,writeback=writeback,flashcache=flashcache,lock=lock,readahead=readahead,readahead2=readahead2)    # only when asked for: they switch the sensor's clock, the lamp, the screen's light for a moment, or make a sound
OWNER=dict(panel=panel,irqs=irqs,alarmflags=alarmflags,pllen=pllen,wake=wake,wakeoff=wakeoff)    # only with --owner-there as well: not known to be harmless
FILE=dict(irqs='timers',panel='timers',alarmflags='extrtc',pllen='extrtc',wake='extrtc',wakeoff='extrtc',single='replace',tags='cache',counters='cache',cost2='cost',buffer='cost',window='cost',sram='cost',writeback='modes',flashcache='modes',lock='modes')    # the others have a program of their own name
def run(c,names,wait=1,look=False):
    failed=[]
    for n in names:
        print(f'--- {n}')
        with run_ram.loaded(c,f'examples/{FILE.get(n,n)}.bin',wait,look) as at:
            if look: return
            try: (ALL|NAMED|OWNER)[n](c,at)
            except AssertionError as x: failed.append(n); print('FAILED',x)
    print('FAILED: '+' '.join(failed) if failed else 'PASS')
if __name__=='__main__':
    look='--look' in sys.argv; there='--owner-there' in sys.argv; names=[a for a in sys.argv[1:] if a not in('--look','--owner-there')]
    for a in [a for a in names if a.startswith(('--save=','--compare='))]: k,v=a[2:].split('=',1); DUMP[k]=v; names.remove(a)
    names=names or list(ALL)
    if set(names)-set(ALL|NAMED|OWNER) or any(DUMP.values()) and 'extrtc' not in names: sys.exit(__doc__)
    if set(names)&set(OWNER) and not there: sys.exit('only with --owner-there, when the owner is there to switch the camera off: '+' '.join(n for n in names if n in OWNER))
    if DUMP['compare']:    # the files first, before anything is loaded
        with open(DUMP['compare']) as f: DUMP['compare']=json.load(f)
    if DUMP['save']: DUMP['save']=open(DUMP['save'],'x')
    from gpmem import Cam
    c=Cam(); run(c,names,look=look); c.c.close()
