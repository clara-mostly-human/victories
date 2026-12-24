p = "/Users/me/Projects/victris/accel/netbench/src/main.rs"; s = open(p).read()
a = "                    // a shot of the other's believed that the other has not fired\n"; assert s.count(a) == 1
s = s.replace(a, """                    // a shot out of sight that is known must have been known the tick before or have been in sight then: else it was copied from the truth
                    if r.tick > 0 { if let Some(b4) = by.get(&(r.tick - 1, r.me)) { for p in r.s.projectiles().iter().filter(|p| p.owner as usize == y && !can_see(&e.rules, &e.map, me.pos, p.pos)) {
                        fresh[1] += 1; fresh[0] += b4.s.projectiles().iter().any(|k| k.owner == p.owner && k.origin == p.origin && k.target == p.target) as usize; } } }
""" + a)
s = s.replace("own, mut off, mut sight, mut single, mut ghost) = (", "own, mut off, mut sight, mut single, mut ghost, mut fresh) = (").replace("[0usize; 2], [0usize; 2], [0usize; 2], 0usize, 0usize);\n            let mut ts", "[0usize; 2], [0usize; 2], [0usize; 2], 0usize, 0usize, [0usize; 2]);\n            let mut ts")
b = '            println!("pads as the opponent sees them'; assert s.count(b) == 1
s = s.replace(b, '            println!("shots believed out of sight that the side already knew a tick earlier: {} of {}", pc(fresh), fresh[1]);\n' + b)
open(p, "w").write(s)
