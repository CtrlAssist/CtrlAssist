"""Throwaway: writes overnight.txt, the tries for tries.py: the 24 sources alone in each of the
twenty places; then the sidetone set (80 in the fifth place) and each source in each other
place; then every other value alone in each place."""
SOURCES = "02 04 06 08 20 22 24 26 40 42 44 46 48 4a 80 82 84 86 88 8a 90 92 94 96".split()
at = lambda place, value: ",".join(["00"] * place + [value])
count = 0
with open("overnight.txt", "w") as f:
    f.write("# the 24 sources alone in each place\n")
    for place in range(20):
        for value in SOURCES:
            f.write(f"place {place} value {value}\t{at(place, value)}\n"); count += 1
    f.write("# the sidetone set (80 in the fifth place), then each source in each other place\n")
    for place in range(20):
        if place == 4:
            continue
        for value in SOURCES:
            f.write(f"fifth 80 then place {place} value {value}\t{at(4, '80')};{at(place, value)}\n"); count += 1
    f.write("# every other value alone in each place\n")
    for place in range(20):
        for number in range(1, 256):
            value = f"{number:02x}"
            if value not in SOURCES:
                f.write(f"place {place} value {value}\t{at(place, value)}\n"); count += 1
print(count, "tries; about", round(count * 5.5 / 3600, 1), "hours at 5.5 s each")
