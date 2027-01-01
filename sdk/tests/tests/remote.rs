//! What a computer does with an app over the link (`h92::remote`), with `tools/remote.py` itself at the other end.
use h92_app_tests::{Camera, SECOND, built, elf, stock_firmware};
use h92emu::cardimage;
use h92emu::computer::{Failure, Outcome};
use h92emu::image::patch_usb_unlock;
use h92emu::periph::sdc::Card;
use std::io::{ErrorKind, Read, Write};
use std::os::unix::net::UnixListener;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

const STATUS: u8 = 0x20;
const TAKE: u8 = 0x22;
const BUTTONS: u8 = 0x23;
const SHOW: u8 = 0x32;
const LAMP: u8 = 0x33;
/// Bits of the buttons, and their places
const LEFT: u8 = 1 << 1;
const POWER: u8 = 1 << 2;

fn here(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(name)
}
fn give(c: &mut Camera, request: u8, most: u16) -> Outcome {
    let [low, high] = most.to_le_bytes();
    c.m.control_in([0xC1, request, 0, 0, 0, 0, low, high])
}
fn take(c: &mut Camera, request: u8, value: u8, data: &[u8]) -> Outcome {
    c.m.control_out([0x41, request, value, 0, 0, 0], data)
}
fn press(c: &mut Camera, buttons: u8, ms: u16) {
    let [low, high] = ms.to_le_bytes();
    take(c, BUTTONS, 0, &[buttons, 0, low, high]).unwrap();
}
/// The example `remote` with a computer
fn link() -> Camera {
    let mut c = Camera::with_app(None, &elf("remote"));
    c.m.power_button(false);
    c.m.plug_in_computer();
    c.m.enumerated(3.0).unwrap();
    c
}

/// Runs a program in Python: `camera` is the `Camera` of `tools/remote.py`, joined to the emulated one, `screen()` what the
/// emulated screen shows, as `Picture.rgb` does. The camera's time does not go faster than the program's.
fn python(c: &mut Camera, program: &str) {
    const START: &str = r#"
import os,socket,struct,sys,time
sys.path.insert(0,sys.argv[1]); import remote,usb_link
class Device:
    def __init__(s): s.s=socket.socket(socket.AF_UNIX); s.s.connect(sys.argv[2]); s.f=s.s.makefile('rb')
    def ctrl_transfer(s,kind,request,value,index,data,timeout=None):
        n=data if kind&0x80 else len(data)
        s.s.sendall(struct.pack('<2B3H',kind,request,value,index,n)+(b'' if kind&0x80 else bytes(data)))
        good,n=struct.unpack('<BI',s.f.read(5)); d=s.f.read(n)
        if not good: raise OSError(int(d),'the camera')
        return d
device=Device(); link=object.__new__(usb_link.Link); link.device,link.interface,link.largest=device,0,4096; camera=remote.Camera(link)
def screen(): d=device.ctrl_transfer(0xff,0,0,0,0); return [tuple(d[i:i+3]) for i in range(0,len(d),3)]
def seen(p): return [p.pixel(x,y) for y in range(240) for x in range(320)]
def near(a,b): return all(abs(x-y)<12 for x,y in zip(a,b))
def same(a,b): return all(map(near,a,b))
def pause(ms):
    end=camera.status().uptime+ms
    while camera.status().uptime<end: time.sleep(.01)
"#;
    static NUMBER: AtomicU32 = AtomicU32::new(0);
    // Short: the path of a socket has 104 bytes at most
    let name = format!("h92r-{}-{}", std::process::id(), NUMBER.fetch_add(1, Ordering::Relaxed));
    let path = std::env::temp_dir().join(name);
    let listener = UnixListener::bind(&path).unwrap();
    let python = Command::new("python3")
        .args(["-Bc", &format!("{START}\n{program}")])
        .args([here("../../tools"), path.clone(), here("tests/data")])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut socket = listener.accept().unwrap().0;
    socket.set_read_timeout(Some(Duration::from_millis(1))).unwrap();
    let start = (Instant::now(), c.m.cpu.steps);
    let mut head = [0; 8];
    loop {
        match socket.read(&mut head[..1]) {
            Ok(0) => break,
            Ok(_) => {
                socket.set_read_timeout(None).unwrap();
                socket.read_exact(&mut head[1..]).unwrap();
                let mut data = vec![0; u16::from_le_bytes([head[6], head[7]]) as usize];
                let outcome = match head[0] {
                    0xFF => Ok(c.m.bus.screen.rgb().to_vec()),
                    kind if kind & 0x80 != 0 => c.m.control_in(head),
                    _ => {
                        socket.read_exact(&mut data).unwrap();
                        c.m.control_out(head[..6].try_into().unwrap(), &data)
                    }
                };
                let (good, d) = match outcome {
                    Ok(d) => (1, d),
                    Err(Failure::Stall) => (0, b"32".to_vec()),
                    Err(Failure::Gone) => (0, b"19".to_vec()),
                    Err(_) => (0, b"60".to_vec()),
                };
                let mut answer = vec![good];
                answer.extend((d.len() as u32).to_le_bytes());
                answer.extend(d);
                socket.write_all(&answer).unwrap();
                // An error if the program has ended: the next read says so
                let _ = socket.set_read_timeout(Some(Duration::from_millis(1)));
            }
            Err(e) => assert!(matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut), "{e:?}"),
        }
        let passed = (c.m.cpu.steps - start.1) as f64 / SECOND as f64;
        if passed < start.0.elapsed().as_secs_f64() {
            c.run(SECOND / 1000);
        }
    }
    let _ = std::fs::remove_file(path);
    let done = python.wait_with_output().unwrap();
    let text = String::from_utf8([done.stdout, done.stderr].concat()).unwrap();
    println!("{text}");
    assert!(done.status.success(), "{text}\nthe camera:\n{}", c.said());
}

