import re,sys
t=open(sys.argv[1]).read()
a=re.findall(r'^(\w+)-21, (\S+), \d+ moves.*?: (\d+) new lines a move.*?; (\d+) batches of (\d+) positions, ([\d.]+) walks a line, the core waits (\d+)%',t,re.M)
b=dict(((m,w),(c,h,l,p)) for m,w,c,h,l,p in re.findall(r'^   (\w+)-21 (\S+): (\d+) cycles a line, of them (\d+) handing over and (\d+) looking; (\d+) cycles a hand-over',t,re.M))
print('map      way         lines/move batches size walks waits | cycles a line, handing over, looking | a hand-over')
for m,w,l,n,s,k,wt in a: print(f'{m:8} {w:12} {l:>8} {n:>6} {s:>5} {k:>5} {wt:>3}% |',*[f'{x:>6}' for x in b.get((m,w),())])
