//! Throwaway: can a panic in one of pipewire-native's loop callbacks be
//! caught by the thread that runs the loop?
use pipewire_native::{main_loop::MainLoop, properties::Properties};
fn main() {
    pipewire_native::init();
    let t = std::thread::spawn(|| {
        let caught = std::panic::catch_unwind(|| {
            let l = MainLoop::new(&Properties::new()).unwrap();
            let mut s = l.add_event(Box::new(|_| panic!("as add_mem's todo! would"))).unwrap();
            l.signal_event(&mut s).unwrap();
            l.enter();
            let _ = l.iterate(Some(std::time::Duration::from_secs(1)));
            l.leave();
        });
        eprintln!("caught: {}", caught.is_err());
    });
    let _ = t.join();
    eprintln!("the process is still here");
}
