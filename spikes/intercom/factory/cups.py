"""Throwaway: writes cups.txt, tries for tries.py with the headset's microphone in its earcups,
looking for an ear given both its microphone and what is played.

One ear is made silent first (`88` in its place, which gives nothing), so a click heard at
all is in the other ear, and a click heard again some 13 ms on has the microphone there too.
First every value that isn't one of the 24 sources, alone in the other ear's place; then,
with a microphone in the fifth place (`84`, then `86`), each source in each other place, the
whole of a try's route in one command."""
SOURCES = "02 04 06 08 20 22 24 26 40 42 44 46 48 4a 80 82 84 86 88 8a 90 92 94 96".split()
at = lambda place, value: ",".join(["00"] * place + [value])
count = 0
with open("cups.txt", "w") as f:
    for name, quiet, ear in (("seventh 88 then fifth", 6, 4), ("fifth 88 then seventh", 4, 6)):
        f.write(f"# {name}: every value that isn't a source\n")
        for number in range(1, 256):
            value = f"{number:02x}"
            if value not in SOURCES:
                f.write(f"{name} value {value}\t{at(quiet, '88')};{at(ear, value)}\n"); count += 1
    # One command a try: three sent one after another lost one of them in 7 tries of 20,
    # at random, and the pad's status report says nothing of a path, so there is no state to wait on.
    for mic in ("84", "86"):
        f.write(f"# seventh 88 and fifth {mic} with each source in each other place, as one command\n")
        for place in range(20):
            if place in (4, 6):
                continue
            for value in SOURCES:
                body = ["00"] * 20
                body[4], body[6], body[place] = mic, "88", value
                while body[-1] == "00":
                    body.pop()
                f.write(f"one command: seventh 88, fifth {mic}, place {place} value {value}\t{','.join(body)}\n"); count += 1
print(count, "tries")
