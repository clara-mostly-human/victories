import sys,os
os.chdir(sys.argv[1])
def sub(p,*ab):
    s=open(p).read()
    for a,b in ab:
        assert s.count(a)==1,(p,a,s.count(a)); s=s.replace(a,b)
    open(p,'w').write(s)
sub('src/wave.rs',
('            self.send(&ask, false);\n            self.waves += ask.waves as u64;\n','            if self.how.hold > 0.0 && ask.waves == 1 && self.out == 1 && self.sea.beside() && !self.hold()? { continue; }\n            self.send(&ask, false);\n            self.waves += ask.waves as u64;\n'),
('    fn go(&mut self, mut ask: WAsk, lines: u32,','''    /// Waits until the wave that is out is about to end: the next one takes in what the Neural Engine and the core have done until it is
    /// handed over, and lines find no room at a position whose boards are away. False: it ended before.
    fn hold(&mut self) -> Result<bool, Lost> {
        let Some(&(began, waves)) = self.began.front() else { return Ok(true) };
        let (t, end) = (Instant::now(), began.max(self.ended) + Duration::from_secs_f64((self.pace * waves as f64 - self.how.hold as f64).max(0.0)));
        while Instant::now() < end {
            let r = self.sea.done(0.0);
            self.lost |= r.is_err();
            if r? {
                self.idle += t.elapsed().as_secs_f64();
                self.came();
                return Ok(false);
            }
            if !self.sea.idle() { std::hint::spin_loop(); }
        }
        self.idle += t.elapsed().as_secs_f64();
        Ok(true)
    }
    fn go(&mut self, mut ask: WAsk, lines: u32,'''),
('    pub other: u32,\n','    pub other: u32,\n    /// with boards at the Neural Engine or the core: a wave is handed over this many seconds before the one before it should end; 0: at once\n    pub hold: f32,\n'),
('other: 1, nodes','other: 1, hold: std::env::var("GPUSEARCH_HOLD").ok().and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0) * 1e-6, nodes'),
('    fn idle(&mut self) -> bool { false }\n','    fn idle(&mut self) -> bool { false }\n    /// Whether somebody else works out boards beside the GPU now.\n    fn beside(&self) -> bool { false }\n'),
('    fn idle(&mut self) -> bool { (**self).idle() }\n','    fn idle(&mut self) -> bool { (**self).idle() }\n    fn beside(&self) -> bool { (**self).beside() }\n'))
sub('src/ocean.rs',('    fn idle(&mut self) -> bool { self.nine.as_mut().is_some_and(|n| n.work()) }\n','    fn idle(&mut self) -> bool { self.nine.as_mut().is_some_and(|n| n.work()) }\n    fn beside(&self) -> bool { self.nine.is_some() && self.away() }\n'))
