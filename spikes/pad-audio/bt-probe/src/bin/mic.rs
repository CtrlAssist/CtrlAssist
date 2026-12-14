//! Throwaway: switch a Bluetooth DualSense's microphone on (report 0x32,
//! from DS5Dongle, MIT), sort its 0x31 input reports, switch it off.
//! Args: hidraw path, seconds, file for the microphone's frames.
use std::collections::BTreeMap;
use std::fs::OpenOptions;
use std::io::{Read, Write};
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

fn mic(out: &mut std::fs::File, on: bool, seq: u8) -> std::io::Result<()> {
    let mut pkt = [0u8; 142];
    pkt[0] = 0x32;
    pkt[1] = seq << 4;
    pkt[2] = 0x91;
    pkt[3] = 1;
    pkt[4] = if on { 0b11 } else { 0b10 };
    let crc = crc32(0xa2, &pkt[..138]);
    pkt[138..].copy_from_slice(&crc.to_le_bytes());
    out.write_all(&pkt)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let a: Vec<String> = std::env::args().collect();
    let secs: f64 = a[2].parse()?;
    let mut out = OpenOptions::new().write(true).open(&a[1])?;
    let mut inp = OpenOptions::new().read(true).open(&a[1])?;
    let mut frames = std::fs::File::create(&a[3])?;
    if a.get(4).is_some_and(|s| s == "unmute") {
        let mut st = [0u8; 78];
        st[0] = 0x31; st[2] = 0x10;
        st[3] = 0xc0; st[4] = 0x03; // microphone volume, audio control; mute light, audio mute
        st[9] = 0x40; st[10] = 0x30; st[11] = 0; st[12] = 0;
        let crc = crc32(0xa2, &st[..74]);
        st[74..].copy_from_slice(&crc.to_le_bytes());
        out.write_all(&st)?;
    }
    let mut buf = [0u8; 600];
    for (phase, on, seq) in [("off", false, 0u8), ("on", true, 1), ("off again", false, 2)] {
        mic(&mut out, on, seq)?;
        let t = Instant::now();
        // (second byte, length) -> count; and the microphone frames' first bytes
        let mut kinds: BTreeMap<(u8, usize), u32> = BTreeMap::new();
        let mut tocs: BTreeMap<u8, u32> = BTreeMap::new();
        while t.elapsed() < Duration::from_secs_f64(if phase == "on" { secs } else { 0.3 }) {
            let n = inp.read(&mut buf)?;
            *kinds.entry((buf[1], n)).or_default() += 1;
            if buf[0] == 0x31 && buf[1] & 2 != 0 && n >= 74 {
                *tocs.entry(buf[3]).or_default() += 1;
                frames.write_all(&buf[3..74])?;
            }
        }
        println!("microphone {phase}: (second byte, length) -> reports {kinds:x?}; frames' first byte {tocs:x?}");
    }
    Ok(())
}
