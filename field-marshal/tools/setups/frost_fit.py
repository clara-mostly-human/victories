#!/usr/bin/env python3
"""A formula for what a ready frost adds, fitted to the solved frost turns, for turns that are not in MAP-frost.jsonl.

  frost_fit.py OUT.json MAP-frost.jsonl MAP.json [OTHER-frost.jsonl OTHER.json]..

MAP.json: the map from crates/engine/data. Other maps' turns help a map that has few of its own: its own count OWN times as much.
Needs scikit-learn. How far it is off is measured on the map's own turns, each left out of the fit that judges it.
OUT.json: {"features", "base", "rate", "trees", "examples", "off_by", ...}. A tree is a list of nodes [feature, threshold, left, right, value]:
start at node 0, go left when x[feature] <= threshold, else right, until feature is -1. adds = base + rate * sum of the leaves' values.
Only for turns in which the other is stunned, has just dashed, or needs 7 or more ticks to its next dash, within 7 tiles and in sight.
"""
import json, sys
import numpy as np
from sklearn.ensemble import GradientBoostingRegressor
from sklearn.model_selection import KFold

NAMES = ["just_used", "stunned", "held", "far", "near", "free3", "free5",
         "me_step", "me_dash", "me_gun", "me_push", "them_step", "them_dash", "them_gun", "them_push", "them_frost"]


def free(tiles, x, y, r):
    """tiles without a wall in the square of radius r around x, y"""
    return sum(0 <= x + i < len(tiles[0]) and 0 <= y + j < len(tiles) and tiles[y + j][x + i] == "."
               for i in range(-r, r + 1) for j in range(-r, r + 1))


def features(tiles, line):
    w, t = line["waits"]["me"], line["waits"]["them"]
    x, y = line["them"]
    dx, dy = abs(x - line["me"][0]), abs(y - line["me"][1])
    return [float(v) for v in (
        line["their_dash"] == "just used", line["their_dash"] == "stunned", line["they_are_held"], max(dx, dy), min(dx, dy),
        free(tiles, x, y, 1), free(tiles, x, y, 2),
        w["step"], w["dash"], w["gun"], w["push"], t["step"], t["dash"], t["gun"], t["push"], t["frost"])]


def value(fit, x):
    s = fit["base"]
    for tree in fit["trees"]:
        n = tree[0]
        while n[0] >= 0:
            n = tree[n[2] if x[n[0]] <= n[1] else n[3]]
        s += fit["rate"] * n[4]
    return s


OWN = 5


def read(lines_file, map_file):
    lines = [json.loads(l) for l in open(lines_file)]
    with open(map_file) as f:
        tiles = json.load(f)["tiles"]
    return lines, np.array([features(tiles, l) for l in lines]), np.array([l["adds"] for l in lines])


def fresh():
    return GradientBoostingRegressor(n_estimators=200, max_depth=4, learning_rate=0.05, min_samples_leaf=10, subsample=0.7, random_state=0)


def main():
    lines, x, y = read(sys.argv[2], sys.argv[3])
    others = [read(*sys.argv[i:i + 2])[1:] for i in range(4, len(sys.argv), 2)]
    w = np.array([l["real_turns"] for l in lines], float)

    def fitted(own):
        own_weight = float(OWN) if others else 1.0
        return fresh().fit(np.vstack([x[own]] + [o[0] for o in others]), np.concatenate([y[own]] + [o[1] for o in others]),
                           sample_weight=np.concatenate([np.full(len(own), own_weight)] + [np.ones(len(o[1])) for o in others]))

    held_out = np.zeros(len(y))
    for learn, judge in KFold(10, shuffle=True, random_state=1).split(x):
        held_out[judge] = fitted(learn).predict(x[judge])
    off = np.abs(held_out - y)
    model = fitted(np.arange(len(y)))
    trees = []
    for m in model.estimators_[:, 0]:
        t = m.tree_
        # the fitted trees compare 32-bit numbers; all features are whole numbers, so the thresholds are safe as they are
        trees.append([[int(t.feature[i]) if t.children_left[i] >= 0 else -1, float(t.threshold[i]), int(t.children_left[i]),
                       int(t.children_right[i]), round(float(t.value[i][0][0]), 5)] for i in range(t.node_count)])
    fit = {"features": NAMES, "base": float(model.init_.constant_[0][0]), "rate": model.learning_rate, "trees": trees, "lines": len(lines), "lines_of_other_maps": sum(len(o[1]) for o in others),
           "off_by": round(float(off.mean()), 2), "off_by_real_turns": round(float((off * w).sum() / w.sum()), 2),
           "says_5_or_more_rightly": round(float(((held_out >= 5) == (y >= 5)).mean()), 3)}
    mine = np.array([value(fit, r) for r in x])
    assert np.abs(mine - model.predict(x)).max() < 0.01
    fit["examples"] = [{"id": lines[i]["id"], "x": x[i].tolist(), "adds": round(float(mine[i]), 3)} for i in range(0, len(lines), max(1, len(lines) // 40))]
    with open(sys.argv[1], "w") as f:
        json.dump(fit, f, separators=(",", ":"))
    print({k: v for k, v in fit.items() if k not in ("trees", "examples", "features")}, "largest difference to the model", np.abs(mine - model.predict(x)).max())


if __name__ == "__main__":
    main()
