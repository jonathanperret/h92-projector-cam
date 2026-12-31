"""The page that sends letters to the camera by sound, as letters.py does, with sliders for the volume, the frequency and the speed:
    python3 tools/letters/page.py            then open http://127.0.0.1:8214
The browser plays on the output chosen on the computer. The page reloads itself when page.html changes."""
import http.server,os
PAGE,PORT=os.path.join(os.path.dirname(os.path.abspath(__file__)),'page.html'),8214
class Answer(http.server.BaseHTTPRequestHandler):
    def do_GET(s):
        if s.path=='/': kind='text/html; charset=utf-8'; body=open(PAGE,'rb').read()
        elif s.path=='/version': kind='text/plain'; body=str(os.stat(PAGE).st_mtime_ns).encode()
        else: return s.send_error(404)
        s.send_response(200); s.send_header('Content-Type',kind); s.send_header('Content-Length',str(len(body))); s.send_header('Cache-Control','no-store'); s.end_headers(); s.wfile.write(body)
    def log_message(s,*a): pass
if __name__=='__main__':
    print(f'http://127.0.0.1:{PORT}',flush=True)
    try: http.server.ThreadingHTTPServer(('127.0.0.1',PORT),Answer).serve_forever()
    except KeyboardInterrupt: pass
