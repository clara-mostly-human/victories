import sys,os
os.chdir(sys.argv[1])
def sub(p,*ab):
    s=open(p).read()
    for a,b in ab:
        assert s.count(a)==1,(p,a,s.count(a)); s=s.replace(a,b)
    open(p,'w').write(s)
sub('src/wave.h',
('    uint quiet;                   // `WCount::quiet`','    uint other;                   // a line that finds no room takes the next best turn of one fighter: 0 never, 1 where a board is away, 2 always\n    uint quiet;                   // `WCount::quiet`'),
('            uint to[2];\n            EACH for (uint x = 0; x < 2; x++) {\n                float top = -1e30f;\n                vf u[R];\n                EACH for (uint r = 0; r < R; r++) {\n                    uint a = 2 * r + x;\n                    vf lines = to_f(had[a]);\n                    u[r] = select(select(vf(un[x]), w[a] / lines, had[a] > vu(0u)) + vf(c_root) * prior[a] / (vf(1.0f) + lines), vf(-1e30f), prior[a] < vf(0.0f));\n                    top = max(top, simd_max(u[r]));\n                }\n                to[x] = NONE;\n                EACH for (uint r = 0; r < R; r++) to[x] = min(to[x], simd_min(select(vu(NONE), me + vu(32 * r), u[r] == vf(top))));\n            }\n',
'''            uint to[2];
            float best[2];
            vf u[2 * R];
            EACH for (uint x = 0; x < 2; x++) {
                float top = -1e30f;
                EACH for (uint r = 0; r < R; r++) {
                    uint a = 2 * r + x;
                    vf lines = to_f(had[a]);
                    u[a] = select(select(vf(un[x]), w[a] / lines, had[a] > vu(0u)) + vf(c_root) * prior[a] / (vf(1.0f) + lines), vf(-1e30f), prior[a] < vf(0.0f));
                    top = max(top, simd_max(u[a]));
                }
                best[x] = top;
                to[x] = NONE;
                EACH for (uint r = 0; r < R; r++) to[x] = min(to[x], simd_min(select(vu(NONE), me + vu(32 * r), u[2 * r + x] == vf(top))));
            }
'''),
('''            many = select(many, many + vu(1u), same);
            vb mine = me == vu(k);
''','''            vb mine = me == vu(k);
            if (t.C->other != 0) {
                // (what is found of a new pair is found again below, but for the few that have no room)
                if (!again) look_up(t, node, vu(to[0]), vu(to[1]), mine, p);
                vb full = again ? same && many >= p.room : mine && p.room == vu(0u);
                if (t.C->other == 1) full = full && p.room == vu(0u);
                if (lanes_any(full)) {
                    // the next best turn of the fighter who loses less by it
                    uint next[2];
                    float less[2];
                    EACH for (uint x = 0; x < 2; x++) {
                        float top = -1e30f;
                        EACH for (uint r = 0; r < R; r++) {
                            uint a = 2 * r + x;
                            u[a] = select(u[a], vf(-1e30f), me + vu(32 * r) == vu(to[x]));
                            top = max(top, simd_max(u[a]));
                        }
                        less[x] = best[x] - top;
                        next[x] = NONE;
                        EACH for (uint r = 0; r < R; r++) next[x] = min(next[x], simd_min(select(vu(NONE), me + vu(32 * r), u[2 * r + x] == vf(top))));
                    }
                    uint x = less[0] <= less[1] ? 0 : 1;
                    if (less[x] < 1e20f) {
                        to[x] = next[x];
                        same = i == vu(to[0]) && j == vu(to[1]) && many > vu(0u);
                        again = lanes_any(same);
                    }
                }
            }
            many = select(many, many + vu(1u), same);
'''))
sub('src/wave.rs',('pub grow: f32, pub quiet: u32, pub odds','pub grow: f32, pub other: u32, pub quiet: u32, pub odds'),('grow: self.grow, quiet: self.quiet, odds','grow: self.grow, other: self.other, quiet: self.quiet, odds'),
 ('    pub seq: u32,\n','    pub seq: u32,\n    /// a line that finds no room at a position with few lines takes the next best turn of one fighter: 0 never, 1 where a board\n    /// is with the Neural Engine, 2 always\n    pub other: u32,\n'),
 ('seq: 4, quiet: ','seq: 4, other: std::env::var("GPUSEARCH_OTHER").ok().and_then(|v| v.parse().ok()).unwrap_or(1), quiet: '))
