# put.py CRATE: puts the step check (for the search with a queue, 8 steps a wave) into a copy of the crate
import sys,os
new=sys.argv[1]; here=os.path.dirname(os.path.abspath(__file__)); rd=lambda p:open(p).read()
open(new+'/src/wave.cpp','a').write(rd(here+'/cpp-tail.cpp')); open(new+'/src/shim.m','a').write(rd(here+'/shim-tail.m'))
m=rd(new+'/src/wave.metal')
for a in ['packed_half4']:
    assert m.count(a)==1; m=m.replace(a,'packed_float4')
sea=rd(new+'/src/sea.metal'); j=sea.index("// The network's numbers of a board")
sea=sea[:j]+'typedef float GRow;\ninline void row_put(device GRow* to, device const float* from) { EACH for (uint i = 0; i < OUT; i++) to[i] = from[i]; }\ninline float row_score(device const GRow* r) { return r[0]; }\ninline void row_wide(device GRow* to, device const half* from) { EACH for (uint i = 0; i < OUT; i++) to[i] = from[i]; }\n'
src=''.join(rd(new+'/src/'+f)+'\n' for f in ['gs.h','net.metal','tree.h','lists.metal'])+sea+''.join(rd(new+'/src/'+f)+'\n' for f in ['lanes.h','wave.h'])+m
defs=''.join('#define %s\n'%d for d in ['H1 512','H2 256','OUT 72','NV 16384','ROWS 700','KNOWN 1','SALT 0','NAMES 0','SIDE 0','WAVE_BITS 13'])
open(new+'/src/steps.metal','w').write(rd(new+'/src/head.metal')+'\n'+defs+'//PRAGMA\n'+src)
open(new+'/src/steps.rs','w').write(rd(here+'/steps.rs'))
open(new+'/src/wave.rs','a').write('#[path = "steps.rs"] pub mod steps;\n')
open(new+'/examples/steps.rs','w').write(rd(here+'/steps-example.rs'))
