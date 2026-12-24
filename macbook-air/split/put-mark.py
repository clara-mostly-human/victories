import sys,os
os.chdir(sys.argv[1])
def sub(p,*ab):
    s=open(p).read()
    for a,b in ab:
        assert s.count(a)==1,(p,a,s.count(a)); s=s.replace(a,b)
    open(p,'w').write(s)
sub('src/shim.m',
('    return !g->cut || g->early.signaledValue >= g->earlier;','    return !g->mark || g->early.signaledValue >= g->marked;'),
('    int cut;\n','    int cut, mark;\n    uint64_t marked;\n'),
('const Step* s, int n, int counts, int place, int cut) {','const Step* s, int n, int counts, int place, int mark, int cut) {'),
('        g->cut = cut > 0;\n        if (cut > 0) {\n            wave_steps(g, cb, ask, len, level_at, s, cut, counts);\n            [cb encodeSignalEvent:g->early value:++g->earlier];\n        }\n        wave_steps(g, cb, ask, len, level_at, s + cut, n - cut, counts);',
'''        g->mark = mark > 0;
        g->cut = cut > 0;
        int at = 0;
        for (int k = 0; k < 2; k++) {
            int to = k == 0 ? mark : cut;
            if (to <= at) continue;
            wave_steps(g, cb, ask, len, level_at, s + at, to - at, counts);
            [cb encodeSignalEvent:g->early value:++g->earlier];
            if (k == 0) g->marked = g->earlier;
            at = to;
        }
        wave_steps(g, cb, ask, len, level_at, s + at, n - at, counts);'''),
('// Whether the last wave has come to its `cut`.','// Whether the last wave has come to its `mark`.'),
('// `cut`: after so many steps `early` is raised','// `mark` and `cut`, in this order: after so many steps `early` is raised'))
sub('src/gpu.rs',('place: i32, cut: i32);\n','place: i32, mark: i32, cut: i32);\n'))
sub('src/gather.rs',('self.got.id, 0, 0) };','self.got.id, 0, 0, 0) };'))
sub('src/ocean.rs',('self.counts(), place, cut) };','self.counts(), place, mark, cut) };'),
('        self.each.push_back(waves);\n','        let mark = if plant || self.mark.is_empty() || self.nine.is_none() { 0 } else { steps.iter().rposition(|s| NAMES[s.kernel as usize] == self.mark).map_or(0, |k| k as i32 + 1) };\n        self.each.push_back(waves);\n'),
('    pub early: bool,\n','    pub early: bool,\n    /// The step after which the next wave may be handed over.\n    pub mark: &\'static str,\n'),
('early: std::env::var("GPUSEARCH_EARLY")','mark: "", early: std::env::var("GPUSEARCH_EARLY")'))
sub('examples/wavespeed.rs',('            o.early = h.get(6)','            o.mark = match h.get(5) { Some(-1) => "w_leaf", Some(-2) => "w_lists", Some(-3) => "w_grow", Some(-4) => "w_walk", Some(-5) => "w_split", _ => "" };\n            o.early = h.get(6)'))
