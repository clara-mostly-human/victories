import json,struct,os
root='/private/tmp/claude-501/s/780094771699/scratchpad/waves-ane'; N='/Volumes/Projects/victris/data/scout-nets'
for mp in ('arena-21','columns-21','pillars-21'):
    blob=open(f'{root}/{mp}.whole.v512.mlmodelc/weights/weight.bin','rb').read()
    for s in ('big-gpu','big-gpu-night','big-gpu-v11b','big-gpu-v11d'):
        a=json.load(open(f'{N}/{s}/{mp}.json'))['w']; r={}
        for st in (512,643,256,68,72):
            r[st]=sum(struct.pack('<5e',*[a[i+k*st] for k in range(5)]) in blob for i in range(0,len(a)-5*st,len(a)//40))
        print(mp,s,r)
