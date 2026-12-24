# to-keep.py: the copy for measuring (gpu-new/prof) from gpu-new/repo, with the parts of flow_keep timed
import subprocess
S='/Users/me/Projects/victris/split/'; C=S+'gpu-new/prof/field-marshal/crates/gpusearch/'
subprocess.run(['rsync','-a','--delete','--exclude','.git','--exclude','target',S+'gpu-new/repo/',S+'gpu-new/prof/'],check=True)
p=C+'src/flow.h'; s=open(p).read()
def r(a,b,n=1):
    global s
    assert s.count(a)==n,(s.count(a),a); s=s.replace(a,b)
r('static bool flow_keep(Flow& f, int x, uint turn, uint most) {\n','''#include <time.h>
#include <stdio.h>
static double keep_t[8]; static uint64_t keep_n[5];
static double keep_now() { return clock_gettime_nsec_np(CLOCK_UPTIME_RAW) * 1e-6; }
#define PART(i) do { double t_ = keep_now(); keep_t[i] += t_ - keep_at; keep_at = t_; } while (0)
static bool flow_keep(Flow& f, int x, uint turn, uint most) {
    double keep_at = keep_now();
''')
r('    // are the batches\' lists one behind the other in their parts?\n','    PART(0);\n    // are the batches\' lists one behind the other in their parts?\n')
r('    auto room = [](const GNode& d, uint x)','    PART(1);\n    auto room = [](const GNode& d, uint x)')
r('        // Straight to their new place, unless','        PART(2);\n        // Straight to their new place, unless')
r('            if (held[p] > 0 && out[p] != f.acts + start[p]) memcpy((void*)(f.acts + start[p]), (const void*)out[p], held[p] * sizeof(GAct));\n    }\n','            if (held[p] > 0 && out[p] != f.acts + start[p]) memcpy((void*)(f.acts + start[p]), (const void*)out[p], held[p] * sizeof(GAct)), keep_n[3] += held[p];\n        PART(3);\n        for (uint p = 0; p < PARTS; p++) keep_n[2] += held[p];\n    }\n')
r('    // the table of children\n    flow_forget(f);\n','    PART(4);\n    // the table of children\n    flow_forget(f);\n')
i=s.index('// the answers of a batch: `asks` as they were handed over'); j=s.rindex('    return true;\n',0,i)
s=s[:j]+'''    PART(5);
    keep_n[0]++; keep_n[1] += m; keep_n[4] += n;
    if (keep_n[0] % 5 == 0) {
        double k = keep_n[0];
        fprintf(stderr, "KEEP %.0f times: %.0f of %.0f positions stay (%zu bytes each), %.0f turns of lists, %.0f of them by way of a second place; ms: who stays %.2f, lists in order? %.2f, how much %.2f, moving %.2f, asks %.2f, table %.2f\\n", k, keep_n[1] / k, keep_n[4] / k, sizeof(GPos), keep_n[2] / k, keep_n[3] / k, keep_t[0] / k, keep_t[1] / k, keep_t[2] / k, keep_t[3] / k, keep_t[4] / k, keep_t[5] / k);
    }
'''+s[j:]
open(p,'w').write(s)
