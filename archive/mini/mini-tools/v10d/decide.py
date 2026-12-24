import re
t=open('/private/tmp/claude-501/s/780094771699/scratchpad/v10c/v10-check-output.txt').read()
runs=t.split('v12 beside it:')
out=[]
for r in runs[1:]:
    if 'v12, at the same time:' not in r: continue
    me,v12=r.split('v12, at the same time:')[:2]
    v12=v12.split('done:')[0]
    kind='v10' if 'pv-gpu-flow' in me else 'v9'
    m=re.search(r'A pv-gpu: (\d+) times, median ([\d.]+) ms, 99% ([\d.]+) ms, longest ([\d.]+) ms, (\d+) lines',v12)
    mine=re.findall(r'A (pv[\w-]*): (\d+) times, median ([\d.]+) ms, 99% ([\d.]+) ms, longest ([\d.]+) ms, (\d+) lines',me)
    out.append((kind,m.groups() if m else None,mine))
for o in out[-6:]: print(o)
