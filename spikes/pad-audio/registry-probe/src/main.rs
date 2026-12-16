//! Throwaway: from a pad's event node to its PipeWire ports, and back after
//! the server goes. Args: an event node (/dev/input/eventN), or `stand-in`
//! for a second null sink in the pad's place on a server with no cards.
//! Runs until killed. Nothing here polls: every wait is on a channel, or on
//! inotify for the server's socket.
use pipewire_native::properties::Properties;
use pipewire_native::proxy::{
    device::{Device, DeviceEvents},
    registry::RegistryEvents,
    HasProxy, ProxyEvents,
};
use pipewire_native::{context::Context, thread_loop::ThreadLoop, types};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Sender};
use std::time::Instant;

enum Event {
    Global(u32, String, u32, BTreeMap<String, String>),
    Gone(u32),
    Sysfs(u32, Option<String>),
    Bound(&'static str, u32),
    ObjectError(&'static str, String),
    Lost(String),
}

/// The USB device above a sysfs path: the nearest parent with a `devnum`.
fn usb_device(path: &Path) -> Option<PathBuf> {
    let real = std::fs::canonicalize(path).ok()?;
    real.ancestors().find(|p| p.join("devnum").exists()).map(Into::into)
}

fn watch(p: &dyn HasProxy, what: &'static str, tx: &Sender<Event>) {
    let (b, bp, e) = (tx.clone(), tx.clone(), tx.clone());
    p.proxy().add_listener(ProxyEvents {
        bound: Some(Box::new(move |id| drop(b.send(Event::Bound(what, id))))),
        bound_props: Some(Box::new(move |id, _| drop(bp.send(Event::Bound(what, id))))),
        error: Some(Box::new(move |_, res, m| {
            drop(e.send(Event::ObjectError(what, format!("{res} {m}"))))
        })),
        ..Default::default()
    });
}

fn session(pad: Option<&Path>, t0: Instant) -> Result<(), Box<dyn std::error::Error>> {
    let (tx, rx) = channel();
    let lp = ThreadLoop::new(&Properties::new()).ok_or("thread loop")?;
    let mut cp = Properties::new();
    cp.set(pipewire_native::keys::CONFIG_NAME, "null".into());
    let context = Context::new(lp.main_loop(), cp)?;
    let core = context.connect(None)?;
    let lost = tx.clone();
    core.proxy().add_listener(ProxyEvents {
        error: Some(Box::new(move |_, res, m| drop(lost.send(Event::Lost(format!("{res} {m}")))))),
        ..Default::default()
    });
    let registry = core.registry()?;
    let (g, r) = (tx.clone(), tx.clone());
    registry.add_listener(RegistryEvents {
        global: Some(Box::new(move |id, _, ty, v, props| {
            let props = props.iter().map(|(k, v)| (k.into(), v.into())).collect();
            drop(g.send(Event::Global(id, ty.into(), v, props)));
        })),
        global_remove: Some(Box::new(move |id| drop(r.send(Event::Gone(id))))),
    });
    lp.run();
    eprintln!("[{:?}] connected", t0.elapsed());

    let sink = |name: &str| {
        let mut p = Properties::new();
        for (k, v) in [
            ("factory.name", "support.null-audio-sink"),
            ("node.name", name),
            ("node.description", name),
            ("media.class", "Audio/Sink"),
            ("audio.position", "[FL,FR,RL,RR]"),
        ] {
            p.set(k, v.into());
        }
        core.create_object("adapter", types::interface::NODE, 3, &p)
    };
    let mut held: Vec<Box<dyn HasProxy>> = Vec::new();
    {
        let _l = lp.lock();
        let s = sink("ctrlassist-probe")?;
        watch(&*s, "our sink", &tx);
        held.push(s);
        if pad.is_none() {
            let s = sink("ctrlassist-stand-in")?;
            watch(&*s, "stand-in", &tx);
            held.push(s);
        }
    }

    let (mut ours, mut card, mut theirs, mut source) = (None, None, None, None);
    let mut nodes: BTreeMap<u32, BTreeMap<String, String>> = BTreeMap::new();
    let mut ports: BTreeMap<u32, (u32, String, String, bool)> = BTreeMap::new();
    let mut linked: Vec<(u32, u32)> = Vec::new();
    for event in rx {
        match event {
            Event::Lost(why) => {
                eprintln!("[{:?}] lost: {why}", t0.elapsed());
                break;
            }
            Event::ObjectError(what, why) => eprintln!("[{:?}] {what}: error {why}", t0.elapsed()),
            Event::Bound(what, id) => {
                eprintln!("[{:?}] {what} bound as {id}", t0.elapsed());
                match what {
                    "our sink" => ours = Some(id),
                    "stand-in" => theirs = Some(id),
                    _ => {}
                }
            }
            Event::Gone(id) => {
                if [card, theirs, source, ours].contains(&Some(id)) {
                    eprintln!("[{:?}] gone: {id}", t0.elapsed());
                }
                if card == Some(id) { card = None }
                if theirs == Some(id) { theirs = None }
                if source == Some(id) { source = None }
                nodes.remove(&id);
                if ports.remove(&id).is_some() {
                    linked.retain(|(o, i)| *o != id && *i != id);
                }
            }
            Event::Sysfs(id, path) => {
                let usb = path.as_ref().and_then(|p| usb_device(Path::new(&format!("/sys{p}"))));
                let same = usb.is_some() && usb.as_deref() == pad;
                eprintln!("[{:?}] device {id} sysfs {path:?} usb {usb:?} pad's: {same}", t0.elapsed());
                if same { card = Some(id) }
            }
            Event::Global(id, ty, v, props) => {
                let text = format!("{props:?}");
                if text.contains("DualSense") || text.contains("ctrlassist") {
                    eprintln!("[{:?}] global {id} {ty} {props:?}", t0.elapsed());
                }
                if ty == types::interface::DEVICE && props.get("media.class").is_some_and(|c| c == "Audio/Device") {
                    let _l = lp.lock();
                    let object = registry.bind(id, &ty, v)?;
                    if let Some(d) = object.downcast::<Device>() {
                        let t = tx.clone();
                        d.add_listener(DeviceEvents {
                            info: Some(Box::new(move |i| {
                                drop(t.send(Event::Sysfs(i.id, i.props.get("device.sysfs.path").map(Into::into))))
                            })),
                            ..Default::default()
                        });
                    }
                    held.push(object);
                } else if ty == types::interface::NODE {
                    nodes.insert(id, props);
                } else if ty == types::interface::PORT {
                    let get = |k: &str| props.get(k).cloned().unwrap_or_default();
                    ports.insert(id, (get("node.id").parse()?, get("port.direction"), get("audio.channel"), get("port.monitor") == "true"));
                }
            }
        }
        if let Some(c) = card {
            for (id, p) in &nodes {
                if p.get("device.id").and_then(|d| d.parse().ok()) == Some(c) {
                    match p.get("media.class").map(String::as_str) {
                        Some("Audio/Sink") if theirs != Some(*id) => {
                            theirs = Some(*id);
                            eprintln!("[{:?}] the pad's sink is {id}", t0.elapsed());
                        }
                        Some("Audio/Source") if source != Some(*id) => {
                            source = Some(*id);
                            eprintln!("[{:?}] the pad's source is {id}", t0.elapsed());
                        }
                        _ => {}
                    }
                }
            }
        }
        let (Some(o), Some(t)) = (ours, theirs) else { continue };
        for (out, (n, dir, ch, _)) in &ports {
            if *n != o || dir != "out" { continue }
            let Some((inp, _)) = ports.iter().find(|(_, (n, d, c, _))| *n == t && d == "in" && c == ch) else { continue };
            if linked.contains(&(*out, *inp)) { continue }
            linked.push((*out, *inp));
            let mut p = Properties::new();
            for (k, v) in [("link.output.node", o), ("link.output.port", *out), ("link.input.node", t), ("link.input.port", *inp)] {
                p.set(k, v.to_string());
            }
            let _l = lp.lock();
            let l = core.create_object("link-factory", types::interface::LINK, 3, &p)?;
            watch(&*l, "link", &tx);
            held.push(l);
            eprintln!("[{:?}] linking {ch}: {o}:{out} -> {t}:{inp}", t0.elapsed());
        }
    }
    drop(held);
    lp.quit();
    core.disconnect();
    eprintln!("[{:?}] torn down", t0.elapsed());
    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let arg = std::env::args().nth(1).ok_or("an event node, or stand-in")?;
    let pad = if arg == "stand-in" {
        None
    } else {
        let name = Path::new(&arg).file_name().ok_or("event node")?;
        let usb = usb_device(&Path::new("/sys/class/input").join(name)).ok_or("no USB device above it")?;
        eprintln!("{arg} is on {usb:?}");
        Some(usb)
    };
    pipewire_native::init();
    let dir = std::env::var_os("PIPEWIRE_RUNTIME_DIR").or(std::env::var_os("XDG_RUNTIME_DIR")).ok_or("runtime dir")?;
    let t0 = Instant::now();
    loop {
        // Watched before connecting, so a socket made in between is seen.
        let mut inotify = inotify::Inotify::init()?;
        inotify.watches().add(&dir, inotify::WatchMask::CREATE | inotify::WatchMask::MOVED_TO)?;
        match session(pad.as_deref(), t0) {
            Ok(()) => continue,
            Err(e) => eprintln!("[{:?}] no session: {e}", t0.elapsed()),
        }
        let mut buf = [0; 4096];
        loop {
            if inotify.read_events_blocking(&mut buf)?.any(|e| e.name == Some("pipewire-0".as_ref())) {
                eprintln!("[{:?}] the socket is there", t0.elapsed());
                break;
            }
        }
    }
}
