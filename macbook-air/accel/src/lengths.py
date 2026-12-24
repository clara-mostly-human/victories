"""lengths.py FILE.az...: games in each lesson file, how long they are, who won"""
import sys, struct
def q(v, p): return sorted(v)[min(len(v) - 1, int(p * len(v)))]
for f in sys.argv[1:]:
    b = open(f, "rb").read(); at = 0; n = []; z = []; ids = []
    while (at := b.find(b"AZG2", at)) >= 0:
        s, r, k = struct.unpack_from("<QbI", b, at + 4)
        if k < 5000: n.append(k); z.append(r); ids.append(s)
        at += 4
    print(f"{f.split('/')[-2]+'/'+f.split('/')[-1]:28} {len(n):4} games, turns mean {sum(n)/len(n):6.1f}, quarter {q(n,.25)}, half {q(n,.5)}, three quarters {q(n,.75)}, longest {max(n)}; drawn {100*z.count(0)/len(z):.1f}%")
