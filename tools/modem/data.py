"""The modulations of the bench: OFDM with differential or coherent constellations, and MFSK in several groups of tones, with a
convolutional code, soft Viterbi decoding, an interleaver over the whole burst, and a CRC-32 in each block. numpy only."""
import zlib
import numpy as np
from dsp import FS,db,at,bandpass,baseband,to_clock,correlate,peak,template,chirp,fades,Trouble
LEAD,GAP,CHIRP=.6,.15,.05       # seconds: silence at the start, between bursts, and the preamble's chirp
# ---- Convolutional code, K=7, 171 and 133 octal
K=7; _S=np.arange(64); _par=lambda v:np.array([bin(q).count('1')&1 for q in v])
_OUT=np.stack([[_par((b<<6|_S)&g) for g in (0o171,0o133)] for b in (0,1)])       # bit, polynomial, state; the state holds the last six bits, newest highest
_PUNCTURE={'1/2':[1,1],'2/3':[1,1,0,1],'3/4':[1,1,0,1,1,0],'5/6':[1,1,0,1,1,0,0,1,1,0]}
def coded(n,rate): p=np.array(_PUNCTURE[rate]); return int(np.resize(p,2*(n+K-1)).sum())
def encode(bits,rate):
    b=np.concatenate([bits,np.zeros(K-1,int)]).astype(int); p=np.concatenate([np.zeros(K-1,int),b])
    out=np.stack([sum(p[K-1-i:len(p)-i] for i in range(K) if g>>(6-i)&1)%2 for g in (0o171,0o133)],1).ravel(); return out[np.resize(np.array(_PUNCTURE[rate],bool),len(out))]
def decode(soft,n,rate):
    """soft: log-likelihood ratios, positive for 0; one row for each block of n bits"""
    m=n+K-1; keep=np.resize(np.array(_PUNCTURE[rate],bool),2*m); L=np.zeros((len(soft),2*m)); L[:,keep]=soft; L=L.reshape(-1,m,2)
    sign=1-2*_OUT; before=np.stack([(_S<<1)&63,((_S<<1)&63)|1]); bit=_S>>5          # the two states from which each comes, and the bit that led there
    metric=np.full((len(L),64),-1e9); metric[:,0]=0; back=np.zeros((m,len(L),64),bool)
    gain=np.stack([sign[bit,:,before[q]] for q in (0,1)])                       # way, state, polynomial
    for t in range(m):
        c=metric[:,before]+np.einsum('bp,wsp->bws',L[:,t],gain)/2; w=c[:,1]>c[:,0]; back[t]=w; metric=np.where(w,c[:,1],c[:,0])
    s=np.zeros(len(L),int); out=np.zeros((len(L),m),int); r=np.arange(len(L))
    for t in range(m-1,-1,-1): out[:,t]=s>>5; s=before[back[t][r,s].astype(int),s]
    return out[:,:n]
