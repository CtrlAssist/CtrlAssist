"""Throwaway: search.py's results for the places given, grouped by what was heard."""
import collections, re, sys
rows = [l.rstrip("\n").split("\t") for l in open(sys.argv[1]) if not l.startswith("#")]
def sig(t):
    m = re.match(r"left (\w+) (\d+)(?: again (\[[^\]]*\]))? \| right (\w+) (\d+)(?: again (\[[^\]]*\]))? \| right after left (\S+)", t)
    lk, lp, la, rk, rp, ra, lag = m.groups()
    level = lambda p: round(int(p) / 200) * 200 if int(p) > 300 else int(p) // 10 * 10
    first = lambda a: (" again +" + a.strip("[]").split(",")[0] + " ms") if a else ""
    return f"{lk} ~{level(lp)}{first(la)} / {rk} ~{level(rp)}{first(ra)} / lag {lag}"
for place in sys.argv[2:]:
    groups = collections.OrderedDict()
    for p, v, k, t in rows:
        if p == place:
            groups.setdefault(sig(t), []).append(v.removeprefix("0x"))
    print("== place", place)
    for s, vs in sorted(groups.items(), key=lambda kv: -len(kv[1])):
        more = " ..." if len(vs) > 30 else ""
        print(f"  {len(vs):3d}: {s}: {' '.join(vs[:30])}{more}")
