"""Letters by sound for a phone on the same network: sends them, and receives them with its microphone.
At /remote/ it serves a remote control for a game on the camera (remote.js).
    python3 tools/letters/phone/serve.py        then open the address on the phone, and accept the warning about the certificate
HTTPS, as browsers give no microphone without it; the certificate is made here and signed by nobody. No sound leaves the phone: only the letters
and frames that it found, the strength of each tone once a second, and its settings come back, and are printed. The page takes new code by itself, and keeps its audio (shell.html).
    python3 tools/letters/phone/serve.py build FOLDER        makes the page for a web server, which has no log: nothing comes back"""
import hashlib,http.server,json,os,pathlib,socket,ssl,subprocess,sys,time
HERE=pathlib.Path(__file__).resolve().parent; KEPT=pathlib.Path.home()/'.cache/h92-letters'; PORT=8216
FILES={'/':('shell.html','text/html; charset=utf-8'),'/remote/':('shell.html','text/html; charset=utf-8'),'/worklet.js':('worklet.js','text/javascript')}
LETTERS=('ofdm.js','decoder.js','picture.js','app.js'); REMOTE=('remote.js',)      # ofdm.js first: it begins with a parenthesis
def address():
    with socket.socket(socket.AF_INET,socket.SOCK_DGRAM) as s: s.connect(('192.0.2.1',9)); return s.getsockname()[0]   # sends nothing
def certificate(ip):
    KEPT.mkdir(parents=True,exist_ok=True); os.chmod(KEPT,0o700); cert,key=KEPT/f'{ip}.pem',KEPT/f'{ip}.key'
    if not cert.exists():
        subprocess.run(['openssl','req','-x509','-newkey','rsa:2048','-nodes','-keyout',str(key),'-out',str(cert),'-days','365','-subj','/CN=H92 letters',
            '-addext',f'subjectAltName=IP:{ip}','-addext','extendedKeyUsage=serverAuth'],check=True,capture_output=True)
    return cert,key
def code(log=True,names=LETTERS): return b'K.log=true;\n'*log+b'\n'.join((HERE/n).read_bytes() for n in names)
class Answer(http.server.BaseHTTPRequestHandler):
    protocol_version='HTTP/1.1'; timeout=60
    def give(s,body,kind='text/plain',status=200):
        s.send_response(status); s.send_header('Content-Type',kind); s.send_header('Content-Length',str(len(body))); s.send_header('Cache-Control','no-store'); s.end_headers(); s.wfile.write(body)
    def do_GET(s):
        if s.path in FILES: name,kind=FILES[s.path]; s.give((HERE/name).read_bytes(),kind)
        elif s.path=='/version': s.give(hashlib.sha1(code()).hexdigest().encode())
        elif s.path=='/code.js': s.give(code(),'text/javascript')
        elif s.path=='/remote/version': s.give(hashlib.sha1(code(True,REMOTE)).hexdigest().encode())
        elif s.path=='/remote/code.js': s.give(code(True,REMOTE),'text/javascript')
        else: s.give(b'',status=404)
        if s.path=='/': s.say('page opened by '+('an iPhone' if 'iPhone' in s.headers.get('User-Agent','') else 'another browser'))
    def do_POST(s):
        n=int(s.headers.get('Content-Length',0)); s.close_connection=n>2000
        if s.path not in ('/log','/remote/log') or n>2000: return s.give(b'',status=400)
        try: s.say(json.dumps(json.loads(s.rfile.read(n))))
        except ValueError: pass
        s.give(b'')
    def say(s,t): print(time.strftime('%T'),t,flush=True)
    def log_message(s,*a): pass
class Server(http.server.ThreadingHTTPServer):
    daemon_threads=True
    def handle_error(s,*a): pass        # connections that the phone drops
def build(folder):
    folder.mkdir(parents=True); page=code(False); (folder/'code.js').write_bytes(page); (folder/'version').write_text(hashlib.sha1(page).hexdigest())
    (folder/'index.html').write_bytes((HERE/'shell.html').read_bytes()); (folder/'worklet.js').write_bytes((HERE/'worklet.js').read_bytes())
if __name__=='__main__':
    if sys.argv[1:2]==['build']: sys.exit(build(pathlib.Path(sys.argv[2])))
    ip=address(); cert,key=certificate(ip); c=ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER); c.load_cert_chain(cert,key)
    server=Server(('0.0.0.0',PORT),Answer); server.socket=c.wrap_socket(server.socket,server_side=True,do_handshake_on_connect=False)
    print(f'https://{ip}:{PORT}/',flush=True)
    try: server.serve_forever()
    except KeyboardInterrupt: pass
