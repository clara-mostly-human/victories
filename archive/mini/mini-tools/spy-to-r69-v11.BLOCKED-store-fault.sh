echo "blocked: r69 has the full-store fault; wait for the fixed commit" ; exit 1
cd /Volumes/Projects/victris && cp fleet/playbooks/spy-master.v11.json fleet/playbooks/spy-master.json && data/bin/fleet deploy spy-master r69-86bffad --version v11 --force "v11: engine 86bffad8d (leak fixed), nets big-gpu-v11b, way 2w2048n512 in 1,200,000: $1"
