#!/bin/sh
# field-marshal onto the fleet, playing exactly as before (r60-560bb83, v10, the same settings)
S=/private/tmp/claude-501/s/780094771699/scratchpad/fm; D=/Volumes/Projects/victris; W=$D/data/launchd-agents/before-fleet; cd $D || exit 1
cp -p field-marshal/tools/live.sh $W/live.sh; cp -p data/launchd-agents/com.victris.field-marshal.plist $W/; cp -p fleet/bots.json $W/bots.json
cp field-marshal/playbooks/flagship.json fleet/playbooks/field-marshal.v10.json; cp field-marshal/playbooks/flagship.json fleet/playbooks/field-marshal.json
python3 -I - <<'PY'
import json,os
p='/Volumes/Projects/victris/fleet/bots.json'; d=json.load(open(p)); b=d['bots']['field-marshal']
b.update(managed=True,playbooks='$HOME/Projects/victris/fleet/playbooks/field-marshal.json',owner='the fleet (infrastructure thread)',note="Run by the fleet since 2026-12-23 (the owner: put marshal on fleet). Before that by the search thread's own agent, kept in data/launchd-agents/before-fleet.")
open(p+'.tmp','w').write(json.dumps(d,indent=2)+'\n'); os.replace(p+'.tmp',p)
PY
sed 's/com\.victris\.spy-master/com.victris.field-marshal/; s#<string>spy-master</string>#<string>field-marshal</string>#; s#logs/spy-master/#logs/field-marshal/#' data/launchd-agents/com.victris.spy-master.plist > data/launchd-agents/fm.new && plutil -lint data/launchd-agents/fm.new && mv data/launchd-agents/fm.new data/launchd-agents/com.victris.field-marshal.plist
cat > field-marshal/tools/live.sh.new <<'SH'
#!/bin/zsh
# field-marshal is run by the fleet since 2026-12-23, like the other bots: this only starts its supervisor.
# What ran before is in data/launchd-agents/before-fleet.
cd "$(dirname "$0")/../.."
export PATH=/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin VICTRIS_ROOT=$HOME/Projects/victris
exec $HOME/Projects/victris/data/bin/fleet run field-marshal
SH
chmod 755 field-marshal/tools/live.sh.new && mv field-marshal/tools/live.sh.new field-marshal/tools/live.sh
pid=$(pgrep -f "releases/live/marshal --bot field-marshal" | head -1); echo "old pid $pid"
data/bin/fleet stop field-marshal --reason "moves to the fleet, under a minute"
n=0; while pgrep -f "releases/live/marshal --bot field-marshal" >/dev/null; do sleep 1; n=$((n+1)); [ $n -gt 560 ] && { echo "still there after its game"; break; }; done
date -u +"%T old one out after $n s"
data/bin/fleet resume field-marshal
for i in 1 2 3 4 5 6 7 8 9 10 11 12; do sleep 5; pgrep -fl "marshal --bot field-marshal" | cut -c1-200 && break; done
i=0; while [ $i -lt 20 ]; do v=$(curl -s https://victrisarena.com/api/bots/field-marshal | python3 -I -c "
import json,sys;d=json.load(sys.stdin);d=d.get('bot',d);print(d['online'],d['online_version'])" 2>/dev/null); [ "$v" = "True v10" ] && break; i=$((i+1)); sleep 10; done; date -u +"%T ladder: $v"
data/bin/fleet status 2>&1 | grep field; tail -6 logs/field-marshal/run.log | cut -c1-200; tail -4 logs/fleet-up.log
