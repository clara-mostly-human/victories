import json,sys,statistics as st
for f in sys.argv[1:]:
    L=open(f,errors='replace').read().splitlines(); lost=False; after=[]; other=[]; nan=0; n=0
    for l in L:
        if l.startswith('LOST'): lost=True
        if l.startswith('TURN '):
            d=json.loads(l[5:]); n+=1; a,b=d['A']['for_A'],d['B']['for_A']
            if a!=a: nan+=1; a=9
            (after if lost else other).append(abs(a-b)); lost=False
    q=lambda v: 'none' if not v else 'middle %.4f, nine in ten under %.4f, most %.4f'%(st.median(v),sorted(v)[int(.9*(len(v)-1))],max(v))
    print(f"{f}: {n} moves, {sum('TEST:' in l for l in L)} silences on purpose, {sum(l.startswith('LOST') for l in L)} LOST, {nan} moves counted with NaN; ended by a crash: {next((l for i,l in enumerate(L) if i and 'panicked' in L[i-1]),'no')}")
    print('   how far the two searches are apart on what the position is worth, right after a silence:',q(after)); print('   ... and in all other moves:',q(other))
