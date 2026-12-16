//! Throwaway: registry-probe's restart, through the `pipewire` crate and
//! libpipewire: two virtual sinks, their ports linked, made again after
//! the server goes. `panic` as the argument panics in a callback instead.
use pipewire as pw;
use pw::{properties::properties, proxy::ProxyT, types::ObjectType};
use std::{cell::RefCell, collections::BTreeMap, rc::Rc, time::Instant};

#[derive(Default)]
struct State {
    ours: Option<u32>,
    theirs: Option<u32>,
    ports: BTreeMap<u32, (u32, String, String)>,
    links: BTreeMap<(u32, u32), pw::link::Link>,
}

fn session(t0: Instant, panic: bool) -> Result<(), pw::Error> {
    let lp = pw::main_loop::MainLoopRc::new(None)?;
    let context = pw::context::ContextRc::new(&lp, None)?;
    let core = context.connect_rc(None)?;
    let st = Rc::new(RefCell::new(State::default()));
    let _cl = core.add_listener_local().error({
        let lp = lp.clone();
        move |id, _, res, m| {
            eprintln!("[{:?}] error on {id}: {res} {m}", t0.elapsed());
            if id == pw::core::PW_ID_CORE { lp.quit() }
        }
    }).register();
    let registry = core.get_registry_rc()?;
    let relink = {
        let (st, core) = (st.clone(), core.clone());
        move || {
            let mut s = st.borrow_mut();
            let ports = s.ports.clone();
            s.links.retain(|(o, i), _| ports.contains_key(o) && ports.contains_key(i));
            let (Some(o), Some(t)) = (s.ours, s.theirs) else { return };
            for (out, (n, d, c)) in &ports {
                if *n != o || d != "out" { continue }
                let Some((inp, _)) = ports.iter().find(|(_, (n, d, ch))| *n == t && d == "in" && ch == c) else { continue };
                if s.links.contains_key(&(*out, *inp)) { continue }
                let l = core.create_object::<pw::link::Link>("link-factory", &properties! {
                    "link.output.node" => o.to_string(), "link.output.port" => out.to_string(),
                    "link.input.node" => t.to_string(), "link.input.port" => inp.to_string(),
                }).expect("link");
                eprintln!("[{:?}] linking {c}", t0.elapsed());
                s.links.insert((*out, *inp), l);
            }
        }
    };
    let _rl = registry.add_listener_local().global({
        let (st, relink) = (st.clone(), relink.clone());
        move |g| {
            if panic { panic!("in our own callback") }
            if g.type_ != ObjectType::Port { return }
            let p = g.props.unwrap();
            let get = |k: &str| p.get(k).unwrap_or_default().to_string();
            st.borrow_mut().ports.insert(g.id, (get("node.id").parse().unwrap(), get("port.direction"), get("audio.channel")));
            relink();
        }
    }).global_remove({
        let (st, relink) = (st.clone(), relink.clone());
        move |id| { if st.borrow_mut().ports.remove(&id).is_some() { relink() } }
    }).register();
    let mut keep = Vec::new();
    for ours in [true, false] {
        let name = if ours { "ctrlassist-probe" } else { "ctrlassist-stand-in" };
        let node = core.create_object::<pw::node::Node>("adapter", &properties! {
            "factory.name" => "support.null-audio-sink", "node.name" => name,
            "media.class" => "Audio/Sink", "audio.position" => "[FL,FR,RL,RR]",
        })?;
        let l = node.upcast_ref().add_listener_local().bound({
            let (st, relink) = (st.clone(), relink.clone());
            move |id| {
                eprintln!("[{:?}] {name} bound as {id}", t0.elapsed());
                { let mut s = st.borrow_mut(); if ours { s.ours = Some(id) } else { s.theirs = Some(id) } }
                relink();
            }
        }).register();
        keep.push((l, node));
    }
    eprintln!("[{:?}] connected", t0.elapsed());
    lp.run();
    Ok(())
}

fn main() {
    let panic = std::env::args().nth(1).as_deref() == Some("panic");
    pw::init();
    let dir = std::env::var_os("PIPEWIRE_RUNTIME_DIR").unwrap();
    let t0 = Instant::now();
    if panic {
        let caught = std::thread::spawn(move || drop(session(t0, true))).join().is_err();
        eprintln!("the process is still here, caught: {caught}");
        return;
    }
    loop {
        let mut i = inotify::Inotify::init().unwrap();
        i.watches().add(&dir, inotify::WatchMask::CREATE | inotify::WatchMask::MOVED_TO).unwrap();
        if let Err(e) = session(t0, false) {
            eprintln!("[{:?}] no session: {e}", t0.elapsed());
            let mut b = [0; 4096];
            while !i.read_events_blocking(&mut b).unwrap().any(|e| e.name == Some("pipewire-0".as_ref())) {}
        }
    }
}
