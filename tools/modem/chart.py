"""Line charts as an HTML file: SVG with a tooltip, light and dark, and the numbers as a table"""
import html,json,math
STYLE='''<style>
body{margin:0}.v{color-scheme:light;--surface:#fff;--ink:#191919;--second:#666;--grid:#e4e4e4;--s1:#257de0;--s2:#f47230;--s3:#00b894;background:var(--surface);color:var(--ink);
font:14px system-ui,sans-serif;padding:24px;min-height:100vh;box-sizing:border-box}
@media(prefers-color-scheme:dark){.v{color-scheme:dark;--surface:#191919;--ink:#efefef;--second:#9c9c9c;--grid:#333;--s1:#338ced;--s2:#e76624;--s3:#00a888}}
h1{font-size:19px;margin:0 0 4px}h2{font-size:15px;margin:0 0 2px}p{margin:0 0 12px;color:var(--second);max-width:75ch}.row{display:flex;flex-wrap:wrap;gap:32px}
figure{margin:12px 0 0;position:relative}svg{display:block;max-width:100%;height:auto}text{fill:var(--second);font-size:11px;font-variant-numeric:tabular-nums}
.key{color:var(--second);font-size:12px;margin:0 0 4px}.key i{display:inline-block;width:16px;height:3px;border-radius:2px;margin:0 6px 3px 0;vertical-align:middle}.key span{margin-right:16px}
.tip{position:absolute;pointer-events:none;background:var(--surface);border:1px solid var(--grid);border-radius:6px;padding:6px 8px;font-size:12px;white-space:nowrap;display:none;box-shadow:0 2px 8px #0002}
table{border-collapse:collapse;font-variant-numeric:tabular-nums;font-size:12px}td,th{padding:3px 10px;text-align:right;border-bottom:1px solid var(--grid)}td:first-child,th:first-child{text-align:left}
details{margin-top:20px}summary{cursor:pointer;color:var(--second)}</style>'''
SCRIPT='''<script>for(const f of document.querySelectorAll('figure')){const d=JSON.parse(f.querySelector('script').textContent),s=f.querySelector('svg'),t=f.querySelector('.tip'),c=s.querySelector('.cross');
s.onpointermove=e=>{const b=s.getBoundingClientRect(),x=(e.clientX-b.left)*d.w/b.width;let k=0;d.px.forEach((p,i)=>{if(Math.abs(p-x)<Math.abs(d.px[k]-x))k=i});
c.setAttribute('x1',d.px[k]);c.setAttribute('x2',d.px[k]);c.style.display='';t.style.display='block';t.replaceChildren();[d.x[k]+' '+d.xu,...d.s.map(q=>q.n+': '+(q.y[k]??'none')+' '+d.yu)].forEach(l=>{const v=document.createElement('div');v.textContent=l;t.append(v)});
t.style.left=Math.min(d.px[k]*b.width/d.w+12,b.width-t.offsetWidth)+'px';t.style.top='70px'};s.onpointerleave=()=>{t.style.display='none';c.style.display='none'}}</script>'''
def ticks(a,b,most=7):
    raw=(b-a)/most; m=10**math.floor(math.log10(raw)); step=next(m*k for k in (1,2,5,10) if m*k>=raw); i=math.ceil(a/step-1e-9); r=[]
    while i*step<=b+1e-9*step: r.append(i*step); i+=1
    return r
def lines(title,note,x,series,xunit,yunit,dots=False,low=None,w=560,h=300):
    """series: name -> values, None where there is none. At most three"""
    v=[y for s in series.values() for y in s if y is not None]; a,b=min(v) if low is None else low,max(v); t=ticks(a,max(b,a+1e-9)+(b-a or 1)*.02); step=t[1]-t[0] if len(t)>1 else 1
    a=math.floor(a/step+1e-9)*step; b=math.ceil(b/step-1e-9)*step; b=b if b>a else a+step; L,R,T,B=56,w-12,10,h-40; x0,x1=min(x),max(x); x1=x1 if x1>x0 else x0+1
    X=lambda q:L+6+(q-x0)/(x1-x0)*(R-L-12); Y=lambda q:B-(max(min(q,b),a)-a)/(b-a)*(B-T); o=[]
    for q in ticks(a,b): o.append(f'<line x1="{L}" x2="{R}" y1="{Y(q):.1f}" y2="{Y(q):.1f}" stroke="var(--grid)"/><text x="{L-8}" y="{Y(q)+4:.1f}" text-anchor="end">{q:g}</text>')
    for q in ticks(x0,x1): o.append(f'<text x="{X(q):.1f}" y="{B+18}" text-anchor="middle">{q:g}</text>')
    o.append(f'<text x="{R}" y="{h-6}" text-anchor="end">{html.escape(xunit)}</text><text x="4" y="{h-6}">{html.escape(yunit)}</text><line class="cross" y1="{T}" y2="{B}" stroke="var(--second)" style="display:none"/>')
    for i,(n,s) in reversed(list(enumerate(series.items(),1))):
        d,pen='',False
        for p,q in zip(x,s):
            if q is None: pen=False; continue
            d+=f'{"L" if pen else "M"}{X(p):.1f} {Y(q):.1f}'; pen=True
            if dots: o.append(f'<circle cx="{X(p):.1f}" cy="{Y(q):.1f}" r="4" fill="var(--s{i})" stroke="var(--surface)" stroke-width="2"/>')
        o.append(f'<path d="{d}" fill="none" stroke="var(--s{i})" stroke-width="2" stroke-linejoin="round"/>')
    key=''.join(f'<span><i style="background:var(--s{i})"></i>{html.escape(n)}</span>' for i,n in enumerate(series,1)) if len(series)>1 else ''
    data=json.dumps({'w':w,'px':[round(X(p),1) for p in x],'x':x,'xu':xunit,'yu':yunit,'s':[{'n':n,'y':[None if q is None else round(q,2) for q in s]} for n,s in series.items()]}).replace('<','\\u003c')
    return f'<figure><h2>{html.escape(title)}</h2><p>{html.escape(note)}</p><div class="key">{key}</div><svg viewBox="0 0 {w} {h}" width="{w}" role="img" aria-label="{html.escape(title)}">{"".join(o)}</svg><div class="tip"></div><script type="application/json">{data}</script></figure>'
def table(head,rows): return '<table><tr>'+''.join(f'<th>{html.escape(str(c))}</th>' for c in head)+'</tr>'+''.join('<tr>'+''.join(f'<td>{html.escape(str(c))}</td>' for c in r)+'</tr>' for r in rows)+'</table>'
def page(file,title,note,figures,tables):
    more=''.join(f'<details{" open" if o else ""}><summary>{html.escape(n)}</summary>{t}</details>' for n,t,o in tables)
    with open(file,'w') as f: f.write(f'<!doctype html><meta charset="utf-8"><title>{html.escape(title)}</title>{STYLE}<div class="v"><h1>{html.escape(title)}</h1><p>{html.escape(note)}</p><div class="row">{"".join(figures)}</div>{more}</div>{SCRIPT}')
