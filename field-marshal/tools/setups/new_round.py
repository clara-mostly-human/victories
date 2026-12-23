"""The next lot of ladder games: its positions that were never solved, ready for the solver.

    python3 new_round.py MAP SET GAMES-TO-TAKE     (REPO, GAMES, HITREAD as in README.md)

Takes the newest games of MAP in origin/corpus that lie in no folder of GAMES yet, writes them to GAMES/SET-MAP, their ticks to
ticks-SET-MAP.jsonl, the different positions within 7 tiles to keys-SET-MAP.jsonl and sit-SET-MAP.jsonl. Afterwards
`SET=SET- KNOWN=.. placeg.py` says how many of the winning ones a known setup catches, and leaves the others for `mkred.py`.
"""
import glob
import gzip
import json
import os
import random
import subprocess
import sys

REPO, GAMES, HITREAD = (os.environ.get(k, d) for k, d in (("REPO", "."), ("GAMES", "games"), ("HITREAD", "hitread")))


def git(*args):
    return subprocess.run(["git", "-C", REPO, *args], capture_output=True, text=True, check=True).stdout


def pull(game_map, folder, wanted):
    """Writes the newest `wanted` games nobody has read yet into `folder`."""
    replays = {path.split("/")[-1].split(".")[0]: path for path in git("ls-tree", "-r", "--name-only", "origin/corpus").splitlines() if path.endswith(".gz")}
    taken = {os.path.basename(p).split(".")[0] for p in glob.glob(f"{GAMES}/**/*.jsonl", recursive=True)}
    games = []
    for line in git("show", "origin/corpus:index.jsonl").splitlines():
        v = json.loads(line)
        if v["map"] == game_map and v["id"] in replays and v["id"] not in taken and v["started"] >= "2026-11-26":  # the present pick-up rules
            games.append((v["started"], v["id"]))
    games = sorted(games)[-wanted:]
    os.makedirs(folder)
    with subprocess.Popen(["git", "-C", REPO, "cat-file", "--batch"], stdin=subprocess.PIPE, stdout=subprocess.PIPE) as cat:
        for _, game in games:
            cat.stdin.write(f"origin/corpus:{replays[game]}\n".encode())
            cat.stdin.flush()
            size = int(cat.stdout.readline().split()[2])
            packed = cat.stdout.read(size)
            cat.stdout.read(1)
            with open(f"{folder}/{game}.jsonl", "wb") as out:
                out.write(gzip.decompress(packed))
        cat.stdin.close()
    return games


def positions(game_map, name):
    from mk import fighters, key, load

    near, cap = 7, 5
    ticks, _, _ = load(f"ticks-{name}.jsonl")
    keys = set()
    for tick in ticks.values():
        a, b = tick["f"]
        if max(abs(a[0] - b[0]), abs(a[1] - b[1])) <= near:
            keys.add(min(key(a, b, cap), key(b, a, cap)))
    solved = set()
    for path in glob.glob(f"keys-*{game_map}.jsonl") + (["keys-all.jsonl", "keys-more.jsonl", "keys-own.jsonl"] if game_map == "columns-21" else []):
        with open(path) as lines:
            solved.update(tuple(json.loads(line)["k"]) for line in lines)
    new = sorted(keys - solved)
    random.seed(2)
    random.shuffle(new)
    letter = name[:-len(game_map)].strip("-") + game_map[0]
    with open(f"keys-{name}.jsonl", "w") as out:
        for i, k in enumerate(new):
            out.write(json.dumps({"id": f"{letter}{i}", "k": k, "f": fighters(k, cap)}) + "\n")
    return len(ticks), len(keys), len(new)


def main():
    game_map, lot, wanted = sys.argv[1], sys.argv[2], int(sys.argv[3])
    name = f"{lot}-{game_map}"
    folder = f"{GAMES}/{name}"
    games = pull(game_map, folder, wanted)
    with open(f"ticks-{name}.jsonl", "w") as out:
        subprocess.run([HITREAD], input="\n".join(sorted(glob.glob(f"{folder}/*.jsonl"))) + "\n", text=True, stdout=out, check=True)
    ticks, different, new = positions(game_map, name)
    with open(f"keys-{name}.jsonl") as keys, open(f"sit-{name}.jsonl", "w") as out:
        subprocess.run([HITREAD, "--clean", "--map", game_map], stdin=keys, stdout=out, check=True)
    print(f"{game_map}: {len(games)} games from {games[0][0]} to {games[-1][0]}, {ticks} ticks, {different} positions, {new} never solved")


if __name__ == "__main__":
    main()
