# cut9.py: the sit9 jobs of m1max-queue-6.q to 11.q, each into in9/NAME.q (its positions only); all have the same first line
import re
n = 0
for i in range(6, 12):
    out = None; first = False
    for l in open(f'list/m1max-queue-{i}.q'):
        if l.startswith('# '):
            name = l[2:].strip(); assert re.fullmatch(r'a--00setn4a-\d+', name), name
            out = open(f'in9/{name}.q', 'w'); n += 1; first = True
        elif first:
            assert l.startswith('sit9 --situations IN --max 3 --bound 1 --no-shots 1 --ties 0 --values 0 --budget 40 --threads 1 --entries 600000 --one-bits 20 --near-bits 20 --pairs 0 --out OUT'), l
            first = False
        else: out.write(l)
print(n, 'jobs')
