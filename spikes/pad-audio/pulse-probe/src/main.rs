//! Throwaway: do a sink's samples reach a process through PipeWire's
//! PulseAudio server by the `pulseaudio` crate alone? Args: source name,
//! seconds, fragment frames. Adapted from the crate's record example.
use pulseaudio::protocol;
use std::ffi::CString;
use std::io::{BufReader, Read};
use std::os::unix::net::UnixStream;
use std::time::Instant;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let a: Vec<String> = std::env::args().collect();
    let secs: f64 = a[2].parse()?;
    let frag_frames: u32 = a[3].parse()?;
    let path = pulseaudio::socket_path_from_env().ok_or("no PulseAudio socket")?;
    let mut sock = BufReader::new(UnixStream::connect(path)?);
    let cookie = pulseaudio::cookie_path_from_env().and_then(|p| std::fs::read(p).ok()).unwrap_or_default();
    protocol::write_command_message(sock.get_mut(), 0, &protocol::Command::Auth(protocol::AuthParams { version: protocol::MAX_VERSION, supports_shm: false, supports_memfd: false, cookie }), protocol::MAX_VERSION)?;
    let (_, auth) = protocol::read_reply_message::<protocol::AuthReply>(&mut sock, protocol::MAX_VERSION)?;
    let v = protocol::MAX_VERSION.min(auth.version);
    let mut props = protocol::Props::new();
    props.set(protocol::Prop::ApplicationName, CString::new("ctrlassist-spike")?);
    protocol::write_command_message(sock.get_mut(), 1, &protocol::Command::SetClientName(props), v)?;
    let _ = protocol::read_reply_message::<protocol::SetClientNameReply>(&mut sock, v)?;

    protocol::write_command_message(sock.get_mut(), 10, &protocol::Command::GetSourceInfo(protocol::GetSourceInfo { name: Some(CString::new(a[1].clone())?), ..Default::default() }), v)?;
    let (_, src) = protocol::read_reply_message::<protocol::SourceInfo>(&mut sock, v)?;
    let ch = src.channel_map.num_channels();
    println!("source {:?}: {:?}, {} channels", src.name, src.sample_spec, ch);

    let spec = protocol::SampleSpec { format: protocol::SampleFormat::S16Le, channels: ch, sample_rate: 48000 };
    let frag = frag_frames * u32::from(ch) * 2;
    protocol::write_command_message(sock.get_mut(), 99, &protocol::Command::CreateRecordStream(protocol::RecordStreamParams {
        source_index: Some(src.index),
        sample_spec: spec,
        channel_map: src.channel_map,
        buffer_attr: protocol::stream::BufferAttr { fragment_size: frag, ..Default::default() },
        flags: protocol::stream::StreamFlags { adjust_latency: true, ..Default::default() },
        ..Default::default()
    }), v)?;
    let (_, rs) = protocol::read_reply_message::<protocol::CreateRecordStreamReply>(&mut sock, v)?;
    println!("asked fragment {frag} bytes, granted {} ; stream spec {:?}", rs.buffer_attr.fragment_size, rs.sample_spec);

    let start = Instant::now();
    let (mut bytes, mut chunks, mut peak, mut onset) = (0u64, std::collections::BTreeMap::new(), vec![0i32; ch as usize], None);
    let (mut last, mut gaps) = (Instant::now(), Vec::new());
    let mut buf = Vec::new();
    while start.elapsed().as_secs_f64() < secs {
        let desc = protocol::read_descriptor(&mut sock)?;
        if desc.channel == u32::MAX {
            let _ = protocol::Command::read_tag_prefixed(&mut sock, v)?;
            continue;
        }
        buf.resize(desc.length as usize, 0);
        sock.read_exact(&mut buf)?;
        gaps.push(last.elapsed().as_secs_f64() * 1e3);
        last = Instant::now();
        *chunks.entry(desc.length).or_insert(0u32) += 1;
        for (i, s) in buf.chunks_exact(2).enumerate() {
            let s = i32::from(i16::from_le_bytes([s[0], s[1]])).abs();
            let c = i % ch as usize;
            if s > peak[c] { peak[c] = s; }
            if s > 50 && onset.is_none() { onset = Some(start.elapsed().as_secs_f64() * 1e3); }
        }
        bytes += u64::from(desc.length);
    }
    gaps.sort_by(|a, b| a.total_cmp(b));
    let frames = bytes / (u64::from(ch) * 2);
    println!("{} frames in {:.2} s ({:.0}/s); chunk sizes {:?}; peak per channel {:?}", frames, start.elapsed().as_secs_f64(), frames as f64 / start.elapsed().as_secs_f64(), chunks, peak);
    println!("between chunks: median {:.2} ms, 99th {:.2} ms, longest {:.2} ms; first sound at {:?} ms", gaps[gaps.len() / 2], gaps[gaps.len() * 99 / 100], gaps[gaps.len() - 1], onset);
    Ok(())
}
