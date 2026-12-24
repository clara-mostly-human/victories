#!/bin/sh
# The brain of foot-soldier on the Air, v37 (5796bb4ba): new core loop, new clock rule, network 90 on the open map, explore and track rules. Only 192.168.1.X (the mini) may connect. No token here, and none is needed.
# The way back: ../trees-build/start-brain.sh (v36, 6945e4ea7)
cd "$(dirname "$0")" || exit 1
mkdir -p logs/brain logs/foot-soldier
exec caffeinate -is python3 -I ../whole-air/link/brain_server.py --allow 192.168.1.X --port 8795 --log-dir logs/brain -- \
  field-marshal/target/release/marshal --bot foot-soldier --version v37 --playbooks air-explore-playbook.json --log-dir logs/foot-soldier --stdio
