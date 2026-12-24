# bias-table.py FILE [REF]: per way, over the positions that are there: distance of its value from the judge's and from REF's (f3), how much the two
# seats differ, lines elsewhere, choice worse
import sys, re, math
f = sys.argv[1]; ref = sys.argv[2] if len(sys.argv) > 2 else 'f3'
rows = []
for l in open(f):
    m = re.match(r'(\d+) tick \d+ judge (\S+);', l)
    if not m: continue
    r = {}
    for w, a, b, o0, o1, m0, m1, g0, g1, g2, g3 in re.findall(r' (\S+) (-?\d\.\d+) (-?\d\.\d+) off (\S+) (\S+) worse (\S+) (-?[\d.]+)(?: gives (\S+) (\S+) (\S+) (\S+))?;', l):
        r[w] = tuple(map(float, (a, b, o0, o1, m0, m1, g0 or 0, g1 or 0, g2 or 0, g3 or 0)))
    rows.append((float(m.group(2)), r))
print(len(rows), 'positions')
def ms(v):
    n = len(v); m = sum(v) / n
    return '%+.4f +- %.4f' % (m, 1.96 * math.sqrt(sum((x - m) ** 2 for x in v) / max(n - 1, 1) / n))
for w in rows[0][1]:
    j = [abs((r[w][0] + r[w][1]) / 2 - v) for v, r in rows]
    f3 = [abs((r[w][0] + r[w][1]) / 2 - (r[ref][0] + r[ref][1]) / 2) for v, r in rows if ref in r]
    lean = [(r[w][0] - r[w][1]) / 2 for v, r in rows]
    off = [(r[w][2] + r[w][3]) / 2 for v, r in rows]
    give = [x for v, r in rows for x in r[w][6:10]]
    worse = [(r[w][4] + r[w][5]) / 2 for v, r in rows]
    print('%-22s value off the judge %s | off %s %s | lean %s | apart %.4f | elsewhere %s | worse %s | gives up %.4f, over 0.02: %d of %d, most %.3f' % (w, ms(j)[1:], ref, ms(f3)[1:] if f3 else '-', ms(lean), sum(abs(x) for x in lean) * 2 / len(lean), ms(off)[1:], ms(worse)[1:], sum(give) / len(give), sum(x > 0.02 for x in give), len(give), max(give)))
