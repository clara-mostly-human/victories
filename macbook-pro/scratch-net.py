import json,sys
for p in sys.argv[1:]:
    j=json.load(open(p)); print(p.split('/')[-1], {k:(v if not isinstance(v,(list,dict,str)) or len(str(v))<60 else type(v).__name__+str(len(v))) for k,v in j.items()})
