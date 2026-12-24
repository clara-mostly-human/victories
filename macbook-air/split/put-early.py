import sys,os
os.chdir(sys.argv[1])
def sub(p,*ab):
    s=open(p).read()
    for a,b in ab:
        assert s.count(a)==1,(p,a,s.count(a)); s=s.replace(a,b)
    open(p,'w').write(s)
sub('src/shim.m',
('    id<MTLSharedEvent> events[PLACES]; ','    id<MTLSharedEvent> early;                     // raised within a hand-over (`gm_wave`), how often so far, and whether the last one does\n    uint64_t earlier;\n    int cut;\n    id<MTLSharedEvent> events[PLACES]; '),
('        for (int i = 0; i < PLACES; i++) g->events[i] = [g->dev newSharedEvent];','        g->early = [g->dev newSharedEvent];\n        for (int i = 0; i < PLACES; i++) g->events[i] = [g->dev newSharedEvent];'),
('void gm_wave(void* p, const void* ask, size_t len, size_t level_at, const Step* s, int n, int counts, int place) {','// `cut`: after so many steps `early` is raised (0: it is not): what the Neural Engine is to read is there.\nvoid gm_wave(void* p, const void* ask, size_t len, size_t level_at, const Step* s, int n, int counts, int place, int cut) {'),
('        wave_steps(g, cb, ask, len, level_at, s, n, counts);\n        [cb encodeSignalEvent:g->events[place]','        g->cut = cut > 0;\n        if (cut > 0) {\n            wave_steps(g, cb, ask, len, level_at, s, cut, counts);\n            [cb encodeSignalEvent:g->early value:++g->earlier];\n        }\n        wave_steps(g, cb, ask, len, level_at, s + cut, n - cut, counts);\n        [cb encodeSignalEvent:g->events[place]'))
sub('src/nine.m',('    a->line[k].value = g->sent[at];','    a->line[k].value = g->cut ? g->earlier : g->sent[at];'),('    a->said[k] = g->events[at];','    a->said[k] = g->cut ? g->early : g->events[at];'))
sub('src/gpu.rs',('n: i32, counts: i32, place: i32);\n','n: i32, counts: i32, place: i32, cut: i32);\n'))
s=open('src/gather.rs').read(); a='self.got.id, 0) };'; assert s.count(a)==1; open('src/gather.rs','w').write(s.replace(a,'self.got.id, 0, 0) };'))
sub('src/ocean.rs',('steps.as_ptr(), steps.len() as i32, self.counts(), place) };\n        if let Some(n) = &self.nine {','steps.as_ptr(), steps.len() as i32, self.counts(), place, cut) };\n        if let Some(n) = &self.nine {'),
('        self.each.push_back(waves);\n','        // (the Neural Engine may begin as soon as its boards are written, while the GPU goes on with its own)\n        let cut = if self.early { steps.iter().position(|s| NAMES[s.kernel as usize] == "w_send").map_or(0, |k| k as i32 + 1) } else { 0 };\n        self.each.push_back(waves);\n'),
('    turn: i32,\n','    turn: i32,\n    early: bool,\n'),
('each: VecDeque::new(), turn: 0, ','each: VecDeque::new(), turn: 0, early: std::env::var("GPUSEARCH_EARLY").map_or(false, |v| v != "0"), '))
