import sys,os
os.chdir(sys.argv[1])
def sub(p,*ab):
    s=open(p).read()
    for a,b in ab:
        assert s.count(a)==1,(p,a,s.count(a)); s=s.replace(a,b)
    open(p,'w').write(s)
sub('src/wave.h',
 ('    uint away, may, gone;                // boards','    uint quiet;                          // boards of positions after one with more lines than this stay here\n    uint away, may, gone;                // boards'),
 ('    N.may = min(t.A->away, (uint)PLACES_MOST) * PLACE_VIEWS;\n','    N.may = min(t.A->away, (uint)PLACES_MOST) * PLACE_VIEWS;\n    N.quiet = t.C->quiet == 0 ? NONE : max(n / t.C->quiet, 1u);\n'),
 ('    if (t.N->may != 0) {\n        uint a = aadd(&t.N->away, 1);','    // (lines find no room at a position while its boards are away, so only those go that nobody is likely to come back to soon)\n    if (t.N->may != 0 && t.nodes[t.lines[t.leaf[k]].node].n <= t.N->quiet) {\n        uint a = aadd(&t.N->away, 1);'),
 ('at most 1 + grow * lines-so-far\n    float odds','at most 1 + grow * lines-so-far\n    uint quiet;                   // `WCount::quiet` is the root\'s lines / `quiet`; 0: every board may go to the Neural Engine\n    float odds'))
sub('src/wave.rs',('pub round: u32, pub grow: f32, pub odds','pub round: u32, pub grow: f32, pub quiet: u32, pub odds'),('round: 1, grow: self.grow, odds','round: 1, grow: self.grow, quiet: self.quiet, odds'),
 ('    pub seq: u32,\n','    pub seq: u32,\n    /// with the Neural Engine: only boards of positions after one with at most 1 / `quiet` of the root\'s lines go there; 0: any\n    pub quiet: u32,\n'),
 ('pair_n: 64, seq: 4, nodes','pair_n: 64, seq: 4, quiet: std::env::var("GPUSEARCH_QUIET").ok().and_then(|v| v.parse().ok()).unwrap_or(0), nodes'),
 ('pub growing: u32, pub away: u32','pub growing: u32, pub quiet: u32, pub away: u32'))
s=open('tests/ocean.rs').read(); a="            assert!(l == 60_000, \"{map} {t}: {l} lines\");\n            w.adds_up().unwrap();"; assert s.count(a)==1
s=s.replace(a,"            assert!(l == 60_000, \"{map} {t}: {l} lines\");\n            assert!(w.quiet());\n            w.adds_up().unwrap();")
b="Some(20_000));\n            w.adds_up().unwrap();"; assert s.count(b)==1,s.count(b)
s=s.replace(b,"Some(20_000));\n            assert!(w.quiet());\n            w.adds_up().unwrap();"); open('tests/ocean.rs','w').write(s)