# ---- Constellations, Gray coded: bits to points, points to log-likelihood ratios
def _pam(m): g=np.arange(1<<m); g=g^(g>>1); v=np.zeros(1<<m); v[g]=2*np.arange(1<<m)-(1<<m)+1; return v
def constellation(m):
    """m bits a point; PSK to 3 bits, then QAM"""
    if m<=3 : n=1<<m; g=np.arange(n)^(np.arange(n)>>1); p=np.zeros(n,complex); p[g]=np.exp(2j*np.pi*np.arange(n)/n); return p
    a=_pam((m+1)//2); b=_pam(m//2); p=(a[:,None]+1j*b[None]).ravel(); return p/np.sqrt((np.abs(p)**2).mean())
def soften(z,noise,points):
    """Max-log ratios for each bit, the first the highest; z on the scale of the points, noise its variance"""
    m=int(np.log2(len(points))); d=-np.abs(z[...,None]-points)**2/noise[...,None]; i=np.arange(len(points))
    return np.stack([d[...,(i>>(m-1-b)&1)==0].max(-1)-d[...,(i>>(m-1-b)&1)==1].max(-1) for b in range(m)],-1)
def pack(bits,m): return bits.reshape(-1,m)@(1<<np.arange(m)[::-1])

class Burst:
    """One candidate. kind: 'dpsk' (differential in time), 'qam' (coherent, with pilots) or 'mfsk'. useful, guard: ms. bits: of a carrier, or of a
    group of tones. papr: to what the peaks are clipped, in dB"""
    def __init__(s,name,band,kind,bits,useful,guard,rate,seconds,papr=6,seed=1):
        s.name,s.band,s.kind,s.bits,s.rate,s.papr=name,band,kind,bits,rate,papr; s.useful,s.guard=useful/1000,guard/1000; s.wing=min(.001,s.guard/4)
        k=np.arange(int(np.ceil((band.low+60)*s.useful)),int((band.high-60)*s.useful)+1); g=np.random.default_rng(seed)
        if kind=='mfsk': k=k[:len(k)>>bits<<bits]
        s.k=k; s.f=k/s.useful; s.pilot=(np.arange(len(k))%12==5) if kind=='qam' else np.zeros(len(k),bool); s.data=~s.pilot
        s.symbol=s.useful+s.guard; s.extra={'dpsk':1,'qam':2,'mfsk':0}[kind]
        s.count=max(1,int((seconds-CHIRP-s.guard)/s.symbol)-s.extra); each=(len(k)>>bits)*bits if kind=='mfsk' else int(s.data.sum())*bits; room=s.count*each
        # As many blocks as fit, of 1000 bits or so with their CRC
        info=lambda b:next((n for n in range(int(room//b*{'1/2':.5,'2/3':2/3,'3/4':.75,'5/6':5/6}[rate])-K+1,39,-1) if coded(n,rate)<=room//b),0)
        s.blocks=max(1,round(info(1)/1000)); s.n=info(s.blocks)//8*8
        if s.n<40: s.blocks=0; raise Trouble(f'{name}: no room for a block')
        s.payload=g.integers(0,2,(s.blocks,s.n-32)); s.sent=np.array([np.r_[p,_crc(p)] for p in s.payload])
        c=np.concatenate([encode(b,rate) for b in s.sent]); s.used=len(c); s.order=g.permutation(room); full=np.concatenate([c,g.integers(0,2,room-len(c))]); s.air=full[s.order]
        s.train=np.exp(2j*np.pi*g.integers(0,4,(s.extra+1,len(k)))/4); s.train[:]=s.train[0] if kind=='qam' else s.train; s.known=np.exp(2j*np.pi*g.integers(0,4,(s.count,len(k)))/4)
        X=np.zeros((s.count,len(k)),complex); s.right=None      # the points sent, for the SNR alone, never for a decision
        if kind=='mfsk':
            v=pack(s.air,bits).reshape(s.count,-1); M=1<<bits; gray=np.arange(M)^(np.arange(M)>>1); s.tone=np.argsort(gray); q=s.tone[v]
            X[np.arange(s.count)[:,None],np.arange(v.shape[1])*M+q]=s.known[:,:v.shape[1]]
        else:
            s.right=p=constellation(bits)[pack(s.air,bits)].reshape(s.count,-1); X[:,s.data]=p; X[:,s.pilot]=s.known[:,s.pilot]
            X=np.concatenate([s.train[:1],s.train[:1]*np.cumprod(X,0)]) if kind=='dpsk' else np.concatenate([s.train[:2],X])
        s.X=X; s.duration=CHIRP+s.guard+len(X)*s.symbol; s.gross=each/s.symbol; s.net=s.blocks*(s.n-32)/s.duration
    def signal(s,level):
        """Samples, the peak at `level`"""
        a=10**(level/20); t0=s.guard+s.wing; n=int(round((s.symbol+s.wing)*FS)); t=(np.arange(n)/FS)-s.guard; w=np.ones(n); e=int(s.wing*FS); w[:e]=np.sin(np.pi/2*(np.arange(e)+.5)/e)**2; w[n-e:]=w[:e][::-1]
        E=np.exp(2j*np.pi*np.outer(s.f,t)); body=(s.X@E).real*w; x=np.zeros(int(round(len(s.X)*s.symbol*FS))+n)
        for i,b in enumerate(body): j=int(round(i*s.symbol*FS)); x[j:j+n]+=b
        x=x[:int(round(len(s.X)*s.symbol*FS))+e]; on=fades(len(x),min(.02,s.guard)) if s.guard>=.005 else fades(len(x),.005); x*=on
        for _ in range(6):
            most=np.sqrt((x**2).mean())*10**(s.papr/20); x=bandpass(np.pad(np.clip(x,-most,most),2400),s.band)[2400:-2400]*on
        # The peak between the samples counts too; edges were faded again
        fine=np.abs(at(np.fft.irfft(np.pad(np.fft.rfft(x),(0,len(x)//2*3+3)),4*len(x)),np.arange(4*len(x)-8)*1.)).max()*4; x*=a/fine; s.rms=float(db((x**2).mean()))
        c=chirp(s.band,CHIRP,.01)*a; return np.concatenate([c,np.zeros(int(round(s.guard*FS))),x])
    def receive(s,y,own,start,stretch):
        """y: baseband; start: of the burst, in seconds of the receiver"""
        b=s.band; early=min(s.guard/3,.002); z=to_clock(y,own,b,start+stretch*(CHIRP+s.guard+s.guard-early),stretch,int((len(s.X)*s.symbol+.02)*b.rate)); n=int(round(s.useful*b.rate))
        t=np.arange(n)/b.rate; F=np.exp(-2j*np.pi*np.outer(s.f-b.f0,t))/n
        if abs(n-s.useful*b.rate)>1e-6: raise Trouble('the length of a symbol is not whole')
        at0=np.round(np.arange(len(s.X))*s.symbol*b.rate).astype(int); off=at0/b.rate-np.arange(len(s.X))*s.symbol
        Y=np.stack([F@z[i:i+n] for i in at0])*np.exp(-2j*np.pi*(s.f-b.f0)*off[:,None])
        # The mixer goes on through the guard intervals; the transmitter begins each symbol with the same phase
        Y=Y*np.exp(2j*np.pi*b.f0*(np.arange(len(s.X))*s.symbol)[:,None])
        return getattr(s,'_'+s.kind)(Y)
    def _dpsk(s,Y):
        d=Y[1:]*np.conj(Y[:-1]); M=1<<s.bits; power=np.abs(d)
        # What is left of the clock offset turns all carriers in proportion to their frequency
        e=np.linspace(-1,1,401)/(s.bits*2*M*s.f.mean()*s.symbol)*2; u=(d/np.maximum(power,1e-30))**M*np.sqrt(power); q=[(np.exp(-2j*np.pi*M*s.f*s.symbol*v)*u).sum().real for v in e]; v=e[int(np.argmax(q))]; s.left=v
        d=d*np.exp(-2j*np.pi*s.f*s.symbol*v); a=power.mean(0)+1e-30; z=d/a; p=constellation(s.bits); near=p[np.abs(z[...,None]-p).argmin(-1)]; noise=(np.abs(z-near)**2).mean(0)+1e-4
        s.snr=2/((np.abs(z-s.right)**2).mean(0)+1e-6); return soften(z,np.broadcast_to(noise,z.shape),p).reshape(-1)       # both symbols bring noise
    def _qam(s,Y):
        H=(Y[:2]*np.conj(s.train[:2])).mean(0); p=constellation(s.bits); out=[]; err=[]; n0=(np.abs(Y[0]*np.conj(s.train[0])-Y[1]*np.conj(s.train[1]))**2)/2; f=s.f-s.f.mean()
        A=np.stack([np.ones(s.pilot.sum()),f[s.pilot]/np.abs(f).max()],1)
        for i,row in enumerate(Y[2:]):
            c=row[s.pilot]*np.conj(H[s.pilot]*s.known[i,s.pilot]); w=np.abs(c); phase=np.angle(c.sum()); r=np.angle(c*np.exp(-1j*phase)); fit=np.linalg.lstsq(A*w[:,None],r*w,rcond=None)[0]
            turn=np.exp(1j*(phase+fit[0]+fit[1]*f/np.abs(f).max())); H=H*turn; g=np.abs((row[s.pilot]*np.conj(H[s.pilot]*s.known[i,s.pilot])).sum())/(np.abs(H[s.pilot])**2).sum(); H=H*g
            z=row/H; near=np.where(s.pilot,s.known[i],p[np.abs(z[:,None]-p).argmin(-1)]); err.append(np.abs(z-near)**2); out.append(z); H=H+.15*(row*np.conj(near)/np.maximum(np.abs(near)**2,.3)-H)
        z=np.array(out)[:,s.data]; noise=np.array(err)[:,s.data].mean(0)+1e-5; s.snr=1/((np.abs(z-s.right)**2).mean(0)+1e-6); return soften(z,np.broadcast_to(noise,z.shape),p).reshape(-1)
    def _mfsk(s,Y):
        M=1<<s.bits; e=(np.abs(Y)**2).reshape(len(Y),-1,M); gain=e.max(-1).mean(0); noise=np.median(e,-1).mean(0)/np.log(2); s.snr=np.maximum(gain/noise-1,1e-3); v=2*np.sqrt(e*gain[:,None])/noise[:,None]
        v=v-np.log(np.sqrt(1+v))*.5; i=np.empty(M,int); i[s.tone]=np.arange(M); order=np.argsort(i); q=v[...,s.tone]    # by value
        val=np.arange(M); return np.stack([q[...,(val>>(s.bits-1-b)&1)==0].max(-1)-q[...,(val>>(s.bits-1-b)&1)==1].max(-1) for b in range(s.bits)],-1).reshape(-1)
    def result(s,soft):
        soft=np.asarray(soft); raw=float(((soft<0).astype(int)!=s.air).mean()); L=np.empty(len(soft)); L[s.order]=soft; got=decode(L[:s.used].reshape(s.blocks,-1),s.n,s.rate)
        good=np.array([np.array_equal(_crc(b[:-32]),b[-32:]) for b in got]); wrong=[not np.array_equal(a[:-32],b) for a,b,g in zip(got,s.payload,good) if g]
        r={'name':s.name,'gross':s.gross,'net':s.net,'seconds':s.duration,'ber_raw':raw,'ber':float((got[:,:-32]!=s.payload).mean()),'blocks':s.blocks,'failed':int((~good).sum()),'undetected':int(sum(wrong)),'goodput':float(good.sum()*(s.n-32)/s.duration)}
        snr=np.asarray(s.snr); width=len(s.k)/s.useful; r['snr_db']=float(db(snr.mean())); r['ebn0_db']=float(db(snr.mean()*width/s.net/(1+s.guard/s.useful) if s.kind!='mfsk' else snr.mean()/s.bits*s.gross/s.net))
        r['capacity']=None if s.kind=='mfsk' else float(np.log2(1+snr).sum()/s.useful); return r
def _line(at,t):
    """The clock through the times of the preambles; those that another sound has moved are left out"""
    if len(at)==1: return 1.,t[0]-at[0]
    best,least=np.zeros(len(at),bool),0.
    for i in range(len(at)):
        for j in range(i):
            m=(t[i]-t[j])/(at[i]-at[j]); off=np.abs(t-t[j]-m*(at-at[j])); good=off<4e-5
            if abs(m-1)<3e-4 and (good.sum(),-off[good].sum())>(best.sum(),-least): best,least=good,off[good].sum()
    if best.sum()<min(3,len(at)): raise Trouble('the preambles do not agree: another sound in the band?')
    return np.polyfit(at[best],t[best],1)
def _crc(bits): return np.unpackbits(np.frombuffer(zlib.crc32(np.packbits(bits).tobytes()).to_bytes(4,'big'),'u1')).astype(int)

class Ladder:
    """Several bursts in one recording"""
    def __init__(s,band,level,bursts):
        s.band,s.bursts=band,bursts; parts,where=[np.zeros(int(LEAD*FS))],LEAD; s.at=[]
        for b in bursts:
            x=b.signal(level); s.at.append(where); parts+=[x,np.zeros(int(GAP*FS))]; where=sum(map(len,parts))/FS
        s.x=np.concatenate(parts+[np.zeros(int(.6*FS))]); s.c=chirp(band,CHIRP,.01)
    def receive(s,x,rate,most=2e-4):
        """The preambles of all bursts give the clock; each burst must still be found by its own"""
        y,own=baseband(x,rate,s.band); c=correlate(y,template(s.c,s.band,own)); at=np.array(s.at)
        # All preambles together, each limited in weight: a single one may be weaker than the next, or than another sound
        n=int(min(1.2*own,len(c)-(at[-1]-at[0]+.01)*own)); w=np.minimum(c/np.median(c),30)
        if n<10: raise Trouble('the recording is too short')
        wide=np.max([w,np.roll(w,1),np.roll(w,-1)],0); first=int(np.argmax(sum(wide[(i:=int(round((a-at[0])*own))):i+n+int(at[0]*own)][:len(wide)-int((at[-1]-at[0])*own)-2] for a in at))); found=[]
        for a in at: near=first+(a-at[0])*own; w=(.004+most*(a-at[0]))*own; found.append(peak(c,max(1,near-max(w,8)),near+max(w,8)))
        t=np.array([q[0] for q in found])/own; stretch,start=_line(at,t); left=(t-start-stretch*at)*1e6; out=[]
        for b,a,q in zip(s.bursts,at,found):
            r=b.result(b.receive(y,own,start+stretch*a,stretch)); r['preamble_db']=float(q[1]); r['rms_dbfs']=b.rms; out.append(r)
        return {'bursts':out,'start':float(start),'stretch':float(stretch),'ppm':float((stretch-1)*1e6),'timing_us':[float(v) for v in left]}
