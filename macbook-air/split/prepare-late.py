# prepare-late.py COPY: late.rs with counts of empty and early moves, and slow clearings on purpose (STALL ms: the third one, STALL_AT count|move)
import sys, re
d = sys.argv[1] + '/field-marshal/crates/gpusearch/'
s = open('/private/tmp/claude-502/s/540789133633/scratchpad/at-39a6/field-marshal/crates/gpusearch/examples/late.rs').read()
def put(s, a, b):
    assert s.count(a) == 1, a
    return s.replace(a, b)
if 'pub together' not in open(d + 'src/flow.rs').read():
    s = put(s, ' together: 8,', '')
s = put(s, "        overs.push(over);\n", "        overs.push(over);\n        empty += (this == 0) as u32;\n        early += (over < -20.0) as u32;\n")
s = put(s, "(mut batches, mut this) = (0, 0);", "(mut batches, mut this, mut empty, mut early) = (0, 0, 0, 0);")
s = put(s, "planted late {late_plants}; ", "planted late {late_plants}; empty {empty}, more than 20 ms early {early}; ")
open(d + 'examples/late.rs', 'w').write(s)
p = d + 'src/flow.rs'; s = open(p).read()
a = re.search(r"        let took = t0\.elapsed\(\)\.as_secs_f64\(\);\n        self\.tidy", s)
assert a
s = s[:a.start()] + """        // (for a test: the third time takes STALL ms, as if another program had had the core)
        static TIMES: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        if TIMES.fetch_add(1, Relaxed) == 2 && std::env::var("STALL_AT").map_or(true, |v| v == "move") {
            if let Some(ms) = std::env::var("STALL").ok().and_then(|v| v.parse().ok()) {
                std::thread::sleep(Duration::from_millis(ms));
            }
        }
""" + s[a.start():]
open(p, 'w').write(s)
p = d + 'src/flow.h'; s = open(p).read()
a = "    if (std::chrono::duration<double>(std::chrono::steady_clock::now() - begun).count() > seconds) {\n"
if a in s:
    s = put(s, a, """    static int times = 0;
    if (times++ == 2 && getenv("STALL") && getenv("STALL_AT") && !strcmp(getenv("STALL_AT"), "count")) std::this_thread::sleep_for(std::chrono::milliseconds(atoi(getenv("STALL"))));
""" + a)
    open(p, 'w').write(s)
    p = d + 'src/cpu.cpp'; s = open(p).read()
    open(p, 'w').write('#include <chrono>\n#include <cstdlib>\n#include <cstring>\n#include <thread>\n' + s)
