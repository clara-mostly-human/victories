import json, os, glob, collections, statistics as st, gzip
D="../replays/ladder-data"; M={}
for f in glob.glob(f"{D}/matches-*.json"):
    for m in json.load(open(f)): M[m["id"]]=m
S={}
for mid in M:
    p=f"{D}/stats/{mid}.json"
    if os.path.exists(p): S[mid]=json.load(open(p))
print(len(M),"matches",len(S),"with stats")
A=collections.defaultdict(lambda: collections.defaultdict(float))
for mid,s in S.items():
    m=M[mid]
    if m.get("voided") or len(s["fighters"])!=2: continue
    for f in s["fighters"]:
        o=next(x for x in s["fighters"] if x is not f); a=A[f["name"]]
        a["g"]+=1; a["ticks"]+=s["ticks"]; a["w"]+= (s["winner"]==f["id"])
        for w in ("ranged","frostburst","repulsor"):
            a[w+"_u"]+=f["weapons"][w]["uses"]; a[w+"_h"]+=f["weapons"][w]["hits"]
        for k,v in f["dealt_by_source"].items(): a["d_"+k]+=v
        for k,v in f["taken_by_source"].items(): a["t_"+k]+=v
        a["dealt"]+=f["damage_dealt"]; a["taken"]+=f["damage_taken"]
        a["slams"]+=f["wall_slams"]; a["stunned"]+=f["stunned"]; a["hp_pick"]+=f["pickups"]["health"]; a["pw_pick"]+=f["pickups"]["power"]
        a["dashes"]+=f["dashes"]; a["ric_h"]+=f["ricochets"]["hits"]; a["ric_b"]+=f["ricochets"]["bounces"]
        a["idles"]+=sum(f["server_idles"].values()); a["used_ms"]+=f["timing"]["budget_ms"]-f["timing"]["budget_ms_left"]; a["minleft"]=min(a.get("minleft",3e5) or 3e5,f["timing"]["budget_ms_left"])
        a["zone"]+=f["zone_ticks"]
names=["StuartSutcliffe","Shelbot4","Shelbot3","Shelbot5","JohnLennon","itmanry-arena","sir-robin","sir-the-black-knight","house-mbot","house-champion","murf","im-lost-explorer","house-kiter","house-brawler","house-ts-starter","foot-soldier"]
print(f"{'bot':22}{'g':>4}{'win':>5}{'len':>5}{'rng%':>6}{'rng/g':>6}{'fb%':>5}{'rep%':>5}{'slam/g':>7}{'dmg+':>6}{'dmg-':>6}{'%rng':>5}{'%slam':>6}{'%rep':>5}{'%fb':>5}{'hpP':>5}{'pwP':>5}{'dash/g':>7}{'ricH/g':>7}{'idle/g':>7}{'ms/tick':>8}{'minLeft':>8}")
for n in names:
    a=A[n]; g=a["g"] or 1; d=a["dealt"] or 1
    print(f"{n:22}{int(g):4}{a['w']/g:5.2f}{a['ticks']/g:5.0f}{a['ranged_h']/max(a['ranged_u'],1):6.2f}{a['ranged_u']/g:6.1f}{a['frostburst_h']/max(a['frostburst_u'],1):5.2f}{a['repulsor_h']/max(a['repulsor_u'],1):5.2f}{a['slams']/g:7.2f}{a['dealt']/g:6.0f}{a['taken']/g:6.0f}{a['d_ranged']/d:5.2f}{a['d_wall_slam']/d:6.2f}{a['d_repulsor']/d:5.2f}{a['d_frostburst']/d:5.2f}{a['hp_pick']/g:5.1f}{a['pw_pick']/g:5.1f}{a['dashes']/g:7.1f}{a['ric_h']/g:7.2f}{a['idles']/g:7.2f}{a['used_ms']/max(a['ticks'],1):8.0f}{a['minleft']:8.0f}")
# head to head among top
top=["StuartSutcliffe","Shelbot4","Shelbot3","Shelbot5","Shelbot2","JohnLennon","itmanry-arena","sir-robin","sir-the-black-knight","sir-knights-who-say-ni","sir-galahad","house-mbot","house-champion"]
H=collections.defaultdict(lambda:[0,0]); lens=[]; alllen=[]
for mid,m in M.items():
    if m.get("voided"): continue
    b=m["bots"]; n=[x["name"] for x in b]
    alllen.append(m["final_tick"])
    if n[0] in top and n[1] in top:
        lens.append(m["final_tick"])
        for i in (0,1):
            H[(n[i],n[1-i])][0]+= (m["winner"]==b[i]["id"]); H[(n[i],n[1-i])][1]+=1
print("\ntop-vs-top games",len(lens),"median len",st.median(lens),"p90",sorted(lens)[int(.9*len(lens))],"max",max(lens),"share>=300",sum(l>=300 for l in lens)/len(lens),"share>=599",sum(l>=599 for l in lens)/len(lens))
print("all games",len(alllen),"median",st.median(alllen),"p90",sorted(alllen)[int(.9*len(alllen))],"share>=599",sum(l>=599 for l in alllen)/len(alllen), "reasons",collections.Counter(m["reason"] for m in M.values()))
for a in ["StuartSutcliffe","Shelbot4","itmanry-arena"]:
    print(a, {b:f"{H[(a,b)][0]}/{H[(a,b)][1]}" for b in top if H[(a,b)][1]})
# who beats the leaders
for a in ["StuartSutcliffe","Shelbot4","Shelbot3","Shelbot5"]:
    L=collections.Counter(); 
    for m in M.values():
        n=[x["name"] for x in m["bots"]]
        if a in n:
            i=n.index(a)
            if m["winner"]==m["bots"][1-i]["id"]: L[n[1-i]]+=1
    print(a,"lost to",L.most_common(8))
print("maps", collections.Counter(m["map"] for m in M.values()))
# by map win rate for Stuart / Shelbot4
for a in ["StuartSutcliffe","Shelbot4"]:
    c=collections.defaultdict(lambda:[0,0])
    for m in M.values():
        n=[x["name"] for x in m["bots"]]
        if a in n:
            i=n.index(a); c[m["map"]][1]+=1; c[m["map"]][0]+= m["winner"]==m["bots"][i]["id"]
            c["seat%d"%m["bots"][i]["fighter"]][1]+=1; c["seat%d"%m["bots"][i]["fighter"]][0]+= m["winner"]==m["bots"][i]["id"]
    print(a,dict(c))
