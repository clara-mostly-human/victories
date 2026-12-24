# save.py NAME: the whole answers of an interrupted sit9 job, with those from before, into part/NAME
import json, os, sys
n = sys.argv[1]; seen = {}
for p in (f'part/{n}', f'tmp/{n}/out'):
    if os.path.exists(p):
        for l in open(p):
            try: seen[json.loads(l)['g']] = l if l.endswith('\n') else l + '\n'
            except ValueError: pass
if seen: open(f'part/{n}.new', 'w').writelines(seen.values()); os.replace(f'part/{n}.new', f'part/{n}')