#[test]
fn screen_and_buttons() {
    let mut c = link();
    python(
        &mut c,
        r#"
camera.still(.2); first=camera.picture(); assert same(seen(first),screen()),'not what the screen shows'
assert first==camera.picture() and first.pixel(0,0)[2]>100 and len(set(first.pixels))==2
for k in remote.NAMES:
    if k!='ok': camera.tap(k); camera.still(.2); p=camera.picture(); assert p!=first and same(seen(p),screen()),k; first=p
camera.tap('power+left'); camera.tap('left+ok+power'); camera.tap('power+projector'); pause(50); assert camera.status().lamp and not camera.status().buttons; camera.tap('power+projector'); pause(50); assert not camera.status().lamp; camera.tap('ok'); camera.tap('right',1.2)
with camera.holding('shutter'): pause(3000); assert camera.status().buttons==['shutter']
s=camera.status(); print(s); assert not s.buttons and not s.held and s.cable and s.light and not s.lamp and s.battery==512
# A screen that never rests: each picture is whole, all of one moment
camera.tap('ok'); colours=[]
for _ in range(8): pause(50); p=camera.picture(); assert len(set(p.pixels))==1,'parts of two pictures'; colours.append(p.pixels[0])
assert len(set(colours))==8,colours
try: camera.still(.3,1); assert 0,'it moves'
except TimeoutError: pass
camera.tap('ok'); camera.still(.3)
# What is not in the table is refused, and the next request is served
for f in (lambda:camera.put(0x50),lambda:camera.put(remote.BUTTONS,0,b'\x18\0\1\0'),lambda:camera.get(remote.PICTURE),lambda:camera.get(remote.TAKE),lambda:camera.put(remote.DATA,0,bytes(4096))):
    try: f(); assert 0,'not refused'
    except remote.Refused: camera.status()
remote.main(['tap','left','still','.2','shot',sys.argv[2]+'.png','status'],camera)
assert open(sys.argv[2]+'.png','rb').read(4)==b'\x89PNG'; os.remove(sys.argv[2]+'.png')
"#,
    );
    let said = c.said();
    let held = said.lines().find_map(|l| l.strip_prefix("Right up after 12")).unwrap();
    assert!(held.ends_with("ms"), "{said}");
    for button in ["Projector", "Left", "Power", "Shutter", "Right"] {
        assert!(said.contains(&format!("{button} down\n{button} up")), "{said}");
    }
}

