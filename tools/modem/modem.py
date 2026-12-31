"""How fast can data go by sound near 20 kHz? The Mac plays, the camera or the Mac itself records, and the receivers work on the recording.
    PY=$(python3 tools/modem/modem.py python)      an environment outside of the repository, made if missing: numpy and pyusb
    $PY tools/modem/modem.py sounding --simulate   the channel of the simulation: no sound, no recording
    $PY tools/modem/modem.py sounding --loopback   the Mac's speakers to its own microphone
    $PY tools/modem/modem.py sounding --camera     the Mac's speakers to the camera, on which the app `sweep` runs (sdk/h92/examples/sweep)
    $PY tools/modem/modem.py ladder --loopback     modulations of growing rate, one after the other
        --level DB     peak in dB of full scale. If not given, -57 less the system volume
        --band LOW HIGH in Hz, 17000 22000 if not given        --speaker both|left|right
        --ppm N        with --loopback, a clock offset made afterwards: speakers and microphone have one clock
        --burst ...    of `ladder`: a candidate of one's own, as KIND:BITS:USEFUL:GUARD:RATE:PAPR:SECONDS; several times
        --dry-run      says what would be played, and does nothing
        --keep         keeps the recording, 16 to 23 kHz only, in a temporary directory, and says where: a better receiver can try it again
        --replay FILE  such a recording once more
**The mute and volume keys are the emergency stop.** A run stops at once if the speakers are muted or their volume is below what it was
at the first run, and no other starts until somebody has given the word `resume` instead of `sounding`.
Neither the output nor the volume is changed. Results: numbers (JSON) and a chart in build/ beside this script."""
import argparse,json,os,subprocess,sys,tempfile,time
HERE=os.path.dirname(os.path.abspath(__file__)); BUILD=HERE+'/build'; STATE=BUILD+'/state.json'; TEMPORARY=os.path.join(tempfile.gettempdir(),f'h92-modem-{os.getuid()}')
USUAL=-57                       # peak and volume, in dB
CAMERA=(-37,-30)                # the most for the camera: peak and volume, peak
LOOPBACK=0
LOUD=-37                        # above it, in the loopback: only 18 to 21.5 kHz, and sound of 5 s at most, then as long a pause
STEP=10                         # dB above the last level that was clean
def environment():
    d=TEMPORARY+'/venv'; python=d+'/bin/python'
    if not os.path.exists(python): subprocess.run([sys.executable,'-m','venv',d],check=True); subprocess.run([python,'-m','pip','install','-q','numpy','pyusb'],check=True)
    return python
def state():
    try:
        with open(STATE) as f: return json.load(f)
    except FileNotFoundError: return {}
def remember(**new):
    os.makedirs(BUILD,exist_ok=True); s=state()|new
    with open(STATE,'w') as f: json.dump(s,f)

# ---- What may sound
def sounds(x,rate=48000):
    """Seconds of sound in all: gaps are too short to count as pauses, so all of it is taken as one burst"""
    return float((x!=0).sum()/rate)
def objection(x,level,volume,band,camera,clean):
    """Why this may not sound, if so. clean: the last sum in this band after which nothing was heard below 16 kHz"""
    import dsp
    total=level+volume
    if camera:
        if total>CAMERA[0]+.01 or level>CAMERA[1]+.01: return f'refused for the camera: peak {level:g} dB, with the volume {total:g}; at most {CAMERA[1]} and {CAMERA[0]}'
    elif total>LOOPBACK+.01 or level>.01: return f'refused: peak {level:g} dB, with the volume {total:g}'
    elif total>(USUAL if clean is None else max(USUAL,clean+STEP))+.01: return f'refused: {total:g} dB; the last clean level is '+('none' if clean is None else f'{clean:g}')+f', and a step has {STEP} dB at most'
    if band.low<17000 or band.high>22000: return 'refused: not between 17 and 22 kHz'
    if total>LOUD+.01:
        if band.low<18000 or band.high>21500: return f'refused: above {LOUD} dB only 18 to 21.5 kHz'
        if sounds(x)>5: return f'refused: {sounds(x):.1f} s of sound'
    if (l:=dsp.leak(x))>-60: return f'refused: {l:.0f} dB below 16 kHz'
