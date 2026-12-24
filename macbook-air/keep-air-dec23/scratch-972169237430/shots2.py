p = "/Users/me/Projects/victris/accel/netbench/src/main.rs"; s = open(p).read()
a = "                        fresh[1] += 1; fresh[0] += b4.s.projectiles().iter().any(|k| k.owner == p.owner && k.origin == p.origin && k.target == p.target) as usize; } } }\n"; assert s.count(a) == 1
s = s.replace(a, """                        let knew = b4.s.projectiles().iter().any(|k| k.owner == p.owner && k.origin == p.origin && k.target == p.target);
                        fresh[1] += 1; fresh[0] += knew as usize;
                        if !knew {
                            let was = by.get(&(r.tick - 1, 1 - r.me)).unwrap();
                            let (from, foe) = (b4.s.fighters[x].pos, was.s.fighters[y].pos);
                            how[(can_see(&e.rules, &e.map, me.pos, p.origin) || can_see(&e.rules, &e.map, from, p.origin)) as usize | ((can_see(&e.rules, &e.map, from, foe) || sees) as usize) << 1 | (o.s.projectiles().iter().any(|k| k.owner == p.owner && k.pos == p.pos && k.target == p.target) as usize) << 2] += 1;
                        }
                    } } }
""")
s = s.replace("mut ghost, mut fresh) = (", "mut ghost, mut fresh, mut how) = (").replace("0usize, 0usize, [0usize; 2]);\n            let mut ts", "0usize, 0usize, [0usize; 2], [0usize; 8]);\n            let mut ts")
s = s.replace("already knew a tick earlier: {} of {}\", pc(fresh), fresh[1]);", "already knew a tick earlier: {} of {}; the rest by 1 = fired from a tile in sight + 2 = the shooter in sight at the time or now + 4 = the shot is really there: {how:?}\", pc(fresh), fresh[1]);")
open(p, "w").write(s)
