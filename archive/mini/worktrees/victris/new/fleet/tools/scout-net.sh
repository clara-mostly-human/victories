#!/bin/zsh
# Puts a candidate set of nets on a ladder scout and reloads it cleanly. No token, no gateway restart.
#
#   fleet/tools/scout-net.sh <scout> <name> [<map>=<net.json> ...]
#
#   scout   shock-trooper (capped at 32 lines), quarter-master or spy-master
#   name    the candidate's name: letters, digits, '.', '_' and '-'. Its nets go to
#           data/scout-nets/<name>/ and every game is recorded with playbook "learned/<name>"
#           ("learned/<name>@32" on a capped scout), so `fleet stats --by playbook` splits them.
#   map=net arena-21, columns-21 or pillars-21. A map not given takes the live bots' net
#           (field-marshal/models/pv). An existing <name> with no map=net reuses its folder.
#
# Example: fleet/tools/scout-net.sh spy-master aw-n10 arena-21=data/az/scratch-aw/arena-w/n10.json
#
# The reload: `fleet stop` lets the scout finish its match and leave the queue, then, once its
# engine has detached, `fleet resume` starts a fresh engine that reads the new playbook and nets.
set -e
cd "$(dirname "$0")/../.."
root="$PWD"
scout="$1"; name="$2"; shift 2 || { sed -n 2,18p "$0"; exit 2; }
case "$scout" in shock-trooper|quarter-master|spy-master) ;; *) echo "not a scout: $scout" >&2; exit 2 ;; esac
[[ "$name" =~ '^[A-Za-z0-9._-]+$' ]] || { echo "bad name: $name" >&2; exit 2; }
dir="data/scout-nets/$name"
if [ $# -gt 0 ] || [ ! -d "$dir" ]; then
  mkdir -p "$dir.tmp"
  for m in arena-21 columns-21 pillars-21; do cp "field-marshal/models/pv/$m.json" "$dir.tmp/$m.json"; done
  for a in "$@"; do
    m="${a%%=*}"; f="${a#*=}"
    case "$m" in arena-21|columns-21|pillars-21) ;; *) echo "bad map: $m" >&2; rm -rf "$dir.tmp"; exit 2 ;; esac
    python3 -c "import json,sys; json.load(open(sys.argv[1]))" "$f" || { echo "not a net: $f" >&2; rm -rf "$dir.tmp"; exit 2; }
    cp "$f" "$dir.tmp/$m.json"
  done
  rm -rf "$dir"; mv "$dir.tmp" "$dir"
fi
shasum -a 256 "$dir"/*.json | awk '{print substr($1,1,12), $2}'
book="fleet/playbooks/$scout.json"
python3 - "$book" "$name" "$root/$dir" <<'EOF'
import json, sys
path, name, d = sys.argv[1:]
pb = json.load(open(path))
capped = pb["default"].get("tree_iters", 0) > 0
pb["default"]["name"] = f"learned/{name}" + (f"@{pb['default']['tree_iters']}" if capped else "")
pb["default"]["tree_pv_dir"] = d
open(path, "w").write(json.dumps(pb, indent=2) + "\n")
print("playbook", pb["default"]["name"], "->", d)
EOF
log="logs/$scout/$scout-$(date -u +%F).jsonl"
since=$(( $(date +%s) * 1000 ))
data/bin/fleet stop "$scout"
echo "waiting for $scout to finish its match (up to 15 min)"
for i in $(seq 1 180); do
  if [ -f "$log" ] && python3 - "$log" "$since" <<'EOF'
import json, sys
log, since = sys.argv[1], int(sys.argv[2])
for line in open(log):
    try: d = json.loads(line)
    except ValueError: continue
    if d.get("t") == "gateway_detach" and d.get("ts", 0) >= since: sys.exit(0)
sys.exit(1)
EOF
  then break; fi
  sleep 5
done
data/bin/fleet resume "$scout"
echo "$scout resumed on $name"