def program():
    source,made=HERE+'/play.swift',BUILD+'/play'
    if not os.path.exists(made) or os.path.getmtime(made)<os.path.getmtime(source): os.makedirs(BUILD,exist_ok=True); subprocess.run([sys.executable,HERE+'/../heavy.py','swiftc','-O','-swift-version','5',source,'-o',made],check=True)
    return made
def devices(): return json.loads(subprocess.run([program(),'devices'],capture_output=True,check=True).stderr)
def play(x,limit,base,speaker,pause,record=True):
    """The recording. An emergency stop is remembered"""
    import numpy as np
    r=subprocess.run([program(),str(limit),str(base),speaker,str(pause)]+['--record']*record,input=x.astype('<f4').tobytes(),capture_output=True)
    said=(r.stderr.decode().strip().splitlines() or ['{}'])[-1]
    if r.returncode==3: remember(stopped=json.loads(said)['error'])
    if r.returncode: sys.exit('STOPPED: '+(json.loads(said).get('error',said) if said.startswith('{') else said))
    return np.frombuffer(r.stdout,'<f4').astype(float)
def cleanest(s,band):
    """The highest clean level of this band, or of a wider one around it"""
    return max((v for k,v in s.get('clean',{}).items() if (q:=[int(float(w)*1000) for w in k.split()[:3:2]])[0]<=band.low and q[1]>=band.high),default=None)
def loopback(x,o,band):
    d=devices(); s=state(); base=s.get('base',d['db']); volume=d['db']
    if d['muted'] or volume<base-.01: remember(stopped='the speakers are muted, or their volume was turned down'); s=state()
    if s.get('stopped'): sys.exit(f"EMERGENCY STOP: {s['stopped']}. Nothing sounds until the word resume is given")
    if d['permission'] in ('refused','restricted'): sys.exit('STOPPED: macOS does not let this terminal use the microphone')
    remember(base=base); total=o.level+volume
    if why:=objection(x,o.level,volume,band,False,cleanest(s,band)): sys.exit(why)
    return play(x,total,volume,o.speaker,sounds(x) if total>LOUD else .5)

# ---- The runs
def heard_below(x,rate,s,r):
    """What came below 16 kHz while the multitone sounded, against the louder of the silences before and after"""
    import dsp
    zero=r['start']; _,t,p=s.segments[0]; T=s.PERIOD*r['fine']; quiet=[(max(0,zero-.1),zero+s.first-.05),(zero+s.silence[0]*r['fine'],zero+s.silence[1]*r['fine'])]
    a=dsp.audible(x,rate,quiet,[(zero+t+.1,zero+t+p*s.PERIOD-.1)],(zero+t*r['fine']+T,p-2,T))
    seen=[q for q,y in zip(a['products_above_silence_db'],a['products_seen']) if y]; a['products_worst_db']=max(seen) if seen else None; a['clean']=bool(a['worst_db']<=3 and (not seen or max(seen)<0)); return a
