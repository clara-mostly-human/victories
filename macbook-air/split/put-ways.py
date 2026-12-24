import sys,os
os.chdir(sys.argv[1])
def sub(p,*ab):
    s=open(p).read()
    for a,b in ab:
        assert s.count(a)==1,(p,a,s.count(a)); s=s.replace(a,b)
    open(p,'w').write(s)
sub('examples/wavespeed.rs',
('        let how = WaveHow { width: width.parse().unwrap(), several:','        let h: Vec<i32> = h.split(\':\').filter(|x| !x.is_empty()).map(|x| x.parse().unwrap()).collect();\n        let how = WaveHow { width: width.parse().unwrap(), hold: h.get(5).map_or(0.0, |v| *v as f32 * 1e-6), several:'),
('            let h: Vec<u32> = h.split(\':\').map(|x| x.parse().unwrap()).collect();\n',''),
('EngineHow { threads: h[0] as usize, most: h[1], waiting: h[2], from: h[3], core: h.get(4).map_or(0, |v| *v as usize) }).unwrap();','EngineHow { threads: h[0] as usize, most: h[1] as u32, waiting: h[2] as u32, from: h[3] as u32, core: h.get(4).map_or(0, |v| *v as usize) }).unwrap();\n            o.early = h.get(6).is_some_and(|v| *v != 0);'))
sub('src/ocean.rs',('    early: bool,\n','    /// The Neural Engine begins within a wave, as soon as its boards are written.\n    pub early: bool,\n'))
