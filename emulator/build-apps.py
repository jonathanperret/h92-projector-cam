#!/usr/bin/env python3
"""Builds the apps that the emulator's page offers, into web/apps/.
    python3 emulator/build-apps.py            builds them all, a few minutes the first time
    python3 emulator/build-apps.py --check    only compares apps.json with the programs of ../sdk

apps.json, beside this script, holds the list: groups, titles, a line for each app. An app without a title there has
its own, from h92::about!. Every program of the H92 SDK must be in the list or, with the reason, in its "left_out": else
nothing is built.
web/apps/ then holds NAME.elf without what only a debugger needs, DOOM's data, list.json for the page, and LICENSES.txt.
Needs rustup and clang, no Python package."""
import hashlib,importlib.util,json,os,shutil,subprocess,sys
HERE=os.path.dirname(os.path.abspath(__file__)); TOP=os.path.dirname(HERE); SDK=TOP+'/sdk'; OUT=HERE+'/web/apps'
sys.path[:0]=[SDK,SDK+'/h92-c']
import build as c,install
WAD=TOP+'/doom/shareware/doom1.wad'; WAD_SHA1='5b2e249b9c5133ec987b3ea77596381dc0d6bc1d'
TRIPLE='armv4t-none-eabi'
SOURCE='https://github.com/jonathanperret/h92-projector-cam'
# On the launcher's card there is neither itself nor our firmware, which can write to the flash: the card may be saved
# and used in a camera
NOT_ON_CARD=('launcher','firmware')

def read(path,mode='rb'):
    with open(path,mode,**({} if 'b' in mode else {'encoding':'utf-8'})) as f: return f.read()

def ask(*command):
    return subprocess.run(command,cwd=SDK,env=c.ENV,check=True,stdout=subprocess.PIPE,text=True).stdout.strip()

def metadata():
    return json.loads(ask('cargo','metadata','--format-version','1','--locked','--filter-platform',TRIPLE))

def programs(meta):
    """Every program that there is, as "from" names it, with its package."""
    found={'doom':'doom'}
    for p in meta['packages']:
        if p['id'] not in meta['workspace_members']: continue
        for t in p['targets']:
            if 'bin' in t['kind']: found['sdk:'+t['name']]=p['name']
            if 'example' in t['kind']: found['example:'+t['name']]=p['name']
    for f in sorted(os.listdir(SDK+'/h92-c/examples')):
        if f.endswith('.c'): found['c:'+f[:-2]]='h92-c'
    return found

def compare(listed,found):
    """What is wrong with the list."""
    apps=[a for g in listed['groups'] for a in g['apps']]; left=listed['left_out']; wrong=[]
    for what in ('id','from'):
        names=[a[what] for a in apps]
        wrong+=['%s: twice in the list'%n for n in sorted(set(names)) if names.count(n)>1]
    inside={a['from'] for a in apps}
    wrong+=['%s: not in the list'%n for n,p in sorted(found.items()) if n not in inside and p not in left]
    wrong+=['%s: in the list, but not in the H92 SDK'%n for n in sorted(inside-set(found))]
    wrong+=['%s: both in the list and left out'%n for n in sorted(inside&set(found)) if found[n] in left]
    wrong+=['%s: left out, but not in the H92 SDK'%n for n in sorted(set(left)-set(found.values()))]
    return wrong

def no_paths(meta):
    """Panic messages name source files: without the folders of the computer that has built them."""
    crates={os.path.dirname(os.path.dirname(p['manifest_path'])) for p in meta['packages'] if p['source']}
    places=[(x,'crates') for x in sorted(crates)]+[(ask('rustc','--print','sysroot'),'rust'),(TOP,'h92')]
    return ' '.join('--remap-path-prefix=%s=/%s'%p for p in places)

def build(apps,found,meta):
    """Builds the programs; the path of each, by its "from"."""
    c.ENV['CARGO_TARGET_%s_RUSTFLAGS'%TRIPLE.upper().replace('-','_')]=no_paths(meta)
    release=SDK+'/target/'+TRIPLE+'/release/'
    # Each package by itself: a feature that one asks of the H92 SDK, such as writing to the flash, is not for the others
    for package in dict.fromkeys(found[a['from']] for a in apps if a['from'].startswith(('sdk:','example:'))):
        subprocess.run(['cargo','build','--release','--locked','-p',package,'--bins','--examples',
                        '--target-dir',SDK+'/target'],cwd=SDK,env=c.ENV,check=True)
    out={}
    for a in apps:
        kind,_,name=a['from'].partition(':')
        if kind=='sdk': path=release+name
        elif kind=='example': path=release+'examples/'+name
        elif kind=='c':
            work=SDK+'/target/c/'+name; path=work+'/'+name+'.elf'
            if not c.build([SDK+'/h92-c/examples/'+name+'.c'],path,c.WARNINGS,work): sys.exit(1)
        else:
            # In this process, since it is a user of h92-c/build.py too, with the environment set above
            spec=importlib.util.spec_from_file_location('doom_build',TOP+'/doom/build.py')
            doom=importlib.util.module_from_spec(spec); spec.loader.exec_module(doom)
            if doom.main([]): sys.exit(1)
            path=TOP+'/doom/build/doom.elf'
        out[a['from']]=path
    return out

