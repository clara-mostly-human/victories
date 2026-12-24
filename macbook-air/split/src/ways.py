import re,sys
print('map      way               lines/move  kept | batches size | walks picks | cycles, instr. a line, waits | over ms | store')
for p in sys.argv[1:]:
    t=open(p).read()
    for m,w,l,k,n,s,wa,pi,c,ins,wt,ov,st,ms in re.findall(r'^(\w+)-21, (\S+), \d+ moves.*?: (\d+) new lines a move on top of (\d+) kept.*?; (\d+) batches of (\d+) positions, ([\d.]+) walks and ([\d.]+) turns picked a line, (\d+) cycles of the core(?: and (\d+) instructions)?, (?:which|and it) waits (\d+)% of the time; over time by (-?[\d.]+) ms.*?together (\d+) times, ([\d.]+) ms',t,re.M):
        print(f'{m:8} {w:18} {l:>8} {k:>7} | {n:>5} {s:>5} | {wa} {pi:>5} | {c:>5} {ins:>5} {wt:>3}% | {ov:>5} | {st} x {ms}')
    if 'DONE' in t: print('done')
