"""Throwaway: writes mics.txt, tries for tries.py with the headset's microphone in its earcups.

`84` in an ear with `40` or `42` in the nineteenth place was heard on 2026-12-22 to give a
voice and what is played together, metallic. This asks the same of each other source that
carries a microphone: it in the fifth place, the seventh silent (`88`), and each of the four
sources that carry what is played in each other place, a try's whole route in one command."""
MICS = "80 82 20 22 24 26 90 92 94 96".split()
PLAYED = "04 06 40 42".split()
count = 0
with open("mics.txt", "w") as f:
    for mic in MICS:
        f.write(f"# seventh 88 and fifth {mic} with each played source in each other place, as one command\n")
        for place in range(20):
            if place in (4, 6):
                continue
            for value in PLAYED:
                body = ["00"] * 20
                body[4], body[6], body[place] = mic, "88", value
                while body[-1] == "00":
                    body.pop()
                f.write(f"one command: seventh 88, fifth {mic}, place {place} value {value}\t{','.join(body)}\n"); count += 1
print(count, "tries")
