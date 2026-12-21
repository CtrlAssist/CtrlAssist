//! Throwaway: a null sink between a DualSense's microphone and its own
//! headphones, with its level set from the client as lines are typed.
//!
//! Args: the node's media class (`Audio/Sink`, or a class no desktop
//! lists), then optionally a quantum to ask for (`128`), then `auto` to
//! have the adapter configure its own ports.
//! Stdin: a number sets the level (cubed into the gain); `q` ends.
use pipewire_native::properties::Properties;
use pipewire_native::proxy::{
    device::{Device, DeviceEvents},
    node::{Node, NodeEvents},
    registry::RegistryEvents,
    HasProxy, ProxyEvents,
};
use pipewire_native::{context::Context, thread_loop::ThreadLoop, types};
use pipewire_native_spa::param::{props::Prop, ParamType};
use pipewire_native_spa::pod::types::{ObjectType, PropertyFlags};
use std::collections::BTreeMap;
use std::io::BufRead;
use std::sync::mpsc::{channel, Sender};
use std::time::Instant;

enum Event {
    Global(u32, String, u32, BTreeMap<String, String>),
    Gone(u32),
    Bound(&'static str, u32),
    ObjectError(&'static str, String),
    Param(&'static str, String, u32),
    Level(f32),
    Quit,
}

fn watch(p: &dyn HasProxy, what: &'static str, tx: &Sender<Event>) {
    let (b, e) = (tx.clone(), tx.clone());
    p.proxy().add_listener(ProxyEvents {
        bound_props: Some(Box::new(move |id, _| drop(b.send(Event::Bound(what, id))))),
        error: Some(Box::new(move |_, res, m| {
            drop(e.send(Event::ObjectError(what, format!("{res} {m}"))))
        })),
        ..Default::default()
    });
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let class = args.next().ok_or("a media class")?;
    let rest: Vec<String> = args.collect();
    let quantum = rest.iter().find_map(|a| a.parse::<u32>().ok());
    let auto = rest.iter().any(|a| a == "auto");
    // Which nodes the microphone and the headphones are: a part of each's name.
    let from = std::env::var("PROBE_SOURCE").unwrap_or_else(|_| "DualSense".into());
    let to = std::env::var("PROBE_SINK").unwrap_or_else(|_| "DualSense".into());
    pipewire_native::init();
    let t0 = Instant::now();
    let (tx, rx) = channel();
    let lp = ThreadLoop::new(&Properties::new()).ok_or("thread loop")?;
    let mut cp = Properties::new();
    cp.set(pipewire_native::keys::CONFIG_NAME, "null".into());
    let context = Context::new(lp.main_loop(), cp)?;
    let core = context.connect(None)?;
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

    let mut held: Vec<Box<dyn HasProxy>> = Vec::new();
    let node: Node = {
        let mut p = Properties::new();
        let latency = quantum.map(|q| format!("{q}/48000"));
        let mut pairs = vec![
            ("factory.name", "support.null-audio-sink"),
            ("node.name", "ctrlassist-intercom-probe"),
            ("node.description", "CtrlAssist intercom probe"),
            ("media.class", class.as_str()),
            ("audio.position", "[MONO]"),
            ("monitor.channel-volumes", "true"),
        ];
        if let Some(l) = &latency {
            pairs.push(("node.latency", l));
        }
        if auto {
            pairs.push(("adapter.auto-port-config", "{ mode = dsp monitor = true position = preserve }"));
        }
        for (k, v) in pairs {
            p.set(k, v.into());
        }
        let _l = lp.lock();
        let s = core.create_object("adapter", types::interface::NODE, 3, &p)?;
        watch(&*s, "our node", &tx);
        let node = s.downcast::<Node>().ok_or("not a node")?;
        let t = tx.clone();
        node.add_listener(NodeEvents {
            param: Some(Box::new(move |_, id, index, _, _pod| {
                drop(t.send(Event::Param("our node", format!("{id:?}"), index)))
            })),
            ..Default::default()
        });
        node.subscribe_params(&[ParamType::Props])?;
        held.push(s);
        node
    };

    let typed = tx.clone();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines().map_while(Result::ok) {
            match line.trim().parse::<f32>() {
                Ok(level) => drop(typed.send(Event::Level(level))),
                Err(_) if line.trim() == "q" => break,
                Err(_) => {}
            }
        }
        drop(typed.send(Event::Quit));
    });

    let (mut ours, mut sink, mut source) = (None, None, None);
    let mut ports: BTreeMap<u32, (u32, String, String, bool)> = BTreeMap::new();
    let mut linked: Vec<(u32, u32)> = Vec::new();
    for event in rx {
        match event {
            Event::Quit => break,
            Event::Level(level) => {
                let gain = level * level * level;
                let _l = lp.lock();
                let sent = node.set_param(
                    ParamType::Props,
                    ObjectType::Props,
                    0,
                    Box::new(move |o| o.push_property(Prop::ChannelVolumes, PropertyFlags::empty(), &[gain][..])),
                );
                eprintln!("[{:?}] level {level} gain {gain}: {sent:?}", t0.elapsed());
            }
            Event::Param(what, id, index) => eprintln!("[{:?}] {what}: told of {id} #{index}", t0.elapsed()),
            Event::ObjectError(what, why) => eprintln!("[{:?}] {what}: error {why}", t0.elapsed()),
            Event::Bound(what, id) => {
                eprintln!("[{:?}] {what} bound as {id}", t0.elapsed());
                if what == "our node" {
                    ours = Some(id);
                }
            }
            Event::Gone(id) => {
                if ports.remove(&id).is_some() {
                    linked.retain(|(o, i)| *o != id && *i != id);
                }
            }
            Event::Global(id, ty, v, props) => {
                let get = |k: &str| props.get(k).cloned().unwrap_or_default();
                let pads = format!("{props:?}").contains("DualSense");
                if ty == types::interface::DEVICE && pads {
                    eprintln!("[{:?}] the pad's card is device {id}", t0.elapsed());
                    let _l = lp.lock();
                    let object = registry.bind(id, &ty, v)?;
                    if let Some(d) = object.downcast::<Device>() {
                        let t = tx.clone();
                        d.add_listener(DeviceEvents {
                            param: Some(Box::new(move |_, id, index, _, _pod| {
                                drop(t.send(Event::Param("the card", format!("{id:?}"), index)))
                            })),
                            ..Default::default()
                        });
                        d.subscribe_params(&[ParamType::EnumRoute])?;
                    }
                    held.push(object);
                } else if ty == types::interface::NODE && (get("node.name").contains(&from) || get("node.name").contains(&to)) {
                    match get("media.class").as_str() {
                        "Audio/Sink" if get("node.name").contains(&to) => sink = Some(id),
                        "Audio/Source" if get("node.name").contains(&from) => source = Some(id),
                        _ => {}
                    }
                    eprintln!("[{:?}] {} {} is node {id}", t0.elapsed(), get("media.class"), get("node.name"));
                } else if ty == types::interface::PORT {
                    let node: u32 = get("node.id").parse()?;
                    if Some(node) == ours {
                        eprintln!("[{:?}] our port {id}: {} {} monitor {}", t0.elapsed(), get("port.direction"), get("port.name"), get("port.monitor"));
                    }
                    ports.insert(id, (node, get("port.direction"), get("audio.channel"), get("port.monitor") == "true"));
                }
            }
        }
        let (Some(o), Some(s), Some(m)) = (ours, sink, source) else { continue };
        let mut want: Vec<(u32, u32, u32, u32)> = Vec::new();
        let our_in = ports.iter().find(|(_, (n, d, _, _))| *n == o && d == "in").map(|(p, _)| *p);
        let our_out = ports.iter().find(|(_, (n, d, _, mon))| *n == o && d == "out" && *mon).map(|(p, _)| *p);
        for (id, (n, d, ch, _)) in &ports {
            if *n == m && d == "out" {
                if let Some(i) = our_in {
                    want.push((m, *id, o, i));
                }
            }
            if *n == s && d == "in" && (ch == "FL" || ch == "FR") {
                if let Some(out) = our_out {
                    want.push((o, out, s, *id));
                }
            }
        }
        for (on, op, inn, ip) in want {
            if linked.contains(&(op, ip)) {
                continue;
            }
            linked.push((op, ip));
            let mut p = Properties::new();
            for (k, v) in [("link.output.node", on), ("link.output.port", op), ("link.input.node", inn), ("link.input.port", ip)] {
                p.set(k, v.to_string());
            }
            let _l = lp.lock();
            let l = core.create_object("link-factory", types::interface::LINK, 3, &p)?;
            watch(&*l, "link", &tx);
            held.push(l);
            eprintln!("[{:?}] linking {on}:{op} -> {inn}:{ip}", t0.elapsed());
        }
    }
    drop(held);
    lp.quit();
    core.disconnect();
    eprintln!("[{:?}] torn down", t0.elapsed());
    Ok(())
}
