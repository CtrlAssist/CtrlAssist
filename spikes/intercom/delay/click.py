"""Throwaway: writes click.wav, a stereo file of silence with one short click a second in."""
import struct, wave
rate = 48000
frames = [0] * (rate * 3)
for i in range(48):  # 1 ms of a 4 kHz burst
    frames[rate + i] = int(24000 * (1 if (i // 6) % 2 == 0 else -1))
with wave.open("click.wav", "wb") as w:
    w.setnchannels(2); w.setsampwidth(2); w.setframerate(rate)
    w.writeframes(b"".join(struct.pack("<hh", s, s) for s in frames))
