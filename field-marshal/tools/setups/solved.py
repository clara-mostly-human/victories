"""Reading a solved position's list of 17 moves (stand, 8 steps, 8 dashes) for a real turn: the solver writes them for the key's mirror image."""

WAYS = [(0, -1), (1, -1), (1, 0), (1, 1), (0, 1), (-1, 1), (-1, 0), (-1, -1)]
LAST = 20  # the maps' last row and column


def mirrors(a, b):
    """How the position with `a` first is turned for its key: (left and right swapped, top and bottom swapped)."""
    best = None
    for across in (0, 1):
        for down in (0, 1):
            x, y = ((LAST - p[0] if across else p[0], LAST - p[1] if down else p[1]) for p in (a, b))
            order = (x[1], x[0], y[1], y[0])
            if best is None or order < best[0]:
                best = (order, across, down)
    return best[1:]


def turn(move, mirror):
    """A real move's place in the list."""
    if move == 0:
        return 0
    start = 1 if move < 9 else 9
    dx, dy = WAYS[move - start]
    return start + WAYS.index((-dx if mirror[0] else dx, -dy if mirror[1] else dy))
