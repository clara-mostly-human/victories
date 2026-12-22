// What is known of one position two ticks from the end, used in others (bot/src/mill/holds.rs is the same for
// longer games, and says why it holds): "one side gets no more than so much" as shown in one position is true in
// every other with both on the same tiles where that side is no better off: ready no sooner, the other no later, no
// more of its own in the air on the tiles the answer rests on, and no less of the other's.

constant uint HOLD_BITS = 19;
constant uint HOLDS_EACH = 8;      // places a position can take
constant uint SHOTS_HELD = 6;             // shots of a side; with more nothing is kept

struct GHold {
    ulong id;                      // the position and the side held down; 0: none
    ulong sum;                     // of all the rest: one half written is none
    ulong on[2];                   // the tiles it rests on, as they are on the map, x and y by 8
    ulong wait;                    // `GPlace::wait`; bit 63: the other can lose all it has
    float2 v;                      // the side gets no more than this
    // what the side has in the air on the tiles, what of it can meet the other, and what of the other's can meet it
    // (0: no more)
    ulong against[SHOTS_HELD], meets[SHOTS_HELD], with[SHOTS_HELD];
};
static_assert(sizeof(GHold) == 192, "GHold");
struct GPlace {                    // a position as they are held against it, by side: 0 is the seat its worth is for
    ulong id[2];
    ulong wait[2];                 // 4 bits each: how long it need not wait for a thing, how long the other has to
    ulong all[2][SHOTS_HELD];             // its shots, 0: no more
    uint near;                     // which can meet the other: 8 bits a side
    uint can;                      // by side: bit 0, it can lose all it has, 2, get to a health pad, 4, still fire
    float2 proof;                  // (`GTHead::holds` = 2: what it was known to be held to, and 1 + the side in `side`)
    uint side, pad;
};
static_assert(sizeof(GPlace) == 152, "GPlace");

inline uint tile8(int x, int y) { return ((uint)y & 7) << 3 | ((uint)x & 7); }
inline void stir(thread ulong& h, ulong v) {
    h = (h ^ v) * 0x9E3779B97F4A7C15UL;
    h ^= h >> 29;
    h *= 0xBF58476D1CE4E5B9UL;
    h ^= h >> 32;
}
// A number for what a shot does on those tiles in the two ticks; 0: nothing.
template <typename W> inline ulong shot_on(W w, ulong on0, ulong on1) {
    ulong h = 0;
    for (int e = 0; e < w.n; e++) {
        int x = w.on[2 * e], y = w.on[2 * e + 1];
        if (((on0 >> tile8(x, y)) & 1) != 0) stir(h, (ulong)x | (ulong)y << 8 | 1UL << 16);
    }
    for (int e = 0; e < w.m && w.kept != 0; e++) {
        int x = w.then[2 * e], y = w.then[2 * e + 1];
        if (((on1 >> tile8(x, y)) & 1) != 0) stir(h, (ulong)x | (ulong)y << 8 | 2UL << 16);
    }
    if (h == 0) return 0;
    stir(h, (ulong)(uint)w.damage);
    return h | 1;
}
inline ulong hold_sum(thread const GHold& h) {
    ulong s = as_type<ulong>(h.v);
    stir(s, h.on[0]);
    stir(s, h.on[1]);
    stir(s, h.wait);
    for (uint j = 0; j < SHOTS_HELD; j++) {
        stir(s, h.against[j]);
        stir(s, h.meets[j]);
        stir(s, h.with[j]);
    }
    return s;
}
// How many of `a` are not in `b`.
inline uint beyond(thread const ulong* a, thread const ulong* b) {
    uint used = 0, n = 0;
    for (uint i = 0; i < SHOTS_HELD && a[i] != 0; i++) {
        bool there = false;
        for (uint j = 0; j < SHOTS_HELD && !there; j++) {
            if (b[j] != a[i] || ((used >> j) & 1) != 0) continue;
            used |= 1u << j;
            there = true;
        }
        n += there ? 0 : 1;
    }
    return n;
}
inline void near_of(thread const GPlace& q, uint z, thread ulong* l) {
    uint n = 0;
    for (uint j = 0; j < SHOTS_HELD; j++) {
        l[j] = 0;
        if (((q.near >> (8 * z + j)) & 1) != 0) l[n++] = q.all[z][j];
    }
}
inline uint hold_at(ulong id) { return (uint)((id * 0x9E3779B97F4A7C15UL) >> (64 - HOLD_BITS)) & ~(HOLDS_EACH - 1); }