#[test]
fn pictures_of_the_computer() {
    let mut c = link();
    python(
        &mut c,
        r#"
file=open(sys.argv[3]+'/quarters.jpg','rb').read()
def quarters():
    s=screen(); return [s[y*320+x] for x,y in ((80,60),(240,60),(80,180),(240,180))]
def ours(): return same(quarters(),((255,0,0),(0,255,0),(0,0,255),(255,255,255)))
camera.still(.2); app=screen()
camera.send(file); camera.finished(); pause(100); assert ours(),quarters()
s=camera.status(); assert s.covered and not s.lamp,'the lamp is on'
# The app goes on below it
camera.tap('ok'); n=camera.status().pictures
while camera.status().pictures<=n+10: assert ours()
assert ours()
for _ in range(5): camera.send(file)
camera.finished(); pause(100); assert ours(); camera.tap('ok'); camera.still(.2); under=camera.picture()
camera.hide(); pause(100); assert same(screen(),seen(under)) and not camera.status().covered
# A file that is no picture, or not of this size
for bad in (b'no picture',file[:300]):
    try: camera.send(bad); camera.finished(); assert 0
    except RuntimeError as e: print(e)
assert same(screen(),seen(under))
camera.lamp(True); assert camera.status().lamp; camera.lamp(False); assert not camera.status().lamp
"#,
    );
    // The computer goes in the middle of it
    python(
        &mut c,
        "camera.lamp(True); camera.send(open(sys.argv[3]+'/quarters.jpg','rb').read()); camera.finished(); camera.press('left',9)",
    );
    let status = give(&mut c, STATUS, 28).unwrap();
    assert_eq!((status[20] & 2, status[21] & 1, status[23]), (2, 1, LEFT));
    let shown = c.m.bus.screen.rgb().to_vec();
    c.run(SECOND * 33 / 10);
    let status = give(&mut c, STATUS, 28).unwrap();
    assert_eq!((status[20] & 2, status[21] & 1, status[23], status[24]), (0, 0, 0, 0));
    assert!(c.m.bus.screen.rgb() != shown);
}

#[test]
fn clock() {
    let mut c = link();
    python(
        &mut c,
        r#"
import datetime
before=camera.time(); pause(300)
to=datetime.datetime(2027,2,28,23,59,58); camera.set_time(to); assert abs((camera.time()-to).total_seconds())<=1
pause(3000)
assert camera.time()==datetime.datetime(2027,3,1,0,0,camera.time().second)
for wrong in (datetime.datetime(1999,1,1),datetime.datetime(2090,1,1)):
    try: camera.set_time(wrong); assert 0
    except RuntimeError as e: print(e)
assert camera.time().month==3
camera.set_time(); print(d:=(camera.time()-datetime.datetime.now()).total_seconds()); assert -5<d<=1
"#,
    );
}

/// The cable goes with a button held, a picture kept and the lamp on.
#[test]
fn the_cable_goes() {
    let mut c = link();
    press(&mut c, LEFT, 10_000);
    take(&mut c, TAKE, 1, &[]).unwrap();
    take(&mut c, LAMP, 1, &[]).unwrap();
    c.run(SECOND / 5);
    assert!(c.said().ends_with("Left down\n"), "{}", c.said());
    c.m.bus.per.usb.computer = false;
    c.m.bus.per.sys.power = 0;
    c.run(SECOND / 10);
    assert!(c.said().contains("Left up"), "{}", c.said());
    c.m.plug_in_computer();
    c.run(SECOND);
    let status = give(&mut c, STATUS, 28).unwrap();
    assert_eq!((status[20] & 2, status[21] & 2), (0, 0));
}

