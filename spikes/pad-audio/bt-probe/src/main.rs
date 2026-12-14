//! Throwaway: a DualSense on Bluetooth sent haptics as report 0x32 (layout
//! from DS5Dongle, MIT), its motion read back from its input reports.
//! Args: hidraw path, tone Hz, seconds, amplitude 0..127.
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

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let a: Vec<String> = std::env::args().collect();
    let (hz, secs, amp): (f64, f64, f64) = (a[2].parse()?, a[3].parse()?, a[4].parse()?);
    let mut out = OpenOptions::new().write(true).open(&a[1])?;
    let mut inp = OpenOptions::new().read(true).open(&a[1])?;

    // (ms since start, report id, gyro xyz, accel xyz, length)
    let seen: Arc<Mutex<Vec<(f64, u8, [i16; 6], usize)>>> = Arc::default();
    let stop = Arc::new(AtomicBool::new(false));
    let start = Instant::now();
    let reader = {
        let (seen, stop) = (seen.clone(), stop.clone());
        std::thread::spawn(move || {
            let mut buf = [0u8; 600];
            while !stop.load(Ordering::Relaxed) {
                let Ok(n) = inp.read(&mut buf) else { break };
                let mut m = [0i16; 6];
                if n >= 29 {
                    for (i, v) in m.iter_mut().enumerate() {
                        *v = i16::from_le_bytes([buf[17 + 2 * i], buf[18 + 2 * i]]);
                    }
                }
                seen.lock().unwrap().push((start.elapsed().as_secs_f64() * 1e3, buf[0], m, n));
            }
        })
    };

    let opus: Vec<u8> = a.get(5).map(std::fs::read).transpose()?.unwrap_or_default();
    let jack = a.get(6).is_some_and(|s| s == "jack");
    if !opus.is_empty() {
        // One ordinary output report: the output path, the speaker's volume and preamp.
        let mut st = [0u8; 78];
        st[0] = 0x31; st[1] = 0; st[2] = 0x10;
        st[3] = 0xb0; st[4] = 0x80;          // headphone and speaker volume, audio control; audio control 2
        st[7] = 0x64; st[8] = 0x64;          // headphone volume, speaker volume
        st[10] = if jack { 0x00 } else { 0x30 }; // output path
        st[40] = 0x02;                       // speaker preamp
        let crc = crc32(0xa2, &st[..74]);
        st[74..].copy_from_slice(&crc.to_le_bytes());
        out.write_all(&st)?;
    }
    let lead = 1.5; // quiet before and after
    std::thread::sleep(Duration::from_secs_f64(lead));
    let interval = Duration::from_nanos(10_666_667);
    let frames = (secs / interval.as_secs_f64()) as u64;
    let (mut seq, mut counter, mut phase, mut late, mut errs) = (0u8, 0u8, 0f64, 0u32, 0u32);
    let t0 = Instant::now();
    for k in 0..frames {
        if !opus.is_empty() {
            let at = (k as usize * 200) % (opus.len() / 200 * 200);
            if opus[at..at + 200].iter().all(|b| *b == 0) { let due = t0 + interval * (k as u32 + 1); if let Some(d) = due.checked_duration_since(Instant::now()) { std::thread::sleep(d); } continue; } // skipped: silence sends nothing
            let mut p = [0u8; 398];
            p[0] = 0x36; p[1] = seq << 4; seq = (seq + 1) & 0x0f;
            p[2] = 0x91; p[3] = 7; p[4] = 0xfe;
            for b in &mut p[5..10] { *b = 48; }
            p[10] = counter; counter = counter.wrapping_add(1);
            p[11] = 0x92; p[12] = 64;
            p[77] = if jack { 0x96 } else { 0x93 }; p[78] = 200;
            p[79..279].copy_from_slice(&opus[at..at + 200]);
            let crc = crc32(0xa2, &p[..394]);
            p[394..].copy_from_slice(&crc.to_le_bytes());
            if let Err(e) = out.write_all(&p) { errs += 1; if errs == 1 { eprintln!("write: {e}"); } }
            let due = t0 + interval * (k as u32 + 1);
            match due.checked_duration_since(Instant::now()) { Some(d) => std::thread::sleep(d), None => late += 1 }
            continue;
        }
        let mut pkt = [0u8; 142];
        pkt[0] = 0x32;
        pkt[1] = seq << 4;
        seq = (seq + 1) & 0x0f;
        pkt[2] = 0x91;
        pkt[3] = 4;
        pkt[4] = 0b0110_0110; // microphone off
        pkt[5] = 64;
        pkt[6] = 64;
        pkt[7] = counter;
        counter = counter.wrapping_add(1);
        pkt[8] = 0x92;
        pkt[9] = 64;
        for f in 0..32 {
            let s = ((phase.sin() * amp) as i8) as u8;
            phase += std::f64::consts::TAU * hz / 3000.0;
            pkt[10 + 2 * f] = s;
            pkt[11 + 2 * f] = s;
        }
        let crc = crc32(0xa2, &pkt[..138]);
        pkt[138..].copy_from_slice(&crc.to_le_bytes());
        if let Err(e) = out.write_all(&pkt) {
            errs += 1;
            if errs == 1 { eprintln!("write: {e}"); }
        }
        let due = t0 + interval * (k as u32 + 1);
        match due.checked_duration_since(Instant::now()) {
            Some(d) => std::thread::sleep(d),
            None => late += 1,
        }
    }
    let tone_end = start.elapsed().as_secs_f64() * 1e3;
    std::thread::sleep(Duration::from_secs_f64(lead));
    stop.store(true, Ordering::Relaxed);
    let _ = reader.join();

    let seen = seen.lock().unwrap();
    let tone_start = lead * 1e3;
    println!("frames {frames} late {late} write errors {errs}");
    let mut ids = std::collections::BTreeMap::new();
    for r in seen.iter() { *ids.entry((r.1, r.3)).or_insert(0u32) += 1; }
    println!("input reports by (id, length): {ids:x?}");
    for (name, from, to) in [("before", 200.0, tone_start - 100.0), ("during", tone_start + 300.0, tone_end - 100.0), ("after", tone_end + 400.0, tone_end + lead * 1e3)] {
        let rs: Vec<_> = seen.iter().filter(|r| r.1 == 0x31 && r.0 >= from && r.0 < to).collect();
        let n = rs.len().max(1) as f64;
        let mut sd = [0f64; 6];
        for (i, s) in sd.iter_mut().enumerate() {
            let mean = rs.iter().map(|r| f64::from(r.2[i])).sum::<f64>() / n;
            *s = (rs.iter().map(|r| (f64::from(r.2[i]) - mean).powi(2)).sum::<f64>() / n).sqrt();
        }
        println!("{name:7} {:4} reports ({:.0}/s)  gyro sd {:6.1} {:6.1} {:6.1}  accel sd {:6.1} {:6.1} {:6.1}", rs.len(), rs.len() as f64 / ((to - from) / 1e3), sd[0], sd[1], sd[2], sd[3], sd[4], sd[5]);
    }
    Ok(())
}
