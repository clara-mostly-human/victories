import sys,json
sys.path.insert(0,'/private/tmp/claude-502/s/621602841417/scratchpad')
import importlib.util
sp=importlib.util.spec_from_file_location('mv','/private/tmp/claude-502/s/621602841417/scratchpad/mv.py')
half=None; names=sys.argv[1:]
mv=importlib.util.module_from_spec(sp); sp.loader.exec_module(mv)
def ring(t):
    r=lambda k:10 if k<260 else max(1,11-2*((k-200)//60))
    return r(t['tick']-1)
for lo,hi,n in ((240,600,'all from tick 240'),(240,319,'240-319'),(320,379,'320-379'),(380,439,'380-439'),(440,600,'440 on')):
    print(n)
    for k,tk in ((2,12),(3,24)):
        for x in mv.names: print(f'   {tk} ticks {x:6s}',mv.run(x,lambda t:lo<=t['tick']<=hi,k))
