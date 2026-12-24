# to-prof.py: the copy for measuring, from what is checked out in gpu-new/repo: with line numbers and the sampler around the repeated searches
import subprocess
S='/Users/me/Projects/victris/split/'; C=S+'gpu-new/prof/field-marshal/crates/gpusearch/'
subprocess.run(['rsync','-a','--delete','--exclude','.git','--exclude','target',S+'gpu-new/repo/',S+'gpu-new/prof/'],check=True)
def edit(f,rs):
    s=open(C+f).read()
    for a,b in rs:
        assert s.count(a)==1,(f,s.count(a),a); s=s.replace(a,b)
    open(C+f,'w').write(s)
edit('build.rs',[('"-O2", "-Wall"','"-O2", "-gline-tables-only", "-Wall"'),('"-fobjc-arc", "-O2", "-c"','"-fobjc-arc", "-O2", "-gline-tables-only", "-c"')])
open(C+'src/shim.m','a').write(open(S+'src/sampler.m').read())
edit('examples/core.rs',[('fn main() {','extern "C" { fn gm_look(); fn gm_on(on: i32); fn gm_looked(to: *const std::ffi::c_char); }\n\nfn main() {\n    unsafe { gm_look() };'),
 ('            let c0 = work();\n            f.run(lines, None, 3, None).unwrap();','            let c0 = work();\n            unsafe { gm_on(1) };\n            f.run(lines, None, 3, None).unwrap();\n            unsafe { gm_on(0) };'),
 ('        seen.sort_by(','        let to = std::ffi::CString::new(format!("{}.{}", std::env::var("LOOK").unwrap(), maps[m])).unwrap();\n        unsafe { gm_looked(to.as_ptr()) };\n        seen.sort_by(')])
edit('examples/speed.rs',[('fn main() {','extern "C" { fn gm_look(); fn gm_on(on: i32); fn gm_looked(to: *const std::ffi::c_char); }\n\nfn main() {\n    unsafe { gm_look() };'),
 ('            let c = work();\n','            let c = work();\n            unsafe { gm_on(1) };\n'),
 ('            let c = [0, 1].map(|x| work()[x] - c[x]);\n','            let c = [0, 1].map(|x| work()[x] - c[x]);\n            unsafe { gm_on(0) };\n'),
 ('        f.moved = (0, 0.0);\n','        f.moved = (0, 0.0);\n        let to = std::ffi::CString::new(format!("{}.{name}.{}", std::env::var("LOOK").unwrap(), maps[m])).unwrap();\n        unsafe { gm_looked(to.as_ptr()) };\n')])
