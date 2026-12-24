import sys,json
for l in open(sys.argv[1]):
    if l[0]!='{': print(l.strip()); continue
    r=json.loads(l); print(r['left'],'pos %.3g'%r['positions'],'pairs %.3g'%r['pairs'],'rows %.1f cols %.1f'%(r['rows'],r['cols']),'kids %.3g'%r['children_scaled'],'s0',r['side0'],'s1',r['side1'],'bodies',r['bodies'],'shots',r['shots'],'share %.2g'%r['share'])
