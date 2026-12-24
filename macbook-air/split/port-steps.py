# port-steps.py OLD_CRATE NEW_CRATE: puts the step check (test copy at the end of wave.cpp and shim.m, steps.rs, steps.metal, examples/steps.rs) into another version of the crate
import sys
old,new=sys.argv[1:]
rd=lambda p:open(p).read()
s=rd(old+'/src/wave.cpp'); i=s.index('// ---- (test copy)')
t=rd(new+'/src/wave.cpp')+s[i:]
open(new+'/src/wave.cpp','w').write(t.replace('#include <algorithm>','#include <algorithm>\n#include <array>',1))
s=rd(old+'/src/shim.m'); open(new+'/src/shim.m','a').write(s[s.index('// ---- (test copy)'):])
m=rd(new+'/src/wave.metal'); assert m.count('packed_half4')==1; m=m.replace('packed_half4','packed_float4')
sea=rd(new+'/src/sea.metal'); j=sea.index("// The network's numbers of a board")
sea=sea[:j]+'typedef float GRow;\ninline void row_put(device GRow* to, device const float* from) { EACH for (uint i = 0; i < OUT; i++) to[i] = from[i]; }\ninline float row_score(device const GRow* r) { return r[0]; }\ninline void row_wide(device GRow* to, device const half* from) { EACH for (uint i = 0; i < OUT; i++) to[i] = from[i]; }\n'
src=''.join(rd(new+'/src/'+f)+'\n' for f in ['gs.h','net.metal','tree.h','lists.metal'])+sea+''.join(rd(new+'/src/'+f)+'\n' for f in ['lanes.h','wave.h'])+m
defs=''.join('#define %s\n'%d for d in ['H1 512','H2 256','OUT 72','NV 16384','ROWS 700','KNOWN 1','SALT 0','NAMES 0','SIDE 0','ITEM_BITS 12'])
open(new+'/src/steps.metal','w').write(rd(new+'/src/head.metal')+'\n'+defs+'//PRAGMA\n'+src)
open(new+'/src/steps.rs','w').write(rd(old+'/src/steps.rs'))
open(new+'/src/wave.rs','a').write('#[path = "steps.rs"] pub mod steps;\n')
open(new+'/examples/steps.rs','w').write(rd(old+'/examples/steps.rs'))
