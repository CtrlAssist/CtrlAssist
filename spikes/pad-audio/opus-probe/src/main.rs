//! Throwaway: can opus-rs make the frame a DualSense's speaker takes
//! (48 kHz, stereo, 10 ms, CELT only, constant rate, 200 bytes), and decode
//! the microphone's? Args: out packets file, mic frames file, out pcm file.
use opus_rs::{Application, OpusDecoder, OpusEncoder};
use std::io::Write;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let a: Vec<String> = std::env::args().collect();
    let mut enc = OpusEncoder::new(48000, 2, Application::RestrictedLowDelay)?;
    enc.bitrate_bps = 160_000;
    enc.use_cbr = true;
    enc.complexity = 0;
    let mut out = std::fs::File::create(&a[1])?;
    let (mut sizes, mut tocs) = (std::collections::BTreeMap::new(), std::collections::BTreeMap::new());
    let mut phase = 0f64;
    let t = std::time::Instant::now();
    // 6 s: half a second of a 469.33 Hz tone (440 at the pad's rate), half of
    // nothing, the nothing written as 200 zero bytes for the sender to skip.
    for k in 0..600 {
        let mut pcm = [0f32; 960];
        for f in 0..480 {
            let s = (phase.sin() * 0.25) as f32;
            phase += std::f64::consts::TAU * 469.33 / 48000.0;
            pcm[2 * f] = s;
            pcm[2 * f + 1] = s;
        }
        let mut buf = [0u8; 400];
        let n = enc.encode(&pcm, 480, &mut buf)?;
        *sizes.entry(n).or_insert(0u32) += 1;
        *tocs.entry(buf[0]).or_insert(0u32) += 1;
        if (k / 50) % 2 == 0 { out.write_all(&buf[..200])?; } else { out.write_all(&[0u8; 200])?; }
    }
    println!("encoded 600 frames in {:?}: sizes {sizes:?}, first bytes {tocs:x?}", t.elapsed());

    let mic = std::fs::read(&a[2])?;
    let mut dec = OpusDecoder::new(48000, 1)?;
    let mut pcm_out = std::fs::File::create(&a[3])?;
    let (mut ok, mut bad, mut peak) = (0u32, 0u32, 0f32);
    for frame in mic.chunks_exact(71) {
        let mut pcm = [0f32; 960];
        match dec.decode(frame, 480, &mut pcm) {
            Ok(n) => {
                ok += 1;
                for s in &pcm[..n] {
                    peak = peak.max(s.abs());
                    pcm_out.write_all(&((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes())?;
                }
            }
            Err(e) => { bad += 1; if bad == 1 { eprintln!("decode: {e}"); } }
        }
    }
    println!("microphone: decoded {ok} frames, refused {bad}, peak {peak:.3}");
    Ok(())
}
