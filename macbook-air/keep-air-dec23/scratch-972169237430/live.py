p = "/Users/me/Projects/victris/accel/batch/play/src/main.rs"; s = open(p).read()
a = "PvConfig { even_root: 0.25, max_nodes: cap, ..PvConfig::default() }"; assert s.count(a) == 1
s = s.replace(a, "PvConfig { even_root: 0.25, max_nodes: cap, corner: [live as u8 * 2; 2], lead_at: (live || led) as u32 * 256, ..PvConfig::default() }")
a = "        let hours: f64 = a[8].parse().unwrap();\n"; assert s.count(a) == 1
s = s.replace(a, a + """        // LIVE=1: with the live bots' shots round corners, off one wall and led (columns, pillars); LEAD=1: the led ones alone (open map)
        let (live, led) = (std::env::var("LIVE").is_ok_and(|v| v == "1"), std::env::var("LEAD").is_ok_and(|v| v == "1"));
        assert!(!live || a[1] != "arena-21", "LIVE is for columns and pillars, LEAD for the open map");
""")
a = """        let live = std::env::var("LIVE").is_ok_and(|v| v == "1");\n"""; assert s.count(a) == 1
s = s.replace(a, a + """        let led = live || std::env::var("LEAD").is_ok_and(|v| v == "1"); // LEAD=1: the led shots alone (open map)\n""")
a = "PvConfig { max_nodes: 6000.max(6 * lines as usize), corner: [live as u8 * 2; 2], lead_at: live as u32 * 256, ..PvConfig::default() }"; assert s.count(a) == 1
s = s.replace(a, a.replace("lead_at: live as u32", "lead_at: led as u32"))
open(p, "w").write(s)
