import sys,importlib.util
sp=importlib.util.spec_from_file_location('mv','/private/tmp/claude-502/s/621602841417/scratchpad/mv.py')
mv=importlib.util.module_from_spec(sp); sp.loader.exec_module(mv)
fr=lambda t:t['them']['attacks'][0]==0; near=lambda t:mv.dist(t)<=8; e=lambda t:t['tick']<433
for n,s in (('their frost ready, our dash ready',lambda t:e(t) and near(t) and fr(t) and t['us']['dash']==0),('their frost ready, our dash 5+',lambda t:e(t) and near(t) and fr(t) and t['us']['dash']>4),('their frost waits 5+, our dash ready',lambda t:e(t) and near(t) and t['them']['attacks'][0]>4 and t['us']['dash']==0),('their frost waits 5+, our dash 5+',lambda t:e(t) and near(t) and t['them']['attacks'][0]>4 and t['us']['dash']>4)):
    print(n)
    for x in mv.names: print('   %-10s'%x,mv.run(x,s,2)[:200])
