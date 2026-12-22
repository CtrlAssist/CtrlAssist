"""Throwaway: the pad's own delay, with PipeWire out of the way.

Opens the card's capture and playback directly, copies each period captured
to the front pair at once, adds one click a second in, and saves what was
captured. The click is heard by the microphone, and again each time it has
gone round: the gap is the card's and the pad's delay plus a few periods.
Args: the card's number, the period in frames, the gain round the loop."""
import struct, sys, wave
import alsaaudio
card, period, gain = int(sys.argv[1]), int(sys.argv[2]), float(sys.argv[3])
rate = 48000
cap = alsaaudio.PCM(alsaaudio.PCM_CAPTURE, device=f"hw:{card},0", channels=2, rate=rate, format=alsaaudio.PCM_FORMAT_S16_LE, periodsize=period, periods=4)
play = alsaaudio.PCM(alsaaudio.PCM_PLAYBACK, device=f"hw:{card},0", channels=4, rate=rate, format=alsaaudio.PCM_FORMAT_S16_LE, periodsize=period, periods=4)
print("capture", cap.info().get("period_size"), cap.info().get("buffer_size"), "playback", play.info().get("period_size"), play.info().get("buffer_size"))
silence = struct.pack("<4h", 0, 0, 0, 0) * period
play.write(silence)
saved, done, clicked = [], 0, False
while done < rate * 3:
    n, data = cap.read()
    if n <= 0:
        continue
    saved.append(data)
    mono = struct.unpack("<%dh" % (n * 2), data)[0::2]
    out = [max(-32768, min(32767, int(s * gain))) for s in mono]
    if not clicked and done >= rate:
        for i in range(min(48, n)):
            out[i] = 24000 if (i // 6) % 2 == 0 else -24000
        clicked = True
    play.write(b"".join(struct.pack("<4h", s, s, 0, 0) for s in out))
    done += n
with wave.open(f"alsa-{period}.wav", "wb") as w:
    w.setnchannels(2); w.setsampwidth(2); w.setframerate(rate)
    w.writeframes(b"".join(saved))
