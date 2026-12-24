p = "/Users/me/Projects/victris/accel/netbench/src/main.rs"; s = open(p).read()
a = "                            how[(can_see("; assert s.count(a) == 1
s = s.replace(a, """                            if std::env::var("SHOW").is_ok() && !(can_see(&e.rules, &e.map, me.pos, p.origin) || can_see(&e.rules, &e.map, from, p.origin)) && !sees && !can_see(&e.rules, &e.map, from, foe) {
                                let f = |v: &State, w: usize| v.projectiles().iter().filter(|k| k.owner as usize == w).map(|k| format!("[from {:?} to {:?} at {:?} exact {:?} gone {} of {} bounces {}]", k.origin, k.target, k.pos, k.exact_pos, k.traveled, k.max_travel, k.bounces_left)).collect::<Vec<_>>().join(" ");
                                println!("game {} tick {} side {x}: me {from:?} -> {:?}, shooter {foe:?} -> {:?}, last seen {:?}\\n   believed before {}\\n   believed now    {}\\n   true before     {}\\n   true now        {}\\n   shot in sight now {} before {}", q.id, r.tick, me.pos, tr.pos, r.last_seen, f(&b4.s, y), f(&r.s, y), f(&was.s, y), f(&o.s, y), can_see(&e.rules, &e.map, me.pos, p.pos), was.s.projectiles().iter().any(|k| k.owner == p.owner && k.id == p.id && can_see(&e.rules, &e.map, from, k.pos)));
                            }
""" + a)
open(p, "w").write(s)
