import sys,os
os.chdir(sys.argv[1])
def sub(p,*ab):
    s=open(p).read()
    for a,b in ab:
        assert s.count(a)==1,(p,a,s.count(a)); s=s.replace(a,b)
    open(p,'w').write(s)
sub('src/ocean.rs',
('    did: [f64; 2],\n}','    did: [f64; 2],\n    /// places by the waves between the one that filled them and the one that took their answers in\n    pub after: [u32; 8],\n}'),
('did: [0.0; 2] });','did: [0.0; 2], after: [0; 8] });'),
('                self.read[p] = true;\n','                self.read[p] = true;\n                self.after[(self.waves[0].wrapping_sub(self.by[p]) as usize).min(7)] += 1;\n'),
('    fn counts(&self) -> i32 { self.count.id }\n','    /// Since the last call: places by how many waves later their answers were taken in, the last for 7 and more.\n    pub fn engine_after(&mut self) -> [u32; 8] { self.nine.as_mut().map_or([0; 8], |n| std::mem::take(&mut n.after)) }\n    fn counts(&self) -> i32 { self.count.id }\n'))
sub('examples/wavespeed.rs',
('                            w.sea.engine_did();\n','                            w.sea.engine_did();\n                            w.sea.engine_after();\n'),
('                            let did = w.sea.engine_did();\n','                            let did = w.sea.engine_did();\n                            for (s, v) in after.iter_mut().zip(w.sea.engine_after()) { *s += v; }\n'),
('u32::MAX, [0f64; 8]);\n','u32::MAX, [0f64; 8]);\n                let mut after = [0u32; 8];\n'),
('lines dropped at positions that were away", ""','lines dropped at positions that were away; places taken in 0, 1, 2.. waves later: {after:?}", ""'))