// The least side `z` is known to be held to there, if that is less than `least`, and the tiles that rests on.
// (`ways`: its shots. `more`: as many as it can have fired in the solve: the room left where tiles are left out is
// for no more hits than that.)
inline bool held_to(device const GHold* holds, thread const GPlace& q, thread const GWay* ways, uint n, uint seat, uint z, uint more, thread dd& least, thread ulong* on) {
    const ulong G = 0x888888888888UL;
    bool any = false;
    uint o = 1 - z, at = hold_at(q.id[z]);
    ulong mine[SHOTS_HELD], theirs[SHOTS_HELD];
    near_of(q, z, mine);
    near_of(q, o, theirs);
    bool dies = ((q.can >> z) & 1) != 0, heals = ((q.can >> (2 + z)) & 1) != 0, his = ((q.can >> (2 + o)) & 1) != 0, fires = ((q.can >> (4 + z)) & 1) != 0;
    for (uint k = 0; k < HOLDS_EACH; k++) {
        if (holds[at + k].id != q.id[z]) continue;
        GHold h = holds[at + k];
        if (h.id != q.id[z] || h.sum != hold_sum(h) || !dd_lt(dd{h.v.x, h.v.y}, least)) continue;
        if ((((h.wait | G) - q.wait[z]) & G) != G) continue;
        // (more in the air against it can end the game sooner, and with it what the other would still have got from a
        // pad)
        ulong all[SHOTS_HELD];
        for (uint j = 0; j < SHOTS_HELD; j++) all[j] = q.all[o][j];
        if (beyond(h.with, all) != 0 || (dies && his && beyond(theirs, h.with) != 0)) continue;
        if (beyond(mine, h.meets) > (fires ? 0 : more)) continue;
        ulong now[SHOTS_HELD] = {0, 0, 0, 0, 0, 0};
        uint m = 0, had = 0;
        for (uint j = 0; j < n; j++) {
            if ((uint)ways[j].owner != seat) continue;
            ulong s = shot_on<thread const GWay&>(ways[j], h.on[0], h.on[1]);
            if (s != 0 && m < SHOTS_HELD) now[m++] = s;
        }
        while (had < SHOTS_HELD && h.against[had] != 0) had++;
        if (beyond(now, h.against) != 0 || (m != had && (h.wait >> 63) != 0 && heals)) continue;
        least = dd{h.v.x, h.v.y};
        on[0] = h.on[0];
        on[1] = h.on[1];
        any = true;
    }
    return any;
}

// Side `z` gets no more than `v` there, resting on those tiles.
inline void hold_put(device GHold* holds, thread const GPlace& q, device const GWay* ways, uint n, uint seat, uint z, float2 v, ulong on0, ulong on1) {
    GHold h;
    h.id = q.id[z];
    h.on[0] = on0;
    h.on[1] = on1;
    h.wait = q.wait[z] | (ulong)((q.can >> (1 - z)) & 1) << 63;
    h.v = v;
    near_of(q, z, h.meets);
    near_of(q, 1 - z, h.with);
    uint m = 0;
    for (uint j = 0; j < SHOTS_HELD; j++) h.against[j] = 0;
    for (uint j = 0; j < n; j++) {
        if ((uint)ways[j].owner != seat) continue;
        ulong s = shot_on<device const GWay&>(ways[j], on0, on1);
        if (s != 0 && m < SHOTS_HELD) h.against[m++] = s;
    }
    h.sum = hold_sum(h);
    // (the same once more, for a lower number; else a place nobody has, else anybody's)
    uint at = hold_at(h.id), to = (uint)(h.sum >> 40) & (HOLDS_EACH - 1);
    bool free = false;
    for (uint k = 0; k < HOLDS_EACH; k++) {
        ulong id = holds[at + k].id;
        if (id == 0 && !free) {
            free = true;
            to = k;
        }
        if (id != h.id) continue;
        GHold e = holds[at + k];
        if (e.wait != h.wait || e.sum != hold_sum(e)) continue;
        bool same = true;
        for (uint j = 0; j < SHOTS_HELD; j++) same = same && e.meets[j] == h.meets[j] && e.with[j] == h.with[j];
        if (!same) continue;
        if (!dd_lt(dd{v.x, v.y}, dd{e.v.x, e.v.y})) return;
        to = k;
        break;
    }
    holds[at + to] = h;
}
