"""Runs the examples of docs/hardware/examples.md (ram/examples/) from the camera's RAM and prints what they find. Disk mode, patched firmware, broker running.
    python3 tools/examples.py [NAME ...]     clock timer loop adc dma rtc square; all of them if none is named
    python3 tools/examples.py --look         only reads: the state of the camera and where the code would go
The code and the pointer are put back (see run_ram.py). Does not touch the flash."""
import struct,sys,time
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
    assert run_ram.word(c,run_ram.HEAP+4)<=fb<=0x800000-screen.SIZE and not any(a<fb+screen.SIZE and fb<b for a,b in run_ram.gaps(c)),f'frame buffer {fb:#x} is not in a used part of the heap'
    assert run_ram.word(c,screen.SENDING)==0,'the firmware is drawing: not touched'
    p=fb+(160*240+120)*2&~3; old=c.read(p,4)
    for want in(bytes(255-b for b in old),old):
        r=ask(c); assert r[0]==1 and r[1]&0x7fffff==fb,r
        now=c.read(p,4); print(f'pixels 0x{now[::-1].hex()}; sent in {r[2]*256} cycles; bit 0 of R_TFT2_CTRL down after {r[3]*256}'); assert now==want
        time.sleep(1)
ALL=dict(clock=clock,timer=timer,loop=loop,adc=adc,dma=dma,rtc=rtc,square=square)
def run(c,names,wait=1,look=False):
    failed=[]
    for n in names:
        print(f'--- {n}')
        with run_ram.loaded(c,f'examples/{n}.bin',wait,look) as at:
            if look: return
            try: ALL[n](c,at)
            except AssertionError as x: failed.append(n); print('FAILED',x)
    print('FAILED: '+' '.join(failed) if failed else 'PASS')
if __name__=='__main__':
    look='--look' in sys.argv; names=[a for a in sys.argv[1:] if a!='--look'] or list(ALL)
    if set(names)-set(ALL): sys.exit(__doc__)
    from gpmem import Cam
    c=Cam(); run(c,names,look=look); c.c.close()
