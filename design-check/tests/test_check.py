"""Runs check.py the way Claude Code does: one process per round of tool calls, JSON in, JSON out."""
import json
import os
import subprocess
import sys
import tempfile
import unittest

CHECK = os.path.join(os.path.dirname(__file__), "..", "check.py")


class Check(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        self.addCleanup(self.dir.cleanup)
        self.words = os.path.join(self.dir.name, "mike.md")
        with open(self.words, "w") as f:
            f.write("> Find these setups 20 ticks deep\n")

    def step(self, **data):
        env = dict(os.environ, DESIGN_CHECK_WORDS=self.words, DESIGN_CHECK_COUNTS=os.path.join(self.dir.name, "counts"))
        given = json.dumps(dict({"session_id": "s1"}, **data))
        ran = subprocess.run([sys.executable, "-I", CHECK], input=given, env=env, capture_output=True, text=True)
        self.assertEqual((ran.returncode, ran.stderr), (0, ""))
        return ran.stdout

    def test_asks_every_fifteen_steps_with_mikes_words(self):
        said = [self.step() for _ in range(30)]
        self.assertEqual([i + 1 for i, s in enumerate(said) if s], [15, 30])
        self.assertIn("20 ticks deep", json.loads(said[14])["hookSpecificOutput"]["additionalContext"])

    def test_leaves_other_projects_and_helpers_alone(self):
        self.assertFalse(any(self.step(agent_id="a1") for _ in range(15)))
        os.remove(self.words)
        self.assertFalse(any(self.step() for _ in range(15)))


if __name__ == "__main__":
    unittest.main()
