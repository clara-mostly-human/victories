# counts.py FILE: by side, from netmatch's lines: games with a stay of 100 ticks or more on one tile, power-ups and health taken and hp lost to the zone a game
import re, sys
n = 0; t = [[0] * 5 for _ in range(2)]
for l in open(sys.argv[1]):
    m = re.search(r'still (\d+),(\d+) power (\d+),(\d+) health (\d+),(\d+) zone (\d+),(\d+)', l)
    if not l.startswith('GAME') or not m: continue
    n += 1; v = list(map(int, m.groups())); seat = int(l.split()[2])
    for side in (0, 1):
        i = side ^ seat; still, power, health, zone = v[i], v[2 + i], v[4 + i], v[6 + i]
        for k, x in enumerate((still >= 100, still, power, health, zone)): t[side][k] += x
for side in (0, 1):
    a, b, c, d, z = (x / max(n, 1) for x in t[side])
    print('%s, %d games: %.0f%% with 100+ ticks on one tile (longest stay %.0f on average), %.2f power-ups, %.2f health and %.1f hp to the zone a game' % ('AB'[side], n, 100 * a, b, c, d, z))
