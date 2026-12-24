import sys,re,ast
for l in open(sys.argv[1]):
    if not re.match(r'\d ticks: Went',l): continue
    g=lambda k:re.search(r'\b'+k+r': (\[[^\]]*\]|[\d.]+)',l)[1]
    ms=[round(float(x)) for x in g('ms')[1:-1].split(',')]; w=ast.literal_eval(re.search(r'when: (\[.*\]\])',l)[1]); N=w[-1][0]
    at=lambda f:next((x for x in w if x[0]>=f*N),None)
    print(l[:7],'waves',g('waves'),'gpu',g('gpu_ms')[:6],'secs',g('secs')[:5],'open/wait/trips/last/lists',ms,'made',g('made'),'50%',at(.5),'90%',at(.9),'95%',at(.95),'end',w[-1],'worked',[int(x) for x in g('worked')[1:-1].split(',') if int(x)],re.search(r'told: Told \{([^}]*)',l)[1][:70], 'games',re.search(r'games: (\d+), stands',l)[1])
