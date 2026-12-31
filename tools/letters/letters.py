"""Sends letters to the camera by sound that hardly anybody hears, 18 to 21 kHz. The app `letters` (sdk/h92/examples/letters) shows them.
    python3 tools/letters/letters.py "HELLO"         this text, then a new line
    python3 tools/letters/letters.py                 each line that you type; Ctrl-D ends it
        --level DB     dB of full scale, -40 if not given, -30 at most; the system's volume comes on top
        --dry-run      only says what would be played
Capitals, digits and common punctuation, 1.4 a second. It plays on the Mac's built-in speakers, whatever output is chosen, and changes neither
that choice nor the volume. The code is described in sdk/h92/examples/letters/code.rs."""
import argparse,array,base64,math,os,sys,time,unicodedata
sys.path.insert(0,os.path.join(os.path.dirname(os.path.abspath(__file__)),'..','sweep'))
LETTERS=' ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789.,:;!?\'"-+*/=()@#%&_<>$[]|\n'
MARK=2,5,7,0,4,3
SLOT,FADE=.06,.01        # seconds
CEILING,WORKED=-30,-57   # dB; WORKED: level and system volume together, in the run that the camera heard
def times(a,b):
    """In the field of 8 elements, x^3 = x + 1"""
    p=a*(b&1)^(a<<1)*(b>>1&1)^(a<<2)*(b>>2&1)
    for bit in 4,3:
        if p>>bit&1: p^=0b1011<<bit-3
    return p
def slots(letter,lowest=18187.5):
    """The tones of a letter in Hz, 0 for silence"""
    n=LETTERS.index(letter); values=[*MARK,*(((n>>3^times(n&7,i))+3*i)%8 for i in range(5))]
    return [lowest+187.5*(2*v+i%2) for i,v in enumerate(values)]+[0]
def readable(text):
    """What can be sent of it: capitals, no accents, ? for the rest"""
    plain=unicodedata.normalize('NFKD',text.replace('’',"'")).upper()
    return ''.join(c if c in LETTERS else '?' for c in plain if not unicodedata.combining(c))
def samples(text,level,rate=48000,lowest=18187.5,slot=SLOT):
    """The camera follows other places of the lowest tone and other lengths of the slots too: code.rs"""
    n,fade,top,r=round(slot*rate),round(FADE*min(1,slot/SLOT)*rate),10**(level/20),array.array('f')
    gain=[top*(1-math.cos(math.pi*min(i,n-1-i,fade)/fade))/2 for i in range(n)]
    made={hz:array.array('f',[g*math.sin(2*math.pi*hz*i/rate) for i,g in enumerate(gain)]) for hz in {hz for c in set(text) for hz in slots(c,lowest)}}
    for c in text:
        for hz in slots(c,lowest): r+=made[hz]
    return r
def main(a):
    p=argparse.ArgumentParser(description=__doc__,formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument('text',nargs='?'); p.add_argument('--level',type=float,default=-40); p.add_argument('--dry-run',action='store_true'); o=p.parse_args(a)
    if not -80<=o.level<=CEILING: p.error(f'--level is from -80 to {CEILING}')
    import sweep
    mac=sweep.Mac()
    try:
        s=mac.ask('devices')['speakers']; rate,db=s['rate'],s.get('db')
        print(f"Plays on {s['name']}, {rate:g} samples a second, at {o.level:g} dB; system volume "+('unknown' if db is None else f"{s['volume']*100:.0f} % ({db:.0f} dB)")+(', MUTED' if s.get('muted') else ''))
        if rate<44100: raise sweep.Trouble('the speakers have too few samples a second for these tones')
        if s.get('muted'): raise sweep.Trouble('the speakers are muted, which this program does not change')
        if db is not None and o.level+db<WORKED: print(f'FAINTER than what the camera has heard: {o.level+db:.0f} dB in all, and {WORKED} worked. Turn the volume up, or give a higher --level')
        def send(text):
            text=readable(text)+'\n'; print(f'{len(text)} letters, {len(text)*12*SLOT:.1f} s: {text!r}',flush=True)
            if o.dry_run: return
            mac.ask('samples',samples=base64.b64encode(samples(text,o.level,rate).tobytes()).decode(),slot=round(SLOT*rate))
            while (left:=mac.ask('left')['seconds'])>0: time.sleep(min(left,.2))
        if not o.dry_run: mac.ask('start',play=True,listen=False)
        if o.text is not None: send(o.text)
        else:
            while True:
                try: line=input('> ')
                except EOFError: break
                send(line)
        if o.dry_run: print('Dry run: nothing was played.')
        else: time.sleep(.2)
    except KeyboardInterrupt: print('\nstopped')
    except sweep.Trouble as e: sys.exit(f'STOPPED: {e}')
    finally:
        try:
            if not o.dry_run: mac.ask('hush'); time.sleep(.2)
        except (sweep.Trouble,OSError): pass
        mac.close()
if __name__=='__main__': main(sys.argv[1:])
