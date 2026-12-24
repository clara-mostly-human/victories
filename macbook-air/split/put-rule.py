import sys,os
os.chdir(sys.argv[1])
def sub(p,*ab):
    s=open(p).read()
    for a,b in ab:
        assert s.count(a)==1,(p,a,s.count(a)); s=s.replace(a,b)
    open(p,'w').write(s)
sub('src/wave.h',
 ('    if (t.N->may != 0) {\n        uint a = aadd(&t.N->away, 1);','''    // which boards go: all, as they come (0); only those of positions that a line came to by itself, for where several come more come soon
    // (1); the last ones of the wave, since the first are those of the levels next to the root (2); both (3)
    uint left = 2 * t.N->leaves - v, rule = t.C->rule;
    if (t.N->may != 0 && ((rule & 1) == 0 || t.lines[t.leaf[k]].len != 0) && ((rule & 2) == 0 || left <= t.N->may + t.N->may / 2)) {
        uint a = aadd(&t.N->away, 1);'''),
 ('    float odds[TURNS_MAX + 1];','    uint rule;                    // which boards may go to the Neural Engine (`wave_read`)\n    float odds[TURNS_MAX + 1];'))
sub('src/wave.rs',('pub other: u32, pub odds','pub other: u32, pub rule: u32, pub odds'),('other: self.other, odds','other: self.other, rule: self.rule, odds'),
 ('    pub other: u32,\n','    pub other: u32,\n    /// which boards may go to the Neural Engine (`wave_read` in wave.h)\n    pub rule: u32,\n'),
 ('other: 1, nodes','other: 1, rule: std::env::var("GPUSEARCH_RULE").ok().and_then(|v| v.parse().ok()).unwrap_or(0), nodes'))
