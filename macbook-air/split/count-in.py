"""count-in.py GPUSEARCH_FOLDER: puts the counting of the core's cycles into examples/core.rs and speed.rs of a copy (after count-cycles.diff)"""
import sys
d = sys.argv[1]
def change(path, pairs):
    s = open(path).read()
    for a, b in pairs:
        assert s.count(a) == 1, (a, s.count(a)); s = s.replace(a, b)
    open(path, "w").write(s)
change(d + "/examples/core.rs", [
("struct MadeUp {","struct MadeUp {\n    made: [u64; 2],"),
("use victris_gpusearch::flow::{buckets,","use victris_gpusearch::flow::{work, buckets,"),
("        let t0 = Instant::now();\n        for i in slot * BATCH","        let (t0, c) = (Instant::now(), work());\n        for i in slot * BATCH"),
("        self.took += t0.elapsed().as_secs_f64();\n","        self.took += t0.elapsed().as_secs_f64();\n        let d = work();\n        self.made = [self.made[0] + d[0] - c[0], self.made[1] + d[1] - c[1]];\n"),
("asked: 0, took: 0.0,","asked: 0, took: 0.0, made: [0; 2],"),
("([0.0; 3], 8)","([0.0; 5], 8)"),
("            f.run(lines, None, 2, None).unwrap();\n            let took","            let (c, m) = (work(), f.chip.made);\n            f.run(lines, None, 2, None).unwrap();\n            let (d, e) = (work(), f.chip.made);\n            let [instructions, cycles] = [0, 1].map(|i| ((d[i] - c[i]) - (e[i] - m[i])) as f64 / lines as f64);\n            let took"),
("zip([took, steps, walks])","zip([took, steps, walks, instructions, cycles])"),
("{walks:.2} walks a line; {sum:016x}","{walks:.2} walks a line; {cycles:.0} cycles, {instructions:.0} instructions a line; {sum:016x}"),
])
change(d + "/examples/speed.rs", [
("        let mut spent = [0u64; 2];","        let mut spent = [0u64; 2];\n        let mut least = u32::MAX;"),
("            b0 += f.batches - was.0;","            b0 += f.batches - was.0;\n            least = least.min(lines);"),
("% of the first\", maps[m],","% of the first; the worst move {} new lines and {:.1} ms over time\", maps[m],"),
("as f64 / spent[1] as f64);","as f64 / spent[1] as f64, least, late);"),
])
