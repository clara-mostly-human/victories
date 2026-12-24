# which net's weights sit in each model's weight file (half floats)?
import json,glob,sys,os,array,struct
root=sys.argv[1]; N='/Volumes/Projects/victris/data/scout-nets'
for mp in ('arena-21','columns-21','pillars-21'):
    w=[f for f in glob.glob(root+'/**/*',recursive=True) if mp in f and os.path.isfile(f) and f.endswith('.bin') and 'weight' in f]
    if not w: print(mp,'no weights'); continue
    blob=open(w[0],'rb').read(); print(mp,w[0].split('/')[-3],len(blob))
    for s in ('big-gpu','big-gpu-night','big-gpu-v11','big-gpu-v11b','big-gpu-v11c','big-gpu-v11d'):
        p=f'{N}/{s}/{mp}.json'
        if not os.path.exists(p): continue
        a=json.load(open(p))['w']; hit=0
        for i in range(0,len(a)-6,len(a)//40): hit+= struct.pack('<6e',*a[i:i+6]) in blob
        print('  ',s,'runs of six weights found',hit,'of',len(range(0,len(a)-6,len(a)//40)))
