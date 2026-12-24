# to-share.py: the copy for measuring (gpu-new/prof) from gpu-new/repo: `speed` writes down when each batch was handed over, began and ended on the GPU, and was seen
import subprocess
S='/Users/me/Projects/victris/split/'; C=S+'gpu-new/prof/field-marshal/crates/gpusearch/'
subprocess.run(['rsync','-a','--delete','--exclude','.git','--exclude','target',S+'gpu-new/repo/',S+'gpu-new/prof/'],check=True)
def edit(f,rs):
    s=open(C+f).read()
    for a,b in rs:
        assert s.count(a)==1,(f,s.count(a),a); s=s.replace(a,b)
    open(C+f,'w').write(s)
edit('src/shim.m',[
 ('// hands the steps over, one after another; nothing else is out in that place\n','static NSMutableArray* log_cb; static double log_t[400000][2]; static double log_sent[64]; static int log_n;\n// hands the steps over, one after another; nothing else is out in that place\n'),
 ('        g->places[g->out.count] = place;\n        [g->out addObject:cb];\n','        log_sent[place] = now();\n        g->places[g->out.count] = place;\n        [g->out addObject:cb];\n'),
 ('    int place = g->places[0];\n    [g->out removeObjectAtIndex:0];\n','    int place = g->places[0];\n    if (!log_cb) log_cb = [NSMutableArray new];\n    if (log_n < 400000) { log_t[log_n][0] = log_sent[g->places[0]]; log_t[log_n++][1] = now(); [log_cb addObject:cb]; }\n    [g->out removeObjectAtIndex:0];\n')])
open(C+'src/shim.m','a').write('''
void gm_log(const char* to) {
    FILE* f = fopen(to, "w");
    for (int i = 0; i < log_n; i++) {
        id<MTLCommandBuffer> cb = log_cb[i];
        [cb waitUntilCompleted];
        fprintf(f, "%.7f %.7f %.7f %.7f %.7f\\n", log_t[i][0], cb.kernelEndTime, cb.GPUStartTime, cb.GPUEndTime, log_t[i][1]);
    }
    fclose(f);
}
''')
edit('examples/speed.rs',[('fn main() {','extern "C" { fn gm_log(to: *const std::ffi::c_char); }\n\nfn main() {'),
 ('        f.moved = (0, 0.0);\n','        f.moved = (0, 0.0);\n        let to = std::ffi::CString::new(std::env::var("LOG").unwrap()).unwrap();\n        unsafe { gm_log(to.as_ptr()) };\n')])
