p = "/Users/me/Projects/victris/accel/netbench/src/own.rs"; s = open(p).read()
a = "    for i in 0..NP { v.pads[i] = Pad { available: b.pads[i] == 0, respawn_tick: s.tick + b.pads[i] }; }\n"; assert s.count(a) == 1
s = s.replace(a, "    // (LEAK=1, to see that `check` finds a leak: the true pads)\n    static LEAK: std::sync::OnceLock<bool> = std::sync::OnceLock::new();\n    if !*LEAK.get_or_init(|| std::env::var(\"LEAK\").is_ok()) { for i in 0..NP { v.pads[i] = Pad { available: b.pads[i] == 0, respawn_tick: s.tick + b.pads[i] }; } }\n")
open(p, "w").write(s)