def disturbed(x,rate,s,r):
    """Other sounds in the band: before the first chirp, in the silence, or the gain jumps about. None if all is quiet"""
    import numpy as np,dsp
    b=dsp.Band(17000,22000); y,own=dsp.baseband(x,rate,b); z=r['start']; e=dsp.db(np.abs(y)**2); q=lambda a,c:e[max(0,int((z+a)*own)):int((z+c)*own)]
    quiet=np.r_[q(.1,.55),q(*s.silence)]; quiet=quiet[:len(quiet)//80*80].reshape(-1,80); p=10*np.log10((10**(quiet/10)).mean(1)); jump=max(r['periods_db'])-min(r['periods_db'])
    if p.max()>np.median(p)+10: return f'a sound {p.max()-np.median(p):.0f} dB above the noise of the band in the silences'
    if jump>2 and r['signal_db']>10: return f'the gain changes by {jump:.1f} dB from one period to another'
def print_sounding(r,where):
    import numpy as np
    print(f"\nSOUNDING, {where}")
    print(f"  Peak {r['level']:g} dBFS, volume {r['volume']:g} dB, together {r['level']+r['volume']:g} dB; {r['band'][0]/1000:g} to {r['band'][1]/1000:g} kHz")
    print('  Tone of this peak above the noise in 40 Hz, median over 500 Hz:'); f,q=np.array(r['f']),np.array(r['snr40'])
    print('   '+'  '.join(f'{c/1000:g} kHz {np.median(q[abs(f-c)<=250]):.0f}' for c in range(int(r['band'][0])+500,int(r['band'][1]),500))+' dB')
    print(f"  P/N0 {r['pn0_db']:.1f} dB-Hz. Capacity {r['capacity_flat']:.0f} bit/s with a flat spectrum, {r['capacity']:.0f} by water-filling over {r['capacity_width']:.0f} Hz")
    print(f"  Capacity with the multitone's power, and with its distortion and the changes of the channel counted as noise: {r['capacity_real']:.0f} bit/s")
    print(f"  Delay spread {r['rms_ms']:.2f} ms RMS; 90 % of the energy within {r['within_90_ms']:.1f} ms, 99 % within {r['within_99_ms']:.1f}; -20 dB after {r['excess_20_ms']:.1f} ms ({r['range_db']:.0f} dB from the peak to the noise)")
    print(f"  Coherence bandwidth {r['coherence_90_hz']} Hz at 0.9, {r['coherence_50_hz']} Hz at 0.5. Correlation of the channel over {.2*(len(r['correlation'])-1):.1f} s: {r['correlation'][-1]:.3f}")
    print(f"  Clock {r['ppm']:+.2f} ppm; what is left of the delay after a straight line {r['wander_us']:.2f} us RMS")
    print('  Linearity: '+', '.join(f'{a:g} dB gave {b:.2f}' for a,b in r['steps'])+f"; gain during the first segment from {min(r['periods_db']):+.2f} to {max(r['periods_db']):+.2f} dB")
    print(f"  Distortion in the empty tones {max(r['distortion_db'],r['distortion_floor_db']):.0f} dB of the signal"+(' at most: the noise hides less' if r['distortion_db']<r['distortion_floor_db'] else '')+f"; noise with the signal {r['var_db']:+.1f} dB of that in silence")
    if r['disturbed']: print(f"  DISTURBED: {r['disturbed']}. The figures above say little: once more")
    if a:=r.get('below'): print(f"  Below 16 kHz: at most {a['worst_db']:+.1f} dB more than in the silence before and after; what repeats with the signal: "+('nothing found' if a['products_worst_db'] is None else f"{a['products_worst_db']:+.0f} dB of that silence, at worst")+'. '+('CLEAN' if a['clean'] else 'NOT CLEAN, or the room was loud all the time: once more, or a step back'))
def sounding(o,band):
    import numpy as np,dsp
    s=dsp.Sounding(band,o.level,(4.4,.8,.8) if o.camera or o.simulate else (2.,.8,.8))
    print(f"Plays {len(s.x)/48000:.1f} s, of which {sounds(s.x):.1f} s of sound; peak {o.level:g} dBFS, chirp {s.rms:.1f} dBFS RMS, multitone {o.level-s.papr:.1f} dBFS RMS; below 16 kHz {dsp.leak(s.x):.0f} dB of the signal")
    x,rate,where,below=record(s.x,o,band); r=s.receive(x,rate)
    r|={'level':o.level,'volume':o.volume,'band':[band.low,band.high],'where':where,'speaker':o.speaker}
    r['disturbed']=disturbed(x,rate,s,r)
    if below: r['below']=heard_below(x,rate,s,r)
    print_sounding(r,where); save(r,o,band,'sounding'); return r
STEPS=['mfsk:3:30:6:1/2:3:1.2','mfsk:4:20:5:1/2:4:.8','dpsk:1:40:8:1/2:5:.8','dpsk:2:40:8:1/2:5:.8','dpsk:3:40:8:3/4:7:.8']
def foreign(x,rate,quiet,loud):
    """Another sound from 16 to 23 kHz: in a gap, or a frame of 20 ms far louder than the rest of its burst. None if there is none"""
    import numpy as np,dsp
    b=dsp.Band(16000,23000); y,own=dsp.baseband(x,rate,b); n=int(.02*own); power=lambda a,c:dsp.db((np.abs(y[max(0,int(a*own)):int(c*own)][:int((c-max(a,0))*own)//n*n].reshape(-1,n))**2).mean(1))
    gaps=np.concatenate([power(*w) for w in quiet]); bursts=[power(*w) for w in loud]; low=min(np.median(p) for p in bursts)
    if gaps.max()>low-6 and gaps.max()>np.median(gaps)+15: return f'a sound in a gap, {gaps.max()-low:+.0f} dB of the weakest burst'
    for i,p in enumerate(bursts):
        if p.max()>np.median(p)+6: return f'a sound during burst {i+1}, {p.max()-np.median(p):.0f} dB above the burst'
        if np.median(p)>np.median([np.median(q) for q in bursts])+8: return f'a sound through all of burst {i+1}'
def ladder(o,band):
    import numpy as np,dsp,data
    bursts=[]
    for w in o.burst or STEPS:
        kind,bits,useful,guard,rate,papr,seconds=w.split(':'); name={'mfsk':f'{1<<int(bits)}-FSK','dpsk':['','DBPSK','DQPSK','D8PSK','D16PSK'][min(4,int(bits))],'qam':{1:'BPSK',2:'QPSK'}.get(int(bits),f'{1<<int(bits)}-QAM')}[kind]
        bursts.append(data.Burst(f'{name} {float(useful):g}+{float(guard):g} ms {rate}',band,kind,int(bits),float(useful),float(guard),rate,float(seconds),float(papr),seed=len(bursts)+1))
    s=data.Ladder(band,o.level,bursts); print(f"Plays {len(s.x)/48000:.1f} s, of which {sounds(s.x):.1f} s of sound; peak {o.level:g} dBFS; below 16 kHz {dsp.leak(s.x):.0f} dB of the signal")
    x,rate,where,below=record(s.x,o,band); r=s.receive(x,rate)
    r|={'level':o.level,'volume':o.volume,'band':[band.low,band.high],'where':where,'speaker':o.speaker}
    if below:
        z,q=r['start'],r['stretch']; a=r['below']=dsp.audible(x,rate,[(max(0,z-.1),z+data.LEAD-.05),(z+(len(s.x)/48000-.45)*q,z+(len(s.x)/48000-.02)*q)],[(z+t*q+data.CHIRP+b.guard+.03,z+(t+b.duration)*q-.03) for t,b in zip(s.at,bursts)]); a['clean']=a['worst_db']<=3
    z,q=r['start'],r['stretch']; r['disturbed']=foreign(x,rate,[(z+.1,z+data.LEAD-.05)]+[(z+(t+b.duration+.07)*q,z+(t+b.duration+data.GAP-.01)*q) for t,b in zip(s.at,bursts)],[(z+(t+data.CHIRP+b.guard)*q+.02,z+(t+b.duration)*q-.02) for t,b in zip(s.at,bursts)])
    if (n:=sum(abs(v)>40 for v in r['timing_us'])): r['disturbed']=r['disturbed'] or f'{n} preambles are not where the others say'
    print_ladder(r,where); save(r,o,band,'ladder'); return r
def print_ladder(r,where):
    print(f"\nLADDER, {where}\n  Peak {r['level']:g} dBFS, volume {r['volume']:g} dB; {r['band'][0]/1000:g} to {r['band'][1]/1000:g} kHz; clock {r['ppm']:+.1f} ppm; preambles off by "+', '.join(f'{v:.0f}' for v in r['timing_us'])+' us')
    print(f"  {'':24}{'gross':>8}{'net':>8}{'BER':>9}{'after':>9}{'blocks':>9}{'SNR':>7}{'Eb/N0':>7}{'capacity':>9}{'GOODPUT':>9}\n  {'':24}{'bit/s':>8}{'bit/s':>8}{'raw':>9}{'FEC':>9}{'failed':>9}{'dB':>7}{'dB':>7}{'bit/s':>9}{'bit/s':>9}")
    for b in r['bursts']: print(f"  {b['name']:24}{b['gross']:8.0f}{b['net']:8.0f}{b['ber_raw']:9.4f}{b['ber']:9.4f}{str(b['failed'])+'/'+str(b['blocks']):>9}{b['snr_db']:7.1f}{b['ebn0_db']:7.1f}{('%.0f'%b['capacity']) if b['capacity'] else '':>9}{b['goodput']:9.0f}")
    print('  Net and goodput count the preamble, the guard, the FEC and the CRC. The capacity is that of the SNR measured on this burst, distortion included')
    if r['disturbed']: print(f"  DISTURBED: {r['disturbed']}. Once more")
    if a:=r.get('below'): print(f"  Below 16 kHz: at most {a['worst_db']:+.1f} dB more than in the silence before and after. "+('CLEAN' if a['clean'] else 'NOT CLEAN, or the room was loud all the time: once more, or a step back'))
def of_camera(x,o,band):
    """The camera records while the Mac plays. Take your turn first (tools/camqueue)"""
    import zlib,numpy as np
    sys.path.insert(0,HERE+'/../sweep'); import sweep
    d=devices(); s=state(); base=s.get('base',d['db'])
    if d['muted'] or d['db']<base-.01: remember(stopped='the speakers are muted, or their volume was turned down'); s=state()
    if s.get('stopped'): sys.exit(f"EMERGENCY STOP: {s['stopped']}. Nothing sounds until the word resume is given")
    remember(base=base)
    if why:=objection(x,o.level,d['db'],band,True,None): sys.exit(why)
    seconds=len(x)/48000+.5
    if seconds>10: sys.exit(f'refused: {seconds:.1f} s, and the camera records 10 s')
    try:
        camera=sweep.Camera(sweep.usb_link.Link(wait=3)); n=round(seconds*47872); camera.ask(f'r {n}','recording'); play(x,o.level+d['db'],d['db'],o.speaker,0,False)
        at,count,rate,lost,low,high,mean,crc=[int(q) for q in camera.answer('recorded',4)]; b=camera.link.read(at,(2*count+3)&~3)[:2*count]
    except (sweep.Trouble,sweep.usb_link.Refused,OSError,RuntimeError) as e: sys.exit(f'STOPPED: {e}')
    if zlib.crc32(b)!=crc: sys.exit('STOPPED: the samples arrived damaged')
    print(f"The camera: {count} samples at {rate/1000:.1f} a second, {lost} lost, from {low} to {high}, mean {mean}; CRC right"); return np.frombuffer(b,'<i2')/32768,rate/1000
def record(x,o,band):
    """Samples, their rate, a label, and whether the part below 16 kHz is there"""
    import numpy as np,dsp
    if o.replay:
        with np.load(o.replay) as d: return d['x'].astype(float),float(d['rate']),str(d['where'])+', once more',False
    if o.simulate: return dsp.simulate(x*10**(o.volume/20),47872.34,spread=o.spread/1000,ppm=40 if o.ppm is None else o.ppm,bonus=o.bonus),47872.34,f'SIMULATION, delay spread {o.spread:g} ms',False
    if o.camera: (y,rate),where=of_camera(x,o,band),'from the Mac to the camera'
    else: y=loopback(x,o,band); rate=48000.; where='LOOPBACK on the Mac, not the camera'
    if o.ppm and not o.camera: y=dsp.at(y,np.arange(int(len(y)*(1+min(0,o.ppm*1e-6))))*(1-o.ppm*1e-6)); where+=f', with {o.ppm:g} ppm made afterwards'
    if o.keep:
        os.makedirs(TEMPORARY,exist_ok=True); file=f'{TEMPORARY}/{o.what}-{time.strftime("%H%M%S")}.npz'
        np.savez(file,x=dsp.bandpass(y,dsp.Band(16000,23000)).astype('f4'),rate=rate,where=where,level=o.level,volume=o.volume,band=[band.low,band.high]); print(f'Kept, 16 to 23 kHz only: {file}\n  again: --replay {file}; delete it when done')
    else: print('The recording is not kept. With --keep it stays, 16 to 23 kHz only, in a temporary directory, to try other receivers on the same samples')
    return y,rate,where,True
def save(r,o,band,what):
    import numpy as np,chart
    os.makedirs(BUILD,exist_ok=True); kind='simulation' if o.simulate else 'loopback' if o.loopback or o.replay else 'camera'
    name=f"{BUILD}/{what}-{kind}-{band.low/1000:g}-{band.high/1000:g}kHz{o.level+o.volume:+g}dB"+('' if o.speaker=='both' else '-'+o.speaker)
    plain=lambda v:v.tolist() if hasattr(v,'tolist') else str(v)
    with open(name+'.json','w') as f: json.dump(r,f,default=plain)
    if what=='sounding':
        f=np.array(r['f']); c=np.arange(f[0]+25,f[-1],50); near=lambda v:[round(float(10*np.log10(np.maximum(np.mean(v[abs(f-q)<=25]),1e-15))),1) for q in c]; peak2=10**(r['level']/10)
        x=[round(float(q)/1000,3) for q in c]; a=near(np.array(r['gain'])*peak2/2); b=near(np.array(r['noise'])*40/2); t,p=r['profile']; keep=[i for i in range(len(t)) if t[i]<60]
        chart.page(name+'.html',f"Channel sounding: {r['where']}",f"Peak {r['level']:g} dBFS, system volume {r['volume']:g} dB. Capacity {r['capacity']:.0f} bit/s by water-filling, delay spread {r['rms_ms']:.2f} ms RMS.",
            [chart.lines('A tone of the full peak, and the noise in 40 Hz','At the microphone, means over 50 Hz',x,{'Tone':a,'Noise':b},'kHz','dB of full scale'),
             chart.lines('Power-delay profile','Delay after the strongest path',[t[i] for i in keep],{'Power':[p[i] for i in keep]},'ms','dB of the peak')],
            [('Numbers',chart.table(['kHz','Tone','Noise','SNR in 40 Hz, dB'],[[q,u,v,round(u-v,1)] for q,u,v in list(zip(x,a,b))[::5]]),False)])
    if (below:=r.get('below')) and o.loopback:
        clean=state().get('clean',{}); total=o.level+o.volume
        if below['clean']: clean[repr(band)]=max(total,clean.get(repr(band),-99))       # if not, it stays: this level may be repeated, none above it
        remember(clean=clean)
    print(f'\nNumbers: {name}.json\nChart: {name}.html')
RUNS={'sounding':sounding,'ladder':ladder}
def options(a):
    p=argparse.ArgumentParser(description=__doc__,formatter_class=argparse.RawDescriptionHelpFormatter); p.add_argument('what',choices=[*RUNS,'python','resume'])
    for n in 'simulate','loopback','camera','dry-run','keep': p.add_argument('--'+n,action='store_true')
    p.add_argument('--level',type=float); p.add_argument('--band',type=int,nargs=2,default=(17000,22000)); p.add_argument('--speaker',choices=('both','left','right'),default='both')
    p.add_argument('--ppm',type=float); p.add_argument('--burst',action='append',help='a candidate, KIND:BITS:USEFUL:GUARD:RATE:PAPR:SECONDS: mfsk, dpsk or qam; ms; dB; several times'); p.add_argument('--replay'); p.add_argument('--spread',type=float,default=5,help='of the simulation, in ms'); p.add_argument('--bonus',type=float,default=0,help='of the simulation: dB less noise than at the camera')
    o=p.parse_args(a)
    if o.what in RUNS and o.simulate+o.loopback+o.camera+bool(o.replay)!=1: p.error('one of --simulate, --loopback, --camera and --replay FILE')
    return o
def main(a):
    o=options(a)
    if o.what=='python': print(environment()); return
    if o.what=='resume': s=state(); print('Was stopped: '+str(s.get('stopped'))); s.pop('stopped',None); s.pop('base',None); os.makedirs(BUILD,exist_ok=True); json.dump(s,open(STATE,'w')); return
    sys.path.insert(0,HERE); import numpy as np,dsp
    band=dsp.Band(*o.band); o.volume=0.
    if o.replay:
        with np.load(o.replay) as d: o.level,o.volume,band=float(d['level']),float(d['volume']),dsp.Band(*(int(q) for q in d['band']))
    elif o.loopback or o.camera:
        d=devices(); o.volume=d['db']; print(f"{d['speakers']} to {d['microphone']}, volume {d['volume']*100:.0f} % ({d['db']:g} dB), microphone gain {d.get('gain')} dB. Neither is changed. "+('Both have the same clock' if d['same_clock'] else 'Two clocks'))
    if o.level is None: o.level=min(-30.,USUAL-o.volume)
    if o.dry_run: o.simulate,o.loopback,o.camera=True,False,False; print('Dry run: what follows is the simulation; nothing is played or recorded')
    try: RUNS[o.what](o,band)
    except dsp.Trouble as e: sys.exit(f'STOPPED: {e}')
if __name__=='__main__': main(sys.argv[1:])
