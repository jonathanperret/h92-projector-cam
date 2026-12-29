"""Try to open the memory-read lock over USB, in one connection, read-only up to FD28/FF28 (both reads).
    python3 tools/probe_unlock.py
Order: F0F0 handshake, then F0FF (on the K27's BootROM this sets the lock to 2; its stock firmware does not),
then an FD28 read of the word at 0. Also prints F001's answer. No data-out stage is ever sent.
Needs the broker restarted with F0FF/F001 in its allow-list."""
import os,struct,sys
sys.path.insert(0,os.path.dirname(os.path.abspath(__file__)))
import gpbroker
c=gpbroker.Client(); c.k.settimeout(20); print(c.call('open')); tag=0x6000
def cmd(cdb,n,fl):
    global tag; tag+=1
    c.out.write(struct.pack('<4sIIBBB',b'USBC',tag,n,fl,0,len(cdb))+cdb.ljust(16,b'\0'))
    data=b''
    for _ in range(6+n//512):
        try: r=c.inp.read(max(512,(n+511)//512*512) or 512)
        except OSError as x:
            if x.errno==32: c.inp.clear_halt(); continue
            return data,('read '+str(x))
        if len(r)==13 and r[:4]==b'USBS': return data,('status %d residue %d'%(r[12],struct.unpack('<I',r[8:12])[0]))
        data+=r
    return data,'no status'
def sense():
    d,st=cmd(b'\x03\x00\x00\x00\x12\x00',18,0x80)
    if len(d)>=14: print('      sense key=%#x asc/ascq=%02x/%02x  (%s)'%(d[2],d[12],d[13],st))
    else: print('      sense:',d.hex(' '),st)
rnd=bytes(range(0x11,0x18))
for name,cdb,n,fl in [('F0F0 handshake',b'\xf0\xf0'+rnd.ljust(12,b'\0')+b'GP',2,0x80),
                      ('F0FF',b'\xf0\xff'+b'\0'*12+b'GP',0,0x00),
                      ('FD28 word@0',b'\xfd\x28'+b'\0'*12+b'GP',4,0x80)]:
    d,st=cmd(cdb,n,fl); print('%-16s -> %s  data=%s'%(name,st,d.hex(' ') or '(none)'))
    if 'status 1' in st or 'status 2' in st: sense()
d,st=cmd(b'\xf0\x01'+b'\0'*12+b'GP',1,0x80); print('%-16s -> %s  data=%s'%('F001',st,d.hex(' ') or '(none)'))
c.close()
