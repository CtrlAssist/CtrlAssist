//! Throwaway: one second of a tone in the left channel, then one in the right.
use opus_rs::{Application, OpusEncoder};
use std::io::Write;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut enc = OpusEncoder::new(48000, 2, Application::RestrictedLowDelay)?;
    enc.bitrate_bps = 160_000;
    enc.use_cbr = true;
    enc.complexity = 0;
    let mut out = std::fs::File::create(std::env::args().nth(1).ok_or("file")?)?;
    let mut phase = 0f64;
    for k in 0..188 {
        let mut pcm = [0f32; 960];
        for f in 0..480 {
            let s = (phase.sin() * 0.12) as f32;
            phase += std::f64::consts::TAU * 469.33 / 48000.0;
            pcm[2 * f + usize::from(k >= 94)] = s;
        }
        let mut buf = [0u8; 400];
        let n = enc.encode(&pcm, 480, &mut buf)?;
        assert_eq!(n, 200);
        out.write_all(&buf[..200])?;
    }
    Ok(())
}
