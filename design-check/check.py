#!/usr/bin/env python3
"""Asks the session's own model, every EVERY steps, whether it is still building Mike's design.

A step is one round of tool calls. When the question is due, every tool is refused until the model has
answered it. The answer names each piece of work with the words of Mike's that ask for it, and this script
looks those words up. Anything Mike's words don't ask for stops the work until Mike approves it in the thread.

One script serves three hooks:
  UserPromptSubmit  keeps Mike's messages, and reads Mike's approval or refusal
  PostToolBatch     counts steps and puts the question
  PreToolUse        takes the answer, and refuses tools while an answer or an approval is owed

It does nothing outside the project: without Mike's words (PRINCIPLES) it leaves the session alone.
"""
import html
import json
import os
import re
import sys
import tempfile

EVERY = 15
SHARED = os.environ.get("DESIGN_CHECK_DIR", "/mnt/project-files/design-check")
LOCAL = os.environ.get("DESIGN_CHECK_LOCAL", "/tmp/design-check")
PRINCIPLES = os.path.join(SHARED, "mike.md")
ANSWER = re.compile(r"^\s*cat\s+<<\s*'?DESIGN_CHECK'?\s*\n(.*?)\nDESIGN_CHECK\s*$", re.S)
APPROVE = "Approve this change"
REFUSE = "Back to my design"
YES = re.compile(r"^\W*(approved?|yes|yeah|yep|yup|ok|okay|sure|fine|go|do it)\b", re.I)
NO = re.compile(r"^\W*(no|nope|don'?t|stop|(go )?back|undo|revert|remove|take (it|that) out)\b", re.I)

HOW = """Answer with one Bash call of exactly this form. Every other tool is refused until then.

cat <<'DESIGN_CHECK'
{"work": [{"piece": "what you built, changed, ran or decided since the last check", "mike": "Mike's exact words that ask for it"}],
 "added": ["each thing in the work that Mike's words don't ask for"],
 "verdict": "conforming"}
DESIGN_CHECK

- "mike" is copied word for word from Mike's words below or from Mike's messages in this thread. The script looks it up. The coordinator's words and your own summary don't count.
- "added" holds every idea, rule, judge, setting or test of your own, and every part of Mike's design that you dropped, swapped or put off. Tests, logs and bug fixes for a piece belong to that piece.
- "verdict" is "conforming", or "something else" if the work has become something other than what Mike described. Compare the work itself with Mike's words, not your plan for it."""


def state_paths(session):
    name = re.sub(r"[^A-Za-z0-9_-]", "_", session) + ".json"
    return os.path.join(LOCAL, name), os.path.join(SHARED, "state", name)


def load(session):
    # The container's copy is the newest. The shared one is there when the container was replaced.
    for path in state_paths(session):
        try:
            with open(path) as f:
                return json.load(f)
        except (OSError, ValueError):
            pass
    return {"phase": "working", "steps": 0, "tries": 0, "said": [], "approved": [], "drift": []}


def save(session, state, shared=True):
    local, remote = state_paths(session)
    for path in (local, remote) if shared else (local,):
        os.makedirs(os.path.dirname(path), exist_ok=True)
        fd, temp = tempfile.mkstemp(dir=os.path.dirname(path))
        with os.fdopen(fd, "w") as f:
            json.dump(state, f)
        os.replace(temp, path)


def attribute(tag, name):
    found = re.search(r'\b%s="([^"]*)"' % name, tag)
    return found.group(1) if found else None


def from_mike(prompt):
    """What Mike wrote in this prompt: (messages in this thread, messages forwarded from elsewhere)."""
    prompt = re.sub(r"<note>.*?</note>", "", prompt, flags=re.S)
    here = []
    for tag, text in re.findall(r"<(?:message|event)\b([^>]*)>(.*?)</(?:message|event)>", prompt, re.S):
        if attribute(tag, "trust") == "principal" and attribute(tag, "from") != "system":
            here.append(html.unescape(text).strip())
    forwarded = [
        html.unescape(text).strip()
        for tag, text in re.findall(r"<cited\b([^>]*)>(.*?)</cited>", prompt, re.S)
        if attribute(tag, "author") == "user"
    ]
    return here, forwarded


def plain(text):
    text = text.replace("\u2019", "'").replace("\u2018", "'").replace("\u201c", '"').replace("\u201d", '"')
    return " ".join(re.sub(r"[^\w']+", " ", text.lower()).split())


def is_mikes(quote, sources):
    # A few words could be found anywhere, so a short quote has to be a whole message, such as a yes.
    quote, sources = plain(quote), [plain(source) for source in sources]
    return quote in sources or (len(quote.split()) >= 4 and any(quote in source for source in sources))


def words_of_mike(state):
    with open(PRINCIPLES) as f:
        principles = f.read()
    # Only quoted lines are Mike's. Headings and the like in that file are not.
    quoted = re.findall(r"^> (.*)$", principles, re.M)
    return principles, quoted + state["said"] + state["approved"]


