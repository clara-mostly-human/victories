#!/bin/zsh
# build-engine.sh: the check and the timing of the Neural Engine route, copied to bin-engine-test and bin-engine
cd /Users/me/Projects/victris/split/gpu-new/repo/field-marshal; export PATH=$HOME/.cargo/bin:$PATH; S=/Users/me/Projects/victris/split; O=$S/out/engine-build.txt
CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=8 cargo build --release --offline -p victris-gpusearch --example engine --example beside --test engine --target-dir $S/target-new --message-format=json-render-diagnostics > $O.json 2> $O; R=$?
grep -E "^(error|warning)" -A9 $O | head -40; echo rc $R; [ $R = 0 ] || exit 1
python3 - $O.json $S <<'P'
import json,sys,shutil,os
for l in open(sys.argv[1]):
    j=json.loads(l)
    if j.get("executable") and j["target"]["name"] in ("engine","beside"):
        to=sys.argv[2]+("/bin-engine-test" if j["target"]["kind"]==["test"] else "/bin-"+j["target"]["name"])
        if os.path.exists(to): os.remove(to)
        shutil.copy(j["executable"],to); print(to)
P
