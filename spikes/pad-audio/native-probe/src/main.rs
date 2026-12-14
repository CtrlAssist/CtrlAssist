//! Throwaway: can pipewire-native make a null sink and a link, and do they
//! go when the connection does? Args: output-node output-port input-node
//! input-port (ids) for one link from an existing node, then seconds to hold.
use pipewire_native::properties::Properties;
use pipewire_native::{context::Context, thread_loop::ThreadLoop, types};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let a: Vec<String> = std::env::args().collect();
    pipewire_native::init();
    let main_loop = ThreadLoop::new(&Properties::new()).ok_or("thread loop")?;
    let mut cp = Properties::new();
    cp.set(pipewire_native::keys::CONFIG_NAME, "null".into());
    let context = Context::new(main_loop.main_loop(), cp)?;
    let core = context.connect(None)?;
    main_loop.run();

    let mut sink = Properties::new();
    for (k, v) in [
        ("factory.name", "support.null-audio-sink"),
        ("node.name", "ctrlassist-native-sink"),
        ("node.description", "CtrlAssist native probe"),
        ("media.class", "Audio/Sink"),
        ("audio.position", "[FL,FR,RL,RR]"),
    ] {
        sink.set(k, v.into());
    }
    let guard = main_loop.lock();
    let node = core.create_object("adapter", types::interface::NODE, 3, &sink);
    eprintln!("create node: {:?}", node.as_ref().map(|_| "ok").map_err(|e| e.to_string()));
    let mut link = Properties::new();
    for (k, v) in [
        ("link.output.node", &a[1]),
        ("link.output.port", &a[2]),
        ("link.input.node", &a[3]),
        ("link.input.port", &a[4]),
    ] {
        link.set(k, v.clone());
    }
    let l = core.create_object("link-factory", types::interface::LINK, 3, &link);
    eprintln!("create link: {:?}", l.as_ref().map(|_| "ok").map_err(|e| e.to_string()));
    drop(guard);
    std::thread::sleep(std::time::Duration::from_secs(a[5].parse()?));
    Ok(())
}