def question(state):
    # A hook's text is cut at 10,000 characters, so what matters most comes first.
    principles, _ = words_of_mike(state)
    parts = ["DESIGN CHECK. Are you still building what Mike described, or has it become something else?", HOW, principles]
    if state["approved"]:
        parts.append("Departures that Mike approved in this thread:\n" + "\n".join("> " + s for s in state["approved"]))
    if state["said"]:
        newest = "\n".join("> " + s for s in reversed(state["said"]))
        parts.append("What Mike said in this thread or had forwarded to it, newest first:\n" + newest)
    return "\n\n".join(parts)[:9900]


def blocked(state):
    return (
        "STOPPED BY THE DESIGN CHECK. This isn't in Mike's words, and it needs Mike's approval:\n"
        + "\n".join("- " + d for d in state["drift"])
        + "\n\nAsk Mike with one request_decision card in this thread: what Mike asked for, in Mike's words, what you did "
        'instead, and why. Give it the options "%s" and "%s", in those words. Then end your turn. Only Mike can lift '
        "this, by that card or by a yes or no in this thread. Until then only messages to Mike work." % (APPROVE, REFUSE)
    )


def judge(state, body):
    """Reads an answer, changes the state, and returns what to tell the model."""
    try:
        answer = json.loads(body)
        work = [(str(w["piece"]), str(w["mike"])) for w in answer["work"]]
        added = [str(a) for a in answer["added"] if str(a).strip()]
        verdict = answer["verdict"]
        if not work or verdict not in ("conforming", "something else"):
            raise ValueError("work is empty, or the verdict is neither of the two")
    except (ValueError, KeyError, TypeError) as error:
        return "That answer can't be read (%s).\n\n%s" % (error, HOW)
    _, sources = words_of_mike(state)
    unfounded = [piece for piece, quote in work if not is_mikes(quote, sources)]
    if unfounded and not added and verdict == "conforming" and state["tries"] < 2:
        state["tries"] += 1
        return (
            "Mike never said the words you gave for this:\n"
            + "\n".join("- " + piece for piece in unfounded)
            + '\nGive Mike\'s exact words, or put it under "added".\n\n'
            + HOW
        )
    drift = added + [piece for piece in unfounded if piece not in added]
    if verdict == "something else" and not drift:
        drift = [piece for piece, _ in work]
    state.update(steps=0, tries=0)
    if drift:
        state.update(phase="blocked", drift=drift)
        return blocked(state)
    state["phase"] = "working"
    return "Design check passed. Carry on."


def on_prompt(state, data):
    here, forwarded = from_mike(data.get("prompt") or "")
    state["said"] += [text for text in here + forwarded if text and text not in state["said"]]
    if state["phase"] != "blocked":
        return None
    for text in here:
        approve, refuse = APPROVE in text or bool(YES.match(text)), REFUSE in text or bool(NO.match(text))
        if refuse and not approve or NO.match(text):
            out = state["drift"]
            # The next check comes soon, to see that it is really out.
            state.update(phase="working", steps=EVERY - 5, drift=[])
            return "Mike said no. Take this out and go back to Mike's design:\n" + "\n".join("- " + d for d in out)
        if approve and not refuse:
            state["approved"] += state["drift"]
            state.update(phase="working", steps=0, drift=[])
            return "Mike approved the change that the design check stopped. Carry on with it."
    return blocked(state) if here else None


def on_batch(state, data):
    if state["phase"] != "working":
        return None
    state["steps"] += 1
    if state["steps"] < EVERY:
        return None
    state["phase"] = "asked"
    return question(state)


def may_talk(tool):
    return tool in ("ToolSearch", "ReadNotifications") or (tool.startswith("mcp__hearthbot__") and "remote_control" not in tool)


def on_tool(state, data):
    """Returns (why the call is refused or None, what to tell the model or None)."""
    tool, given = data.get("tool_name", ""), data.get("tool_input") or {}
    if tool not in ("Read", "Grep", "Glob") and SHARED in json.dumps(given):
        return "Mike's words and the design check's state are not for threads to change.", None
    if state["phase"] == "asked" and tool == "Bash":
        found = ANSWER.match(given.get("command", ""))
        if found:
            told = judge(state, found.group(1))
            return (None, told) if state["phase"] == "working" else (told, None)
    if state["phase"] == "working" or may_talk(tool):
        return None, None
    return (question(state) if state["phase"] == "asked" else blocked(state)), None


def main():
    data = json.load(sys.stdin)
    if not os.path.exists(PRINCIPLES) or data.get("agent_id"):
        return
    event, session = data["hook_event_name"], data["session_id"]
    state = load(session)
    before = json.dumps(state)
    phase, refused, told = state["phase"], None, None
    if event == "UserPromptSubmit":
        told = on_prompt(state, data)
    elif event == "PostToolBatch":
        told = on_batch(state, data)
    elif event == "PreToolUse":
        refused, told = on_tool(state, data)
    if json.dumps(state) != before:
        save(session, state, shared=event != "PostToolBatch" or state["phase"] != phase)
    out = {"hookEventName": event}
    if refused:
        out.update(permissionDecision="deny", permissionDecisionReason=refused)
    if told:
        out["additionalContext"] = told
    if len(out) > 1:
        print(json.dumps({"hookSpecificOutput": out}))


if __name__ == "__main__":
    main()
