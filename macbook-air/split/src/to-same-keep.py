# to-same.py: gpu-new/prof = gpu-new/repo, where every flow_keep is also done the old way on a copy, and both compared to the byte
import subprocess
S='/Users/me/Projects/victris/split/'; C=S+'gpu-new/prof/field-marshal/crates/gpusearch/'
subprocess.run(['rsync','-a','--delete','--exclude','.git','--exclude','target',S+'gpu-new/repo/',S+'gpu-new/prof/'],check=True)
old=subprocess.run(['git','-C',S+'gpu-new/repo','show','author:field-marshal/crates/gpusearch/src/flow.h'],capture_output=True,text=True,check=True).stdout
i=old.index('static bool flow_keep('); j=old.index('// the line that waited for position `id` has its result')
oldf=old[i:j].replace('static bool flow_keep(','static bool keep_old(')
p=C+'src/flow.h'; s=open(p).read()
i=s.index('static bool flow_keep('); j=s.index('// the line that waited for position `id` has its result')
new=s[i:j].replace('static bool flow_keep(','static bool keep_new(')
for a,b in (('{\n','{\n    double keep_at = keep_now();\n'),('    std::vector<uint>& stay = f.stay;\n','    PART(0);\n    std::vector<uint>& stay = f.stay;\n'),('    // are the batches\' lists one behind','    PART(1);\n    // are the batches\' lists one behind'),('    s = 0;\n','    PART(2);\n    s = 0;\n'),('    // what is still wanted\n','    PART(3);\n    // what is still wanted\n'),('    // the table of children, and the one of names\n','    PART(4);\n    // the table of children, and the one of names\n')):
    assert b[0]=='{' or new.count(a)==1,(new.count(a),a); new=new.replace(a,b,1)
j2=new.rindex('    return true;\n'); new=new[:j2]+'    PART(5);\n'+new[j2:]
new='''#include <time.h>
static double keep_t[8];
static double keep_now() { return clock_gettime_nsec_np(CLOCK_THREAD_CPUTIME_ID) * 1e-6; }
#define PART(i) do { double t_ = keep_now(); keep_t[i] += t_ - keep_at; keep_at = t_; } while (0)
'''+new
s=s[:i]+oldf+new+'''#include <stdio.h>
#include <stdlib.h>
#include <time.h>
static bool flow_keep(Flow& f, int x, uint turn, uint most) {
    Flow g = f;
    size_t nodes = f.H.max_nodes, acts = (size_t)f.part * PARTS, table = (size_t)f.buckets * BUCKET;
    std::vector<GNode> n(f.nodes, f.nodes + nodes); std::vector<GPos> p(f.pos, f.pos + nodes); std::vector<GAct> a(f.acts, f.acts + acts); std::vector<FlowKid> t(f.table, f.table + table);
    g.nodes = n.data(); g.pos = p.data(); g.acts = a.data(); g.table = t.data();
    uint was = f.n_nodes;
    static uint turns; static double ms[2];
    auto now = [] { return clock_gettime_nsec_np(CLOCK_THREAD_CPUTIME_ID) * 1e-6; };
    bool r, o, first = turns++ & 1;
    double t0 = now();
    if (first) o = keep_old(g, x, turn, most); else r = keep_new(f, x, turn, most);
    double t1 = now();
    if (first) r = keep_new(f, x, turn, most); else o = keep_old(g, x, turn, most);
    double t2 = now();
    ms[first] += t1 - t0; ms[!first] += t2 - t1;
    #define SAME(what) do { if (!(what)) { fprintf(stderr, "NOT THE SAME: %s\\n", #what); abort(); } } while (0)
    SAME(r == o); SAME(f.n_nodes == g.n_nodes); SAME(f.root == g.root); SAME(f.settled == g.settled); SAME(f.round == g.round);
    if (r) {
    SAME(!memcmp(f.nodes, g.nodes, f.n_nodes * sizeof(GNode))); SAME(!memcmp(f.pos, g.pos, f.n_nodes * sizeof(GPos)));
    if (f.H.join) { SAME(!memcmp(f.names.data(), g.names.data(), f.n_nodes * sizeof(GName))); SAME(!memcmp(f.places.data(), g.places.data(), f.places.size() * sizeof(FlowName))); }
    SAME(!memcmp(f.tops, g.tops, sizeof f.tops)); SAME(f.cuts == g.cuts); SAME(f.kids == g.kids); SAME(f.asks.size() == g.asks.size());
    SAME(!memcmp(f.asks.data(), g.asks.data(), f.asks.size() * sizeof(GAsk)));
    for (uint q = 0; q < PARTS; q++) SAME(!memcmp(f.acts + flow_part(f, q), g.acts + flow_part(f, q), (f.tops[q] - flow_part(f, q)) * sizeof(GAct)));
    SAME(!memcmp(f.acts, g.acts, LIST0 * sizeof(GAct))); SAME(!memcmp(f.table, g.table, (size_t)f.buckets * BUCKET * sizeof(FlowKid)));
    }
    static uint times, stayed, cut; times++; stayed += f.n_nodes; cut += r;
    if (times % 10 == 0) fprintf(stderr, "SAME %u times (%u moved), %u of %u the last time, %u on average; ms: new %.2f, old %.2f\\n", times, cut, f.n_nodes, was, stayed / times, ms[0] / times, ms[1] / times), fprintf(stderr, "   counting %.2f, who stays %.2f, in order and how much %.2f, moving %.2f, asks %.2f, table %.2f\\n", keep_t[0] / times, keep_t[1] / times, keep_t[2] / times, keep_t[3] / times, keep_t[4] / times, keep_t[5] / times);
    return r;
}

'''+s[j:]
open(p,'w').write(s)
