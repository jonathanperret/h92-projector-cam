"""Sends text to the camera by sound that hardly anybody hears, 18 to 21 kHz. The app `letters` (sdk/h92/examples/letters) shows it.
    python3 tools/letters/letters.py "HELLO"         this text, then a new line
    python3 tools/letters/letters.py                 each line that you type; Ctrl-D ends it
        --level DB     dB of full scale, -40 if not given, -30 at most; the system's volume comes on top
        --dry-run      only says what would be played
One way only: it does not listen for the camera's confirmations, and sends nothing again. page.py serves the page that does.
It plays on the Mac's built-in speakers, whatever output is chosen, and changes neither that choice nor the volume. The code is that of
page.html, run by Node.js."""
import argparse,base64,json,os,random,subprocess,sys,time
HERE=os.path.dirname(os.path.abspath(__file__)); sys.path.insert(0,os.path.join(HERE,'..','sweep'))
CEILING,WORKED=-30,-57   # dB; WORKED: level and system volume together, in the run that the camera heard
PROGRAM="""const [page,text,number,level,rate]=process.argv.slice(1),code=require('fs').readFileSync(page,'utf8').split('<script>')[1].split('if(typeof document')[0]
const {readable,samplesOf,LETTERS,MOST,TO_CAMERA,TO_COMPUTER,GAP,PAUSE,secondsOf}=new Function(code+';return {readable,samplesOf,LETTERS,MOST,TO_CAMERA,TO_COMPUTER,GAP,PAUSE,secondsOf}')()
const all=readable(text)+'\\n',frames=[]
for(let i=0;i<all.length;i+=MOST){const part=all.slice(i,i+MOST),letters=[...part].map(c=>LETTERS.indexOf(c))
  const s=samplesOf({kind:0,number:+number+frames.length&63,letters},TO_CAMERA,+rate).map(x=>x*10**(level/20)); frames.push({text:part,samples:Buffer.from(s.buffer).toString('base64')})}
process.stdout.write(JSON.stringify({frames,slot:TO_CAMERA.slot/100,wait:GAP+secondsOf(0,TO_COMPUTER)+PAUSE}))"""
def frames(text,number,level,rate):
    """The frames of a text: their letters and samples; the seconds of a slot; and how long the camera answers each"""
    done=subprocess.run(['node','-e',PROGRAM,os.path.join(HERE,'page.html'),text,str(number),str(level),str(rate)],capture_output=True,text=True)
    if done.returncode: sys.exit('Node.js: '+done.stderr)
    return json.loads(done.stdout)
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
        number=random.randrange(64)
        def send(text):
            nonlocal number
            made=frames(text,number,o.level,rate)
            for f in made['frames']:
                sound=f['samples']; print(f"frame {number}, {len(base64.b64decode(sound))/4/rate:.1f} s: {f['text']!r}",flush=True); number=(number+1)%64
                if o.dry_run: continue
                mac.ask('samples',samples=sound,slot=round(made['slot']*rate))
                while (left:=mac.ask('left')['seconds'])>0: time.sleep(min(left,.2))
                time.sleep(made['wait'])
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
