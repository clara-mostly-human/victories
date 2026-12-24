import json,os,hashlib,sys
M=os.path.expanduser('~/Projects/victris/movement-data/onepass/')
cases=[f'{a},{b}' for a in ('0','0.12','0.25') for b in ('0','0.12','0.25','0.75') if (a,b)!=('0','0')]
h={}
for c in cases:
    for k in ('one','both'):
        h[f'{c}-{k}']=hashlib.sha256(open(f'{M}h/e-{c}-{k}-0.add','rb').read()).hexdigest()
j={'map':'columns-21','what':'What the two health pads (10,2) and (10,18) add to columns-8e-nobody.still while they lie there, by how much hp each side is missing (a share of 130 hp).',
 'files':'columns-8e-health.tar.partNN joined are a tar of A,B-one.gz and A,B-both.gz: A what we are missing (0, 0.12, 0.25), B what they are missing (0, 0.12, 0.25, 0.75). The case 0,0 adds nothing and has no file. Order and use of a file as with the power-ups (columns-8e2-pads): one byte a number, what we get for every place, then what they get; scale 1/4 hp a step for one, 1/2 hp for both. "one": the pad at (10,2) lies there; the one at (10,18) by the top-bottom mirror. "both": both lie there.',
 'between':'For shares between these add the four cases around it, each by how near it is (as between points on a map). Checked on two cases that were worked out and not packed: 0.18,0.5 and 0.06,0.2; the difference is then off by 0.18 to 0.24 hp on average for 0.18,0.5 and 0.22 (one) and 0.49 (both) for 0.06,0.2, where the numbers are 7 to 13 hp large; at most 4.0 hp.',
 'more':'Our share over 0.25 counts as 0.25: the table is the same to the byte. Reason: a pad heals 32 hp, a quarter of 130, so nobody can use more. Theirs over 0.25 isn\'t the same, as they move by habit and go to a pad more the more they miss: up to 0.75, over it counts as 0.75.',
 'not_in':'How many ticks until a pad comes back isn\'t in it: this is for pads that lie there.','sha256':h}
json.dump(j,open(M+'8/up/columns-8e-health.json','w'),indent=1)
