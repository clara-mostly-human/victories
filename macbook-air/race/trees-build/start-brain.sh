#!/bin/sh
# The brain of foot-soldier on the Air, one tree with groups (6945e4ea7). Only 192.168.1.X (the mini) may connect. No token here, and none is needed.
cd "$(dirname "$0")" || exit 1
mkdir -p logs/brain logs/foot-soldier
exec caffeinate -is python3 -I ../whole-air/link/brain_server.py --allow 192.168.1.X --port 8795 --log-dir logs/brain -- \
  field-marshal/target/release/marshal --bot foot-soldier --version v32 --playbooks air-open-playbook.json --log-dir logs/foot-soldier --stdio
