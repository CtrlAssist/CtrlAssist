//! Throwaway: which report sets a Bluetooth DualSense's mute bit? Each kind
//! is written alone, the status byte's changes logged with their times.
//! Args: hidraw path, speaker frames file.
use std::fs::OpenOptions;
use std::io::{Read, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

fn crc32(seed: u8, data: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for &b in std::iter::once(&seed).chain(data) {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0xedb8_8320 } else { crc >> 1 };
        }
    }
    !crc
}
fn seal(p: &mut [u8]) {
    let n = p.len() - 4;
    let crc = crc32(0xa2, &p[..n]);
    p[n..].copy_from_slice(&crc.to_le_bytes());
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let a: Vec<String> = std::env::args().collect();
    let opus = std::fs::read(&a[2])?;
    let mut out = OpenOptions::new().write(true).open(&a[1])?;
    let mut inp = OpenOptions::new().read(true).open(&a[1])?;
    let start = Instant::now();
    let log: Arc<Mutex<Vec<(f64, String)>>> = Arc::default();
    let stop = Arc::new(AtomicBool::new(false));
    let reader = {
        let (log, stop) = (log.clone(), stop.clone());
        std::thread::spawn(move || {
            let mut buf = [0u8; 600];
            let mut last = None;
            let mut mics = 0u32;
            while !stop.load(Ordering::Relaxed) {
                let Ok(n) = inp.read(&mut buf) else { break };
                if n < 56 || buf[0] != 0x31 { continue; }
                if buf[1] & 0x0f != 1 { mics += 1; continue; }
                if last != Some(buf[55]) {
                    log.lock().unwrap().push((start.elapsed().as_secs_f64(), format!("  status {:#04x} mute bit {} (buttons byte {:#04x})", buf[55], (buf[55] >> 2) & 1, buf[12])));
                    last = Some(buf[55]);
                }
            }
            log.lock().unwrap().push((start.elapsed().as_secs_f64(), format!("  microphone frames seen in all: {mics}")));
        })
    };
    let say = |s: &str| log.lock().unwrap().push((start.elapsed().as_secs_f64(), s.to_string()));
    let pause = || std::thread::sleep(Duration::from_millis(1200));
    let interval = Duration::from_nanos(10_666_667);
    let (mut seq, mut counter) = (0u8, 0u8);
    let mut head = |p: &mut [u8], id: u8| { p[0] = id; p[1] = seq << 4; seq = (seq + 1) & 0x0f; p[2] = 0x91; };
    pause();
    let mut steps: Vec<(&str, u8, u8, u8, Vec<(usize, u8)>)> = vec![
        ("microphone on (0x32 mask 0b11) alone, then off", b'm', 0, 0, vec![]),
        ("state: the spike's unmute report (flags 0xc0, 0x03)", b's', 0xc0, 0x03, vec![(9, 0x40), (10, 0x30)]),
        ("state: the spike's route report (flags 0xb0, 0x80), headphones", b's', 0xb0, 0x80, vec![(7, 0x64), (8, 0x64), (40, 2)]),
        ("state: mute light only, ON (flag1 0x01)", b's', 0x00, 0x01, vec![(11, 0x01)]),
        ("state: audio mute only, microphone muted (flag1 0x02, 0x10)", b's', 0x00, 0x02, vec![(12, 0x10)]),
        ("speaker 0x36 mask 0xff, one second, then microphone off", b'p', 0xff, 0, vec![]),
        ("microphone on, then haptics 0x32 mask 0x66 for a second", b'h', 0x66, 1, vec![]),
        ("haptics 0x32 mask 0x67, 5 bytes counted, one second, then microphone off", b'h', 0x67, 5, vec![]),
        ("haptics 0x32 mask 0x67, 4 bytes counted, one second, then microphone off", b'h', 0x67, 0, vec![]),
    ];
    for (name, kind, x, y, set) in steps.drain(..) {
        say(name);
        let mut mic = |on: bool, out: &mut std::fs::File, head: &mut dyn FnMut(&mut [u8], u8)| -> std::io::Result<()> { let mut p = [0u8; 142]; head(&mut p, 0x32); p[3] = 1; p[4] = if on { 0b11 } else { 0b10 }; seal(&mut p); out.write_all(&p) };
        match kind {
            b'm' => { mic(true, &mut out, &mut head)?; pause(); mic(false, &mut out, &mut head)?; }
            b's' => { let mut st = [0u8; 78]; st[0] = 0x31; st[2] = 0x10; st[3] = x; st[4] = y; for (at, v) in set { st[at] = v; } seal(&mut st); out.write_all(&st)?; }
            b'p' => { for k in 0..94usize { let mut p = [0u8; 398]; head(&mut p, 0x36); p[3] = 7; p[4] = x; for b in &mut p[5..10] { *b = 48; } p[10] = counter; counter = counter.wrapping_add(1); p[11] = 0x92; p[12] = 64; p[77] = 0x93; p[78] = 200; p[79..279].copy_from_slice(&opus[k * 200..k * 200 + 200]); seal(&mut p); out.write_all(&p)?; std::thread::sleep(interval); } mic(false, &mut out, &mut head)?; }
            _ => { if y == 1 { mic(true, &mut out, &mut head)?; std::thread::sleep(Duration::from_millis(300)); } for k in 0..94usize { let mut p = [0u8; 142]; head(&mut p, 0x32); p[3] = if y == 5 { 5 } else { 4 }; p[4] = x; p[5] = 64; p[6] = 64; p[7] = counter; counter = counter.wrapping_add(1); p[8] = 0x92; p[9] = 64; for f in 0..64 { p[10 + f] = if (k * 64 + f) / 20 % 2 == 0 { 24 } else { 0xe8 }; } seal(&mut p); out.write_all(&p)?; std::thread::sleep(interval); } mic(false, &mut out, &mut head)?; }
        }
        pause();
        say("    (clear: audio mute only, all unmuted; mute light off)");
        for (f1, at) in [(0x02u8, 12usize), (0x01, 11)] { let mut st = [0u8; 78]; st[0] = 0x31; st[2] = 0x10; st[4] = f1; st[at] = 0; seal(&mut st); out.write_all(&st)?; std::thread::sleep(Duration::from_millis(100)); }
        pause();
    }
    say("end");
    stop.store(true, Ordering::Relaxed);
    let _ = reader.join();
    let mut log = log.lock().unwrap().clone();
    log.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut flips = 0;
    for (t, s) in log { if s.starts_with("  status") { flips += 1; if flips > 4 { continue; } } else { if flips > 4 { println!("          ... {} status changes in all in this step", flips); } flips = 0; } println!("{t:6.2}s {s}"); }
    return Ok(());
}
