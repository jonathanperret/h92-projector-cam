#!/usr/bin/env python3
"""Shows the screens of the games that `play --live FOLDER` runs, while they run:
    python3 gba/play/watch.py FOLDER        then open http://127.0.0.1:8697/
Listens on this computer only. The page reloads itself when watch.html changes. Stop it with Ctrl-C."""
import json,os,re,sys,time
from http.server import BaseHTTPRequestHandler,ThreadingHTTPServer
PORT=8697
PAGE=os.path.join(os.path.dirname(os.path.abspath(__file__)),'watch.html')

def games(folder):
    """What each game's file says, with its number, the picture's time and how long ago it was written"""
    out=[]
    for name in sorted(os.listdir(folder)):
        if not re.fullmatch(r'\d+\.json',name): continue
        file=os.path.join(folder,name)
        try:
            with open(file) as f: game=json.load(f)
            game|=dict(id=name[:-5],age=time.time()-os.stat(file).st_mtime,picture=os.stat(file[:-4]+'ppm').st_mtime_ns//1000)
        except (OSError,ValueError): continue    # the game has just ended
        out.append(game)
    return out

class Handler(BaseHTTPRequestHandler):
    def give(self,kind,data):
        self.send_response(200); self.send_header('Content-Type',kind); self.send_header('Content-Length',str(len(data)))
        self.send_header('Cache-Control','no-store'); self.end_headers(); self.wfile.write(data)
    def give_file(self,kind,file):
        with open(file,'rb') as f: data=f.read()
        self.give(kind,data)
    def do_GET(self):
        # Other host names are refused, so that no web site can get here through a name of its own
        if self.headers.get('Host','').rsplit(':',1)[0] not in ('127.0.0.1','localhost'): return self.send_error(403)
        folder=self.server.folder; picture=re.fullmatch(r'/picture/(\d+)',self.path)
        try:
            if self.path=='/': self.give_file('text/html; charset=utf-8',PAGE)
            elif self.path=='/games': self.give('application/json',json.dumps(games(folder)).encode())
            elif self.path=='/version': self.give('text/plain',str(os.stat(PAGE).st_mtime_ns).encode())
            elif picture: self.give_file('application/octet-stream',os.path.join(folder,picture[1]+'.ppm'))
            else: self.send_error(404)
        except FileNotFoundError: self.send_error(404)
        except (BrokenPipeError,ConnectionResetError): pass
    def log_message(self,*a): pass

class Server(ThreadingHTTPServer): daemon_threads=True

def main(a):
    if len(a)!=1 or a[0].startswith('-'): sys.exit(__doc__)
    os.makedirs(a[0],exist_ok=True)
    server=Server(('127.0.0.1',PORT),Handler); server.folder=a[0]
    print('http://127.0.0.1:%d/'%PORT,flush=True)
    try: server.serve_forever()
    except KeyboardInterrupt: pass
if __name__=='__main__': main(sys.argv[1:])
