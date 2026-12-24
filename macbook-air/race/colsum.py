import json,glob
# what is done of the columns list: by CPU (4 and 5 ticks), by GPU, open
ids=[str(json.loads(l)['game']) for l in open('setups/in1/setups-columns-12hp-check5.jsonl')]
C={}
for f in ('runs/check5_cpu_a.jsonl','runs/check5_cpu_b.jsonl','runs/c40_cpu.jsonl')+tuple(glob.glob('runs/check5_cpu_c*.jsonl')):
    for l in open(f):
        try: d=json.loads(l)
        except Exception: continue
        for r in d['rows']:
            if 'worth' in r: C[(str(d['g']),r['d'])]=r['worth']
G={}
for f in glob.glob('setups/out1/rev.d5.*.jsonl')+glob.glob('setups/out1/r2.*.jsonl'):
    for l in open(f):
        d=json.loads(l); G[(str(d['game']),d['d'])]=(d['lo'],d['hi'],d.get('open',False))
for r in (4,5):
    c={i for i in ids if (i,r) in C}; g={i for i in ids if (i,r) in G}; o={i for i in g if G[(i,r)][2]}
    print(r,'ticks: CPU',len(c),'GPU',len(g),'open on the GPU',len(o),'of those the CPU has',len(o&c),'neither',len([i for i in ids if i not in c and i not in g]),'to do',len([i for i in ids if i not in c and (i not in g or i in o)]))
    both=[i for i in c&g]; bad=[i for i in both if not G[(i,r)][0]-0.04<=C[(i,r)]<=G[(i,r)][1]+0.04]; print('   both',len(both),'wrong',len(bad),bad[:5])
