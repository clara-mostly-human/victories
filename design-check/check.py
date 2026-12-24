#!/usr/bin/env python3
"""Every 15 steps, shows the session Mike's design and asks whether it is still building that.

Runs after each round of tool calls (PostToolBatch). In a session without Mike's words it does nothing.
"""
import json
import os
import sys

EVERY = 15
WORDS = os.environ.get("DESIGN_CHECK_WORDS", "/mnt/project-files/design-check/mike.md")
COUNTS = os.environ.get("DESIGN_CHECK_COUNTS", "/tmp/design-check")
ASK = """Design check. This is what Mike described, in Mike's words:

%s
Are you still building this, or have you decided on something else?
If you are still on it, carry on; there is nothing to report. If some part has become something else, tell Mike in plain words what Mike asked for and what you are doing instead, and wait for Mike's OK before you go on with that part."""


def main():
    data = json.load(sys.stdin)
    if not os.path.exists(WORDS) or data.get("agent_id"):
        return
    os.makedirs(COUNTS, exist_ok=True)
    path = os.path.join(COUNTS, os.path.basename(data["session_id"]))
    steps = 1 + (os.path.getsize(path) if os.path.exists(path) else 0)
    with open(path, "a") as count:
        count.write(".")
    if steps % EVERY == 0:
        with open(WORDS) as words:
            told = ASK % words.read()
        print(json.dumps({"hookSpecificOutput": {"hookEventName": "PostToolBatch", "additionalContext": told}}))


if __name__ == "__main__":
    main()
