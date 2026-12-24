# keep-cost.py FOLDER: gs_flow_keep of that clone counts the core's own cycles and time for each move of the store
import sys
p='/Users/me/Projects/victris/split/gpu-new/'+sys.argv[1]+'/field-marshal/crates/gpusearch/src/cpu.cpp'
s=open(p).read()
a='''    if (!flow_keep(*f, x, turn, most)) return false;
    for (uint p = 0; p < PARTS; p++) ends[p] = f->tops[p];
'''
assert s.count(a)==1
s=s.replace(a,'''    uint64_t c0[2], c1[2]; uint was = f->n_nodes;
    thread_selfcounts(1, c0, 16); double t0 = clock_gettime_nsec_np(CLOCK_THREAD_CPUTIME_ID) * 1e-6, w0 = clock_gettime_nsec_np(CLOCK_UPTIME_RAW) * 1e-6;
    bool good = flow_keep(*f, x, turn, most);
    double t1 = clock_gettime_nsec_np(CLOCK_THREAD_CPUTIME_ID) * 1e-6, w1 = clock_gettime_nsec_np(CLOCK_UPTIME_RAW) * 1e-6; thread_selfcounts(1, c1, 16);
    fprintf(stderr, "KEEP join %u of %u stay %u: %.2f Mcycles, %.2f ms of the core, %.2f ms in all, %.2f GHz\\n", f->H.join, was, f->n_nodes, (c1[1] - c0[1]) * 1e-6, t1 - t0, w1 - w0, (c1[1] - c0[1]) * 1e-6 / (t1 - t0));
    if (!good) return false;
    for (uint p = 0; p < PARTS; p++) ends[p] = f->tops[p];
''')
s='#include <stdio.h>\n#include <time.h>\n#include <stdint.h>\nextern "C" int thread_selfcounts(uint32_t, void*, size_t);\n'+s
open(p,'w').write(s)