def own_title(elf):
    """The title of h92::about!, from the section .h92.about: its length, the icon's size, the title."""
    u=lambda at,n:int.from_bytes(elf[at:at+n],'little')
    heads=[[u(u(32,4)+40*i+4*j,4) for j in range(10)] for i in range(u(48,2))]; names=heads[u(50,2)][4]
    for h in heads:
        if elf[names+h[0]:].startswith(b'.h92.about\0'): return elf[h[4]+2:h[4]+2+elf[h[4]]].decode()

def crates(meta,packages):
    """The crates of others that are linked into these packages."""
    by={p['id']:p for p in meta['packages']}; needs={n['id']:n for n in meta['resolve']['nodes']}
    todo=[i for i in meta['workspace_members'] if by[i]['name'] in packages]; seen=set()
    while todo:
        i=todo.pop()
        if i in seen: continue
        seen.add(i); todo+=[d['pkg'] for d in needs[i]['deps'] if any(k['kind'] is None for k in d['dep_kinds'])]
    return sorted((by[i] for i in seen if by[i]['source']),key=lambda p:(p['name'],p['version']))

def licences(meta,packages):
    """The text of LICENSES.txt. Of a crate under the MIT licence or another one, the MIT licence is taken."""
    mit=read(TOP+'/LICENSE','r'); terms=mit[mit.index('Permission is'):]
    rust=ask('rustc','--print','sysroot')+'/lib/rustlib/src/rust/library/'
    parts=[('The apps, but for DOOM and the parts below',mit),
           ('The games Windup Post, La Grande Pagaille, Sunday Drive and Rocks',read(SDK+'/games/LICENSE','r')),
           ('DOOM (doom.elf), as a whole. Its source: '+SOURCE+'/tree/main/doom',read(TOP+'/doom/LICENSE','r')),
           ("DOOM's data (doom1.wad): under none of these licences",read(TOP+'/doom/shareware/README.md','r')),
           ('The MP3 decoder in our own firmware (firmware.elf)',read(SDK+'/mp3/NOTICE','r')),
           ('The font Fredoka in our own firmware (firmware.elf)',read(SDK+'/firmware/assets/Fredoka-OFL.txt','r')),
           ("Rust's core and alloc libraries, in all apps",'Copyright (c) The Rust Project Contributors\n\n'+terms),
           ("Rust's compiler-builtins, in all apps",read(rust+'compiler-builtins/LICENSE.txt','r'))]
    for p in crates(meta,packages):
        if 'MIT' not in p['license']:
            sys.exit('build-apps.py: %s is under %s: say in licences() what that asks for'%(p['name'],p['license']))
        folder=os.path.dirname(p['manifest_path'])
        names=[n for n in ('LICENSE-MIT','LICENSE') if os.path.exists(folder+'/'+n)]
        # Some are published without the text
        authors=', '.join(p['authors']) or 'its authors'
        text=read(folder+'/'+names[0],'r') if names else 'MIT License\n\nCopyright (c) %s\n\n%s'%(authors,terms)
        parts.append(('The crate %s %s'%(p['name'],p['version']),text))
    line='='*100
    return 'What the files in this folder are made of, and under which licences.\n\n'+''.join('- %s\n'%t for t,_ in parts)+\
        ''.join('\n%s\n%s\n%s\n\n%s\n'%(line,t,line,x.strip()) for t,x in parts)

def main(a):
    if a not in ([],['--check']): sys.exit(__doc__)
    listed=json.loads(read(HERE+'/apps.json','r')); meta=metadata(); found=programs(meta)
    wrong=compare(listed,found)
    if wrong: sys.exit('build-apps.py: emulator/apps.json\n  '+'\n  '.join(wrong))
    if hashlib.sha1(read(WAD)).hexdigest()!=WAD_SHA1:
        sys.exit("build-apps.py: doom/shareware/doom1.wad is not the shareware's, version 1.9")
    if a: print('apps.json lists every program'); return
    apps=[x for g in listed['groups'] for x in g['apps']]
    paths=build(apps,found,meta); files={'doom1.wad':read(WAD)}
    for x in apps:
        elf=install.slim(read(paths[x.pop('from')])); x['file']=x['id']+'.elf'; files[x['file']]=elf
        if 'title' not in x: x['title']=own_title(elf)
        if not x['title']: sys.exit('build-apps.py: %s has no title, neither in apps.json nor of its own'%x['id'])
    for x in apps:
        if x.get('card')=='all':
            x['card']=sorted(y['file'] for y in apps if y['id'] not in NOT_ON_CARD)+['doom1.wad']
    files['LICENSES.txt']=licences(meta,set(found.values())-set(listed['left_out'])).encode()
    files['list.json']=json.dumps({'groups':listed['groups']},ensure_ascii=False,indent=1).encode()
    # All at once, at the end: a page of serve.py that is open loads itself again after a change
    new=OUT+'.new'; shutil.rmtree(new,ignore_errors=True); os.makedirs(new)
    for name,d in files.items():
        with open(new+'/'+name,'wb') as f: f.write(d)
    shutil.rmtree(OUT,ignore_errors=True); os.rename(new,OUT)
    print('web/apps: %d apps, %d KiB in all'%(len(apps),sum(map(len,files.values()))//1024))
if __name__=='__main__': main(sys.argv[1:])