/// A real button and one of the computer, at once.
#[test]
fn the_real_buttons_go_on() {
    let mut c = link();
    press(&mut c, LEFT, 2000);
    c.run(SECOND / 5);
    // The check mark, by its code in the stock firmware
    c.m.hold(Some(1));
    c.run(SECOND / 5);
    c.m.hold(None);
    c.run(SECOND / 5);
    let said = c.said();
    let events: Vec<&str> = said
        .lines()
        .filter_map(|l| l.split(" after").next())
        .filter(|l| l.ends_with("down") || l.ends_with("up"))
        .collect();
    assert_eq!(events, ["Left down", "Ok down", "Ok up"], "{said}");
}

/// Held for 3 s, the power button ends the app, as the real one does.
#[test]
fn the_power_button_held() {
    let mut c = link();
    press(&mut c, POWER, 4000);
    let reset = c.m.run(4 * SECOND, &[], |_| {});
    assert_eq!(reset, h92emu::machine::Stop::Reset, "{}", c.said());
}

/// Started over the stock firmware, the example goes back to its disk: when asked, and by itself.
#[test]
fn back_to_the_disk() {
    for asked in [true, false] {
        let mut m = stock_firmware();
        patch_usb_unlock(&mut m.bus.per.flash.data).unwrap();
        m.bus.per.sdc.card = Some(Card::new(cardimage::with_files(&[]).unwrap()));
        m.start_app(&elf("remote")).unwrap();
        m.power_button(false);
        m.plug_in_computer();
        let mut c = Camera { m };
        c.m.enumerated(3.0).unwrap();
        assert_eq!(take(&mut c, SHOW, 9, &[]), Err(Failure::Stall));
        if asked {
            take(&mut c, 3, 1, &[]).unwrap();
        }
        let limit = if asked { 1.0 } else { 32.0 };
        assert!(c.m.usb_until(limit, |m| m.bus.per.usb.host.device.is_none()).unwrap());
        assert_eq!(c.m.enumerated(12.0).unwrap().id(), (0x1b3f, 0x8301));
    }
}

/// An app without room for a copy of its screen, and then in its panic: its message can be read, and a button leaves
/// it.
#[test]
fn no_memory_and_a_panic() {
    let app = std::fs::read(built("test-apps", "--bin", "no_memory")).unwrap();
    let mut c = Camera::with_app(None, &app);
    c.m.power_button(false);
    c.m.plug_in_computer();
    c.until_said(3 * SECOND, "bytes left");
    python(
        &mut c,
        r#"
colours=[]
for _ in range(4): p=camera.picture(); assert len(set(p.pixels))==1,'parts of two pictures'; colours.append(p.pixels[0]); pause(100)
assert len(set(colours))==4,colours
try: camera.send(open(sys.argv[3]+'/quarters.jpg','rb').read()); camera.finished(); assert 0,'it had memory'
except (RuntimeError,remote.Refused) as e: print(e)
camera.press('left',.1); pause(1000)
text=camera.text(); print(text); assert 'on purpose' in text
p=camera.picture(); assert same(seen(p),screen()) and p.pixel(0,0)[0]>100 and len(set(p.pixels))==2
"#,
    );
}

/// Our firmware from the computer, and again after the card's time as a disk.
#[test]
fn our_firmware() {
    let app = std::fs::read(built("firmware", "--bin", "firmware")).unwrap();
    let mut c = Camera::with_app(None, &app);
    c.m.power_button(false);
    c.m.plug_in_computer();
    c.m.enumerated(3.0).unwrap();
    python(
        &mut c,
        r#"
camera.still(.2); home=camera.picture(); assert same(seen(home),screen())
camera.tap('right'); camera.still(.2); menu=camera.picture(); assert menu!=home and same(seen(menu),screen())
camera.tap('left'); camera.still(.2); assert camera.picture()==home
print(camera.status())
"#,
    );
}
