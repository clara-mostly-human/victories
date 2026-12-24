# put-tries.py CRATE: `WaveHow::other` gets more bits, for tries only: 4: in the all-at-once way a line that finds no room is dropped, not given to
# another turn of fighter 1; 8: the averages count the wave's own lines (see below)
import sys, re
d = sys.argv[1]
p = d + '/src/wave.h'
s = open(p).read()
def once(a, b):
    global s
    assert s.count(a) == 1, (s.count(a), a)
    s = s.replace(a, b)
once("if (t.C->other != 0) {", "if ((t.C->other & 3) != 0) {")
once("if (t.C->other == 1) full", "if ((t.C->other & 3) == 1) full")
once("            if (lost != 0) {\n                // some have no room", "            if (lost != 0 && (t.C->other & 4) != 0) {\n                EACH for (uint s = 0; s < R; s++) many[s] = select(many[s], p[s].room, many[s] > p[s].room);\n                ONE_LANE aadd(&t.N->capped, lost);\n            } else if (lost != 0) {\n                // some have no room")
open(p, 'w').write(s)
p = d + '/examples/bias.rs'
s = open(p).read()
once("""        let (times, width) = way[1..].split_once(':').map_or((way[1..].parse::<u32>().unwrap(), 8192), |(t, w)| (t.parse().unwrap(), w.parse().unwrap()));
""", """        let set: Vec<u32> = way[1..].split(':').map(|v| v.parse().unwrap()).collect();
        let (times, width, other) = (set[0], *set.get(1).unwrap_or(&8192), *set.get(2).unwrap_or(&1));
""")
once("WaveHow { width, ..", "WaveHow { width, other, ..")
once("println!(\"SUM {w:8}", "println!(\"SUM {w:12}")
open(p, 'w').write(s)
