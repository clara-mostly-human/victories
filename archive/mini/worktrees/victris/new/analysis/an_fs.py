import json, os, statistics as st, collections
D="../replays/ladder-data"; ms=json.load(open(f"{D}/matches-foot-soldier.json"))
rows=[]
for m in ms:
    p=f"{D}/stats/{m['id']}.json"
    if not os.path.exists(p): continue
    s=json.load(open(p))
    me=next(f for f in s["fighters"] if f["name"]=="foot-soldier"); op=next(f for f in s["fighters"] if f["name"]!="foot-soldier")
    mb=next(b for b in m["bots"] if b["name"]=="foot-soldier"); ob=next(b for b in m["bots"] if b["name"]!="foot-soldier")
    rows.append(dict(id=m["id"],v=mb["version"],opp=ob["name"],r=round(ob["rating_before"]),won=m["winner"]==mb["id"],reason=m["reason"],ticks=s["ticks"],map=m["map"],dur=m.get("duration_ms"),me=me,op=op))
print(len(rows),"games; keys of stats:",list(s.keys()))
for v in ("v1","v2"):
    R=[r for r in rows if r["v"]==v]
    if not R: continue
    print(v,len(R),"games wins",sum(r["won"] for r in R),"median ticks",st.median(r["ticks"] for r in R),"min/max",min(r["ticks"] for r in R),max(r["ticks"] for r in R))
    print("  opp rating median",st.median(r["r"] for r in R), "min",min(r["r"] for r in R),"max",max(r["r"] for r in R))
    tk=collections.Counter(); dl=collections.Counter()
    for r in R:
        for k,x in r["me"]["taken_by_source"].items(): tk[k]+=x
        for k,x in r["me"]["dealt_by_source"].items(): dl[k]+=x
    print("  taken by source",dict(tk),"total",sum(tk.values()))
    print("  dealt by source",dict(dl),"total",sum(dl.values()))
    for w in ("ranged","frostburst","repulsor"):
        u=sum(r["me"]["weapons"][w]["uses"] for r in R); h=sum(r["me"]["weapons"][w]["hits"] for r in R)
        ou=sum(r["op"]["weapons"][w]["uses"] for r in R); oh=sum(r["op"]["weapons"][w]["hits"] for r in R)
        print(f"  {w}: us {h}/{u} = {h/max(u,1):.0%}   them {oh}/{ou} = {oh/max(ou,1):.0%}")
    print("  stunned ticks us",sum(r["me"]["stunned"] for r in R),"them",sum(r["op"]["stunned"] for r in R),"| wall slams by us",sum(r["me"]["wall_slams"] for r in R),"by them",sum(r["op"]["wall_slams"] for r in R))
    print("  pickups us",sum(r["me"]["pickups"]["health"] for r in R),sum(r["me"]["pickups"]["power"] for r in R),"them",sum(r["op"]["pickups"]["health"] for r in R),sum(r["op"]["pickups"]["power"] for r in R))
    print("  reasons",collections.Counter(r["reason"] for r in R), "maps",collections.Counter(r["map"] for r in R))
    # timing
    T=[r["me"]["timing"] for r in R]
    print("  our reply ms: mean of means",round(st.mean(t["mean_ms"] for t in T)),"median p50",st.median(t["p50_ms"] for t in T),"median p95",st.median(t["p95_ms"] for t in T),"max of max",max(t["max_ms"] for t in T),"min p50",min(t["p50_ms"] for t in T))
    print("  p95 list",sorted(t["p95_ms"] for t in T)); print("  max list",sorted(t["max_ms"] for t in T))
    print("  server idles",collections.Counter(k for r in R for k in r["me"]["server_idles"]), [r["me"]["server_idles"] for r in R if r["me"]["server_idles"]])
    print("  wallclock per tick ms (duration/ticks):",sorted(round(r["dur"]/max(r["ticks"],1)) for r in R if r["dur"])[::max(1,len(R)//12)])
print()
for r in sorted(rows,key=lambda r:r["id"]):
    t=r["me"]["timing"]; o=r["op"]["timing"]
    print(r["id"][:9],r["v"],f"{r['opp'][:24]:24}",r["r"],"W" if r["won"] else "L",f"t={r['ticks']:3}",r["map"][:7],"hp",r["me"]["hp"],r["op"]["hp"],"| us ms",t["mean_ms"],t["p95_ms"],t["max_ms"],"| opp ms",o["mean_ms"],o["p95_ms"],o["max_ms"],"budget left",o["budget_ms_left"])
