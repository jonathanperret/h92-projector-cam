"""The frames of tools/letters/phone/ofdm.js, written a second time with numpy: the two check each other (test_frame.py), and this one works on the bench's recordings"""
import zlib
import numpy as np
from dsp import FS,db,Band,baseband,correlate,to_clock,fades,peak
from data import encode as code,decode as viterbi
F0,USEFUL,PREFIX,SYMBOL,CHIRP=19750,.032,.008,.04,.04
K=577+np.arange(111); HZ=K/USEFUL; MODES=[(1,'1/2'),(2,'1/2'),(2,'3/4')]; GRAY=np.array([0,1,3,2])      # quarter turns of two bits
def xorshift(seed):
    s=seed
    while True: s^=s<<13&0xFFFFFFFF; s^=s>>17; s^=s<<5&0xFFFFFFFF; yield s
def permutation(n,seed):
    r=xorshift(seed); p=list(range(n))
    for i in range(n-1,0,-1): j=next(r)%(i+1); p[i],p[j]=p[j],p[i]
    return np.array(p)
def stream(seed,shift,mask,n): r=xorshift(seed); return np.array([next(r)>>shift&mask for _ in range(n)])
REFERENCE=stream(12345,7,3,111); ORDER=permutation(111,99)
def crc10(v):
    c=v<<10
    for i in range(23,9,-1): c^=(0x633<<i-10)*(c>>i&1)
    return c&1023
def _plan(length,mode): bits,rate=MODES[mode]; n=8*length+32; c=len(code(np.zeros(n,int),rate)); return bits,rate,n,c,-(-c//(bits*111))
def turns(data,mode):
    v=mode<<11|len(data); word=v<<10|crc10(v); head=code(np.array([word>>23-i&1 for i in range(24)]),'1/2'); first=np.zeros(111,int); first[ORDER]=2*head[np.arange(111)%60]
    bits,rate,n,c,count=_plan(len(data),mode); room=count*bits*111; white=stream(777,9,1,n+room); b=np.unpackbits(np.frombuffer(bytes(data)+zlib.crc32(data).to_bytes(4,'big'),'u1')).astype(int)
    b=np.concatenate([code(b^white[:n],rate),white[n:n+room-c]]); air=np.empty(room,int); air[permutation(room,4242)]=b; air=air.reshape(count,111,bits)
    return np.concatenate([first[None],2*air[...,0] if bits==1 else GRAY[2*air[...,0]+air[...,1]]])
def encode(data,mode=1):
    """At 48000, peak 1, without clipping"""
    q=np.concatenate([REFERENCE[None],turns(data,mode)]).cumsum(0); n=int(SYMBOL*FS); t=np.arange(n)/FS-PREFIX; x=((1j**(q%4))@np.exp(2j*np.pi*np.outer(HZ,t))).real.ravel(); t=np.arange(int(CHIRP*FS))/FS
    c=np.sin(2*np.pi*(18100*t+3300*t*t/2/CHIRP))*fades(len(t),.005)*np.abs(x).max(); x=np.concatenate([c,x*fades(len(x),.002)]); return x/np.abs(x).max()
def decode(x,rate):
    """The first frame: bytes or None if damaged, mode, clock offset in ppm, SNR in dB; None if there is none"""
    band=Band(18000,21500); y,own=baseband(x,rate,band); t=np.arange(int(CHIRP*own))/own; T=np.exp(2j*np.pi*((18100-F0)*t+3300*t*t/2/CHIRP)); c=correlate(y,T); e=np.convolve(np.abs(y)**2,np.ones(len(T)))[len(T)-1:][:len(y)]
    first=np.nonzero(c**2/(e+1e-30)>.12)[0]
    if not len(first): return None
    start=(first[0]+int(np.argmax(c[first[0]:first[0]+60])))/own
    def symbols(a,b,off):
        z=to_clock(y,own,band,start+(1+off)*(CHIRP+a*SYMBOL+PREFIX-.0015),1+off,int((b-a)*SYMBOL*6000)+200); z=z[np.arange(b-a)[:,None]*240+np.arange(192)]; return z@np.exp(-2j*np.pi*np.outer(np.arange(192)/6000,HZ-F0))
    def differ(a,b,off,power,most):
        for _ in range(3):
            Y=symbols(a,b,off); d=Y[1:]*Y[:-1].conj(); e=np.linspace(-most,most,801); u=np.sqrt(np.abs(d))*np.exp(1j*power*np.angle(d)); v=(u.sum(0)[None]*np.exp(2j*np.pi*power*SYMBOL*np.outer(e,HZ))).sum(1).real; off+=e[v.argmax()]; most/=6
        Y=symbols(a,b,off); return Y,Y[1:]*Y[:-1].conj(),off
    _,d,off=differ(0,2,0.,2,3e-4); soft=np.bincount(np.arange(111)%60,d[0].real[ORDER]); w=int(''.join(map(str,viterbi(soft[None],24,'1/2')[0])),2); v=w>>10; mode,length=v>>11,v&2047
    if crc10(v)!=w&1023 or mode>2: return None
    bits,rate_,n,c_,count=_plan(length,mode); Y,d,off=differ(1,count+2,off,2*bits,5e-5); turn=2*(d.real<0) if bits==1 else np.round(np.angle(d)/(np.pi/2)).astype(int)%4; noise=(np.abs(Y[1:]-Y[:-1]*1j**turn)**2).mean(0)/2; noise=(noise*count+4*noise.mean())/(count+4)
    s=(d.real if bits==1 else np.stack([d.real+d.imag,d.real-d.imag],-1))/(noise[:,None] if bits==2 else noise); s=s.ravel()[permutation(count*bits*111,4242)][:c_]
    got=viterbi(s[None],n,rate_)[0]^stream(777,9,1,n); b=np.packbits(got).tobytes(); good=zlib.crc32(b[:length])==int.from_bytes(b[length:],'big'); return {'bytes':b[:length] if good else None,'mode':mode,'ppm':off*1e6,'snr':float(db((np.abs(Y)**2).mean()/noise.mean()-1))}
