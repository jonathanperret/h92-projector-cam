"""Signals and receivers of the bench modem.py, and the channel that stands for the air in the simulation. numpy only.
Times are in seconds of the transmitter's clock, which runs at FS. The receivers work on the complex baseband around `f0`."""
import numpy as np
FS=48000
db=lambda p:10*np.log10(np.maximum(p,1e-30))
class Trouble(Exception): pass

class Band:
    """Where a signal lies, and the baseband for it: rate BB, a divisor of FS, at least 1.3 times the width"""
    def __init__(s,low,high):
        s.low,s.high,s.f0=low,high,(low+high)/2
        s.rate=next(r for r in (6000,8000,12000,16000,24000,48000) if r>=1.3*(high-low))
    def __repr__(s): return f'{s.low/1000:g} to {s.high/1000:g} kHz'

# ---- Samples between samples
_TAPS,_FINE=32,2048
def _kernel(cut):
    t=np.arange(_TAPS)-_TAPS//2+1-np.arange(_FINE+1)[:,None]/_FINE
    return cut*np.sinc(cut*t)*np.i0(9*np.sqrt(np.maximum(0,1-(t/(_TAPS/2))**2)))/np.i0(9)
_K=_kernel(1.)
def at(x,where):
    """x at fractional indices; x must be oversampled by 1.25 or so. Zero outside"""
    i=np.floor(where).astype(np.int64); k=np.rint((where-i)*_FINE).astype(np.int64); out=np.zeros(len(where),x.dtype)
    x=np.concatenate([np.zeros(_TAPS,x.dtype),x,np.zeros(_TAPS,x.dtype)]); i=np.clip(i+1+_TAPS//2,0,len(x)-_TAPS)
    for t in range(_TAPS): out+=x[i+t]*_K[k,t]
    return out
def baseband(x,rate,band,margin=300):
    """The analytic signal of the band, mixed down; its own rate"""
    n=len(x); X=np.fft.fft(x); f=np.arange(n)*rate/n
    edge=np.clip(np.minimum(f-(band.low-margin),band.high+margin-f)/margin,0,1); X=2*X*np.sin(np.pi/2*edge)**2
    m=int(np.ceil(n*band.rate/rate)); shift=int(round(band.f0*n/rate)); X=np.roll(X,m//2-shift)[:m]
    y=np.fft.ifft(np.roll(X,-(m//2)))*m/n; own=rate*m/n
    return y*np.exp(-2j*np.pi*(band.f0-shift*rate/n)*np.arange(m)/own),own
def to_clock(y,own,band,start,stretch,count):
    """`count` samples at band.rate of the transmitter's clock, from `start` seconds of the receiver's on; the receiver counts
    `stretch` seconds in one of the transmitter"""
    t=np.arange(count)/band.rate; there=start+stretch*t
    return at(y,there*own)*np.exp(2j*np.pi*band.f0*(there-t))

# ---- Making signals
def fades(n,fade):
    w=np.ones(n); k=min(int(fade*FS),n//2); e=np.sin(np.pi/2*(np.arange(k)+.5)/k)**2; w[:k]=e; w[n-k:]=e[::-1]; return w
def chirp(band,seconds=.25,fade=.02):
    """A linear chirp downwards, 200 Hz away from the edges"""
    n=int(seconds*FS); t=np.arange(n)/FS; b,a=band.low+200,band.high-200
    return np.sin(2*np.pi*(a*t+(b-a)*t*t/2/seconds))*fades(n,fade)
def bandpass(x,band,edge=100):
    X=np.fft.rfft(x); f=np.fft.rfftfreq(len(x),1/FS); return np.fft.irfft(X*np.clip(np.minimum(f-band.low+edge,band.high+edge-f)/edge,0,1),len(x))
def leak(x,below=16000,frame=.02):
    """The most that a frame of 20 ms has below 16 kHz, in dB of the signal's mean power while it sounds"""
    X=np.fft.rfft(np.concatenate([np.zeros(FS//2),x,np.zeros(FS//2)])); f=np.fft.rfftfreq(len(x)+FS,1/FS)
    X[f>below]=0; n=int(frame*FS); low=np.fft.irfft(X,len(x)+FS); low=low[:len(low)//n*n].reshape(-1,n)
    return db((low**2).mean(1).max()/(x[x!=0]**2).mean())

# ---- The channel of the simulation: what sweep.py saw at the camera with peak and volume at -57 dB, tones above the noise in 40 Hz
SEEN={17000:19,18000:19,18500:15,19000:17,19500:12,20000:10,20500:14,21000:11,21500:3,22000:5}
def simulate(x,rate,spread=.005,ppm=40,seed=1,bonus=0,clip=.5,delay=.1,tail=.5,full=0):
    """What the camera's microphone gives of x, and what the capacity is for a peak of 1: a direct path and an exponential tail of `spread` RMS, the speaker's response, soft
    clipping, noise at the camera's level, loud noise below 3 kHz, another clock. `bonus` lowers the noise, in dB. A volume of 0 dB"""
    g=np.random.default_rng(seed); n=len(x)+int((delay+tail+.3)*FS); x=np.tanh(x/clip)*clip if clip else x
    # RMS spread of an exponential tail with as much power as the direct path: 0.866 of its constant
    h=np.zeros(n); k=int(12*spread*FS); h[1:k+1]=g.normal(size=k)*np.exp(-np.arange(k)/FS/(2*spread/.866)); h/=np.sqrt((h**2).sum()); h[0]=1; h/=np.sqrt(2)
    f=np.fft.rfftfreq(2*n,1/FS); gain=10**((np.interp(f,list(SEEN),list(SEEN.values()))-90)/20)/(10**(-57/20)/np.sqrt(2))
    y=np.fft.irfft(np.pad(np.fft.rfft(x,2*n)*np.fft.rfft(h,2*n)*gain,(0,n)),4*n)*2      # at 2 FS
    simulate.true=lambda band,peak:_true(gain[(f>=band.low)&(f<=band.high)]*np.abs(np.fft.rfft(h,2*n))[(f>=band.low)&(f<=band.high)],f[1]-f[0],bonus,peak)
    count=int((len(x)/FS+delay+tail)*rate); t=np.arange(count)/rate/(1+ppm*1e-6)-delay
    y=at(y,np.maximum(t,-1)*2*FS)
    N=np.fft.rfft(g.normal(size=count)); q=np.fft.rfftfreq(count,1/rate); sigma=np.sqrt(10**((-90-bonus)/10)/40*rate/2)
    y=y+np.fft.irfft(N*(1+30*(q<3000)),count)*sigma
    return np.rint(y*32768).clip(-32768,32767)/32768 if bonus<10 else y

def _true(g,step,bonus,peak): return capacity(g*g,np.full(len(g),2*10**((-90-bonus)/10)/40),step,peak**2)

# ---- Synchronisation
def correlate(y,template):
    n=len(y)+len(template); c=np.fft.ifft(np.fft.fft(y,n)*np.conj(np.fft.fft(template,n)))[:len(y)]; return np.abs(c)/np.sqrt((np.abs(template)**2).sum())
def template(x,band,own): return at(baseband(np.pad(x,(0,FS//10)),FS,band)[0],np.arange(int(len(x)/FS*own))*band.rate/own*1.)
def peak(c,a,b):
    """The highest point of c between a and b, to a fraction of a sample, and how far it is above the median, in dB"""
    a=max(1,int(a)); b=min(len(c)-1,int(b))
    if b-a<10: raise Trouble('the recording is too short')
    i=a+int(np.argmax(c[a:b])); l,m,r=c[i-1:i+2]; d=l-2*m+r
    return i+(0 if d==0 else .5*(l-r)/d),2*db(m/np.median(c[a:b]))

# ---- The sounding
class Sounding:
    """Silence, chirp, gap, a periodic multitone at full level and at two lower ones, silence, chirp"""
    PERIOD,STEPS=.2,(0,-6,-12)
    def __init__(s,band,peak_level,times=(2.0,.8,.8)):
        """times: seconds at each of the levels. One tone of 16 stays empty: what is found there is distortion"""
        s.band=band; n=round(s.PERIOD*FS); k=np.arange(int(np.ceil((band.low+50)*s.PERIOD)),int((band.high-50)*s.PERIOD)+1); s.k=k
        s.on=np.arange(len(k))%16!=8; X=np.zeros(n//2+1,complex)
        X[k]=s.on*np.exp(1j*np.pi*np.arange(len(k))**2/len(k)); one=np.fft.irfft(X,n)
        for _ in range(60):       # lowers the peaks, with the phases alone
            one=np.clip(one,-(m:=.8*np.abs(one).max()),m); X[k]=s.on*np.exp(1j*np.angle(np.fft.rfft(one)[k])); one=np.fft.irfft(X,n)
        a=10**(peak_level/20); one*=a/np.abs(at(np.tile(np.fft.irfft(np.pad(X,(0,3*(n//2))),4*n),3),np.arange(4*n)*1.+4*n)).max()/4; s.one=one
        s.papr=db(np.abs(one).max()**2/(one**2).mean()); s.X=np.fft.rfft(one)[k]*2/n
        c=chirp(band)*a; parts=[np.zeros(int(.6*FS)),c,np.zeros(int(.2*FS))]; where=.6+len(c)/FS+.2; s.segments=[]
        for step,t in zip(s.STEPS,times):
            p=round(t/s.PERIOD); w=np.tile(one,p)*fades(p*n,.02)*10**(step/20); parts.append(w); s.segments.append((step,where,p)); where+=t
        s.silence=(where+.15,where+.15+.8); parts+=[np.zeros(FS),c,np.zeros(int(.2*FS))]
        s.x=np.concatenate(parts); s.first,s.last=.6,where+1.; s.c=c; s.rms=20*np.log10(np.sqrt((c**2).mean()/np.mean(fades(len(c),.02)**2)))
        s.sound=(.6,where)          # from, to: where something sounds, for the look below 16 kHz
    def receive(s,x,rate):
        band=s.band; y,own=baseband(x,rate,band); T=template(s.c,band,own); c=correlate(y,T)
        # The first chirp comes in the first second or so, for the devices take a while; the last one so much later
        a,sure=peak(c,0,min(len(c),(s.first+1.2)*own)); b,sure2=peak(c,a+(s.last-s.first-.02)*own,a+(s.last-s.first+.02)*own)
        if min(sure,sure2)<12: raise Trouble(f'the chirps are not found: {sure:.0f} and {sure2:.0f} dB above the rest')
        stretch=(b-a)/own/(s.last-s.first); start=a/own-stretch*s.first
        z=to_clock(y,own,band,start,stretch,int((s.last+.1)*band.rate))
        n=round(s.PERIOD*band.rate); bins=np.round(s.k/s.PERIOD-band.f0).astype(int); f=s.k/s.PERIOD
        # f0 is on the grid of 5 Hz or in its middle; the mixer takes care of the rest
        off=band.f0*s.PERIOD%1; idx=np.round(s.k-band.f0*s.PERIOD+off).astype(int); turn=np.exp(2j*np.pi*off/s.PERIOD*np.arange(len(z))/band.rate); z=z*turn
        def periods(t,p): i=round(t*band.rate); return np.fft.fft(z[i:i+p*n].reshape(p,n),axis=1)[:,idx%n]/n
        seg=[periods(t+s.PERIOD,p-2) for _,t,p in s.segments]        # without the first period, not steady yet, and the last, which fades
        # The multitone starts anywhere in the mixer's turn: the phase that this gives is the same for all tones
        main=seg[0]; j=np.arange(len(main)); tries=np.linspace(-1e-5,1e-5,161)      # delay from one period to the next: 50 ppm more or less
        power=[(np.abs((main*np.exp(2j*np.pi*f*d*j[:,None])).sum(0))**2)[s.on].sum() for d in tries]; d=tries[int(np.argmax(power))]; ref=(main*np.exp(2j*np.pi*f*d*j[:,None])).mean(0)
        for _ in range(2):
            drift=[_delay(p*np.conj(ref),f,s.on) for p in main]; ref=np.mean([p*np.exp(2j*np.pi*f*d) for p,d in zip(main,drift)],0)
        flat=np.array([p*np.exp(2j*np.pi*f*d) for p,d in zip(main,drift)]); H=flat.mean(0)
        var=(np.abs(flat-H)**2).sum(0)/(len(flat)-1); quiet=periods(s.silence[0],int((s.silence[1]-s.silence[0])/s.PERIOD+.01)); N=smooth((np.abs(quiet)**2).mean(0),9)
        X=np.where(s.on,s.X,1); h=fill(np.where(s.on,H/X,0),s.on); r={}
        t=np.arange(len(drift))*s.PERIOD; slope,_=np.polyfit(t,drift,1)
        r['ppm']=((stretch*(1+slope))-1)*1e6; r['wander_us']=float(np.std(np.array(drift)-np.polyval(np.polyfit(t,drift,1),t))*1e6)
        r['chirp_db']=[float(sure),float(sure2)]; r['papr_db']=float(s.papr); r['start']=float(start)
        # Power that a tone of the full peak has at the microphone, over the noise in 40 Hz: as sweep.py gives it
        # Over 100 Hz where the noise would make it look uneven, which water-filling would take for good places
        X2=np.abs(s.X[s.on]).mean()**2; raw=np.abs(h)**2-smooth(var,33)/len(flat)/X2; poor=(np.abs(h)**2).mean()<30*var.mean()/len(flat)/X2
        gain=np.maximum(smooth(raw,21) if poor else raw,1e-30); peak2=(np.abs(s.c).max()**2)   # |amplitude| of a tone at the peak
        N0=N/(1/s.PERIOD)*1.0                                                                    # power of the complex envelope in 1 Hz
        r['f'],r['gain'],r['noise']=f,gain,N0; r['snr40']=db(smooth(gain,9)*peak2/(N0*40))
        r['var_db']=float(db(var[s.on].mean()/N[s.on].mean())); r['signal_db']=float(db((np.abs(H[s.on])**2).mean()/N[s.on].mean()))
        empty=~s.on; r['distortion_db']=float(db(max(1e-9,((np.abs(H[empty])**2).mean()-var[empty].mean()/len(flat))/(np.abs(H[s.on])**2).mean())))
        r['distortion_floor_db']=float(db(var[empty].mean()/len(flat)/(np.abs(H[s.on])**2).mean()))
        r|=capacity(gain,N0,1/s.PERIOD,peak2)
        # Distortion, and what changes from one period to the next, disturb data like noise; both grow with the signal, whose power here is that of the multitone
        E=np.interp(f,f[~s.on],np.convolve(np.pad((np.abs(H[~s.on])**2-var[~s.on]/len(flat)),2,'edge'),np.ones(5)/5,'valid')); D=np.maximum(smooth(var,33)+np.maximum(E,0),N)*s.PERIOD
        c=capacity(gain*np.abs(s.X[s.on]).mean()**2/peak2*(len(f)/s.PERIOD)/(1/s.PERIOD),D,1/s.PERIOD,peak2); r['capacity_real']=c['capacity']; r['noise_real']=D
        r|=spread(h,f,N/len(flat)/np.abs(s.X[s.on]).mean()**2)
        on=s.on; noise=var[on].sum(); power=(np.abs(H[on])**2).sum()-noise/len(flat); line=np.polyfit(t,drift,1); r['steps']=[]
        for (step,t1,_),q in zip(s.segments[1:],seg[1:]):
            m=np.array([p*np.exp(2j*np.pi*f*np.polyval(line,t1-s.segments[0][1]+i*s.PERIOD)) for i,p in enumerate(q)]).mean(0)      # the clock goes on as it did
            r['steps'].append([step,float(20*np.log10(abs((m[on]*np.conj(H[on])).sum())/power))])
        r['periods_db']=[float(20*np.log10(abs((p[on]*np.conj(H[on])).sum())/(power+noise/len(flat)))) for p in flat]
        r['correlation']=[1.]+[float(abs((flat[0][on]*np.conj(p[on])).sum())/power) for p in flat[1:]]
        r['averaged']=bool(poor); r['fine']=stretch*(1+slope); return r
def _delay(c,f,on,most=2e-5):
    """The delay, within a cycle of the band, that explains the phases of c"""
    d=np.linspace(-most,most,81); v=(np.exp(2j*np.pi*np.outer(d,f[on]))@c[on]).real; i=int(np.clip(np.argmax(v),1,79)); l,m,r=v[i-1:i+2]
    return d[i]+(d[1]-d[0])*(0 if l-2*m+r==0 else .5*(l-r)/(l-2*m+r))
def smooth(v,n): k=np.ones(n); return np.convolve(v,k,'same')/np.convolve(np.ones(len(v)),k,'same')
def fill(H,on):
    """The empty tones from their neighbours: the impulse response has no part in the second half of the period"""
    H=H.astype(complex); n=len(H); i=np.arange(n); peak=np.argmax(np.abs(np.fft.ifft(H))); H=H*np.exp(2j*np.pi*i*peak/n)
    H[~on]=np.interp(i[~on],i[on],H[on].real)+1j*np.interp(i[~on],i[on],H[on].imag)
    for _ in range(30):
        h=np.fft.ifft(H); h[int(.55*n):int(.9*n)]=0; H[~on]=np.fft.fft(h)[~on]
    return H*np.exp(-2j*np.pi*i*peak/n)
def capacity(gain,N0,step,peak2):
    """Bit/s with the power of a constant envelope at this peak, which is that of the complex envelope: flat, and by water-filling"""
    g=gain/N0; n=len(g); flat=step*np.log2(1+g*peak2/(n*step)).sum(); inv=np.sort(1/g); total=peak2/step
    level=(total+np.cumsum(inv))/np.arange(1,n+1); k=np.nonzero(level>inv)[0][-1]; mu=level[k]; used=step*(k+1)
    return {'capacity_flat':float(flat),'capacity':float(step*np.log2(np.maximum(mu*g,1)).sum()),'capacity_width':float(used),'pn0_db':float(db(g.mean()*peak2))}
def spread(H,f,noise):
    """Delay spread from the power-delay profile, above the noise, and the coherence bandwidth"""
    n=len(H); w=np.hanning(n); h=np.fft.ifft(H*w,4*n); p=np.abs(h)**2; dt=1/(4*n*(f[1]-f[0])); i=int(np.argmax(p)); p=np.roll(p,int(.25*4*n)-i); first=int(.25*4*n)
    t=(np.arange(4*n)-first)*dt; far=(t>.6*t[-1])|(t<-.02); floor=np.median(p[far])/np.log(2); q=np.where((t>-.003)&(t<.6*t[-1]),p-floor,0)
    last=np.nonzero((smooth(p,8)>3*floor)&(t>=0))[0]; run=np.nonzero(np.diff(last)>int(.005/dt))[0]; end=last[run[0]] if len(run) else (last[-1] if len(last) else first)
    q=np.where(t<=t[end],np.maximum(q,0),0); q/=q.sum(); m=(q*t).sum(); part=np.cumsum(q); r={'rms_ms':float(np.sqrt((q*(t-m)**2).sum())*1e3)}
    for name,x in ('90',.9),('99',.99): r[f'within_{name}_ms']=float((t[np.searchsorted(part,x)]-t[np.searchsorted(part,(1-x)/2)])*1e3)
    for x in (10,20): above=np.nonzero((smooth(p,3)>p.max()*10**(-x/10))&(t<=t[end])&(t>-.003))[0]; r[f'excess_{x}_ms']=float((t[above[-1]]-t[above[0]])*1e3)
    r['range_db']=float(db(p.max()/floor)); keep=(t>-.003)&(t<.1); r['profile']=[(t[keep][::4]*1e3).round(3).tolist(),db(p[keep][::4]/p.max()).round(1).tolist()]
    step=f[1]-f[0]; c=np.abs([(q*np.exp(-2j*np.pi*l*step*t)).sum() for l in range(n//2)])      # the transform of the profile
    for x in (.9,.5): below=np.nonzero(c<x)[0]; r[f'coherence_{int(x*100)}_hz']=float(below[0]*step) if len(below) else None
    return r

# ---- What may be heard
def audible(x,rate,quiet,loud,period=None):
    """quiet, loud: windows (from, to) in seconds of the receiver. Below 16 kHz, in third octaves from 200 Hz: how far the power of the quiet frames of 50 ms (5th percentile) is higher while
    something steady sounds than in silence: sounds of the room come and go, what the signal causes is in every frame; and with a period in seconds of the receiver, the part that comes back with it. Numbers only"""
    n=int(.05*rate); w=np.hanning(n); f=np.fft.rfftfreq(n,1/rate); centres=200*2**(np.arange(19)/3); out={'hz':centres.round().tolist()}
    def bands(windows):
        i=np.concatenate([np.arange(max(0,int(a*rate)),int(b*rate)-n+1,n//2) for a,b in windows])
        if len(i)<3: raise Trouble('too little silence to compare with')
        P=np.abs(np.fft.rfft(x[i[:,None]+np.arange(n)]*w,axis=1))**2*4/(n*(w**2).sum())       # so that a sine of 1 gives 1 in all
        return np.percentile(np.stack([P[:,(f>=c*2**(-1/6))&(f<min(16000,c*2**(1/6)))].sum(1) for c in centres]),5,axis=1)
    q=np.max([bands([w]) for w in quiet],0); l=bands(loud)
    out['silence_db']=db(q).round(1).tolist(); out['more_db']=(db(l)-db(q)).round(1).tolist(); out['worst_db']=float(max(out['more_db']))
    if period:
        a,count,T=period; m=round(T*FS); t=a+(np.arange(count*m)/m).reshape(count,m)*T; y=np.interp(t.ravel()*rate,np.arange(len(x)),x).reshape(count,m)
        Y=np.fft.rfft(y,axis=1)*2/m; k=np.fft.rfftfreq(m,1/FS); mean=np.abs(Y.mean(0))**2; var=np.abs(Y-Y.mean(0)).__pow__(2).sum(0)/(count-1)/count
        # What comes back must be three standard deviations above chance, or this limit stands for it
        out['products_db'],out['products_seen']=[],[]
        for c in centres:
            i=(k>=c*2**(-1/6))&(k<min(16000,c*2**(1/6))); power=(mean-var)[i].sum(); limit=3*np.sqrt((var[i]**2).sum()*count/(count-1)); out['products_db'].append(round(float(db(max(power,limit))),1)); out['products_seen'].append(bool(power>limit))
        out['products_above_silence_db']=(np.array(out['products_db'])-db(q)).round(1).tolist()
    return out
