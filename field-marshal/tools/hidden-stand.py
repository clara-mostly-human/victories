#!/usr/bin/env python3
"""How a fighter out of sight moves by how the two stand to each other: fits the numbers behind the habits' weights in
crates/engine/data/unseen-columns-21.f32 (how much the habits count, then `COMES` of crates/engine/src/unseen.rs).

    hidstep LIST GAMES WEIGHTS.f32 WORTH > turns.tsv        (crates/engine/src/bin/hidstep.rs, WEIGHTS without the numbers fitted here)
    hidden-stand.py FIT.tsv TEST.tsv WEIGHTS.f32 OUT.f32

Prints the log loss of a move on TEST: the habits as they are, with the stand, and with what each move brings it by the settled tables too.
"""
import sys

import numpy as np

STAND = ("", " x lead", " x its power", " x our power", " x our dash spent", " x first 3")
NAMES = ["habit"] + [does + by for does in ("nearer", "sight", "dash") for by in STAND] + ["gain"]


def table(path):
    rows = [line.rstrip("\n").split("\t") for line in open(path)]
    x, off, made = np.zeros((len(rows), 17, len(NAMES))), np.ones((len(rows), 17), bool), np.zeros(len(rows), int)
    for i, r in enumerate(rows):
        m = np.array([[float(v) for v in c.split(",")] for c in r[13:]])
        n, stand = len(m), [1.0] + [float(v) for v in r[12].split(",")]
        off[i, :n] = False
        x[i, :n, 0], x[i, :n, 19] = np.log(np.maximum(m[:, 1], 1e-5)), m[:, 2] - m[:, 2].mean()
        for k, does in enumerate((float(r[8]) - m[:, 3], m[:, 4], m[:, 0] > 8)):
            for j, s in enumerate(stand):
                x[i, :n, 1 + 6 * k + j] = does * s
        made[i] = list(m[:, 0]).index(float(r[9]))
    stands = np.array([[float(v) for v in r[12].split(",")] for r in rows])
    return x, off, made, np.array([int(r[2]) for r in rows]), stands


def odds(x, off, by):
    z = x @ by
    z[off] = -1e9
    p = np.exp(z - z.max(1, keepdims=True))
    return p / p.sum(1, keepdims=True)


def fit(x, off, made, columns, hold=3.0):
    """Newton's steps to the likeliest numbers, held to the habits as they are by `hold`."""
    x, k, rows = x[:, :, columns], len(columns), np.arange(len(made))
    start = np.eye(k)[0]
    by = start.copy()
    for _ in range(12):
        p = odds(x, off, by)
        mean = np.einsum("ij,ijk->ik", p, x)
        up = (x[rows, made] - mean).sum(0) - hold * (by - start)
        bend = (p[:, :, None] * x).reshape(-1, k).T @ x.reshape(-1, k) - mean.T @ mean + hold * np.eye(k)
        by = by + np.linalg.solve(bend, up)
    return by


def main():
    fits, test = table(sys.argv[1]), table(sys.argv[2])
    x, off, made, since, stand = test

    def tell(name, columns, by):
        loss = -np.log(np.maximum(odds(x[:, :, columns], off, by)[np.arange(len(made)), made], 1e-12))
        parts = {"all": since > 0, "first 5": since <= 5, "its power": stand[:, 1] > 0, "lead over 20": stand[:, 0] > 0.4}
        print(name + ": " + ", ".join(f"{k} {loss[v].mean():.4f}" for k, v in parts.items()))

    tell("habits as they are", [0], np.ones(1))
    for name, columns in (("with the stand", list(range(19))), ("with the gain too", list(range(20)))):
        by = fit(*fits[:3], columns)
        tell(name, columns, by)
        print("  " + ", ".join(f"{NAMES[k]} {v:+.2f}" for k, v in zip(columns, by)))
        if len(columns) == 19:
            open(sys.argv[4], "wb").write(open(sys.argv[3], "rb").read() + by.astype("<f4").tobytes())


if __name__ == "__main__":
    main()
