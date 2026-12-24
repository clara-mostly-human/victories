p = "/Users/me/Projects/victris/accel/netbench/src/main.rs"; s = open(p).read()
a = """                        let mut legal = [0u8; CLASSES];
                        turns(&e, &r.s, f, &mut ts);
"""
assert s.count(a) == 1, s.count(a)
s = s.replace(a, """                        let mut legal = [0u8; CLASSES];
                        turns_full(&e, &r.s, f, &[None; 3], corner, &mut ts);
""")
a = """            let games = std::sync::Mutex::new(String::new());
"""
assert s.count(a) == 1, s.count(a)
s = s.replace(a, """            // CORNER=2: lessons played with the live shots (LIVE=1): shots past a corner and off one wall were on offer to their search, so they are listed
            // here too; one that got no visits stands at zero (without this the net is never taught to leave it)
            let corner = env("CORNER").map_or(0, |v| v as u8);
""" + a)
open(p, "w").write(s)
