# margin.py LIST.txt: W-L-D and hp margin (A's hp at the end minus B's, a game) with its standard error, from azstyle --per-game
import sys, subprocess, re, statistics as st
out = subprocess.run(['/Volumes/Projects/victris/data/az/scratch-size/azstyle', '--list', sys.argv[1], '--who', 'A', '--map', 'arena-21', '--per-game'], capture_output=True, text=True).stdout
m = []; w = l = d = 0
for line in out.splitlines():
    g = re.match(r'game arena-21 A v B (\w) .* hp (\d+)-(\d+) ', line)
    if not g: continue
    r = g.group(1); w += r == 'W'; l += r == 'L'; d += r not in 'WL'
    m.append(int(g.group(2)) - int(g.group(3)))
n = len(m); print(f"{w}-{l}-{d} of {n} = {100*(w+d/2)/n:.1f}%; hp margin {st.mean(m):+.1f} +- {st.stdev(m)/n**0.5:.1f} (standard error) a game")
