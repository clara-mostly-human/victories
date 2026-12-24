import sys,os
os.chdir(sys.argv[1])
def sub(p,*ab):
    s=open(p).read()
    for a,b in ab:
        assert s.count(a)==1,(p,a,s.count(a)); s=s.replace(a,b)
    open(p,'w').write(s)
sub('src/wave.rs',
('if self.how.hold > 0.0 && ask.waves == 1','if self.how.hold != 0.0 && ask.waves == 1'),
('        while Instant::now() < end {\n            let r = self.sea.done(0.0);','        // (below 0: until its boards for the Neural Engine are written; then it still has the network and the way back before it)\n        while if self.how.hold < 0.0 { !self.sea.written() } else { Instant::now() < end } {\n            let r = self.sea.done(0.0);'),
('    fn beside(&self) -> bool { false }\n','    fn beside(&self) -> bool { false }\n    /// Whether the wave handed over last has written what others are to read.\n    fn written(&self) -> bool { true }\n'),
('    fn beside(&self) -> bool { (**self).beside() }\n','    fn beside(&self) -> bool { (**self).beside() }\n    fn written(&self) -> bool { (**self).written() }\n'))
sub('src/ocean.rs',('    fn beside(&self) -> bool { self.nine.is_some() && self.away() }\n','    fn beside(&self) -> bool { self.nine.is_some() && self.away() }\n    fn written(&self) -> bool { unsafe { gm_written(self.maps[self.now].g.0) != 0 } }\n'))
sub('src/gpu.rs',('    fn gm_there() -> i32;','    fn gm_there() -> i32;\n    pub(crate) fn gm_written(g: *mut c_void) -> i32;'))
sub('src/shim.m',('// `cut`: after so many steps','// Whether the last wave has come to its `cut`.\nint gm_written(void* p) {\n    Search* g = (__bridge Search*)p;\n    return !g->cut || g->early.signaledValue >= g->earlier;\n}\n// `cut`: after so many steps'))
