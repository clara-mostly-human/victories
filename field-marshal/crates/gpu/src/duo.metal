// ---------------------------------------------------------------- whole games of two ticks
//
// A position two ticks from the end stays here from its first two turns to its worth. A round
// plays the lines waiting, works out the last ticks they lead to, and then, for each game whose
// lines are all known, solves the game between the turns in play and puts back on each side the
// turn that does best against it: its line waits for the next round. A trip has several rounds,
// and what is not done stays for the next trip. The CPU hears of the games that are done, of
// those it has to do itself (`hard`), and of last ticks it has to work out (`help`).

constant int DT = 32;       // turns in play, a side
constant int DS = 16;       // as many or fewer: the small games are solved in less room
constant int DP = 12;       // pages of a line
constant uint PAGE = 512;   // cells of a page
constant uint NO_PAGE = 0xFFFFFFFF;

struct GDuo {
    ulong key[2], other[2];
    uint n_on[2];
    atomic_uint wait;       // lines not known yet
    atomic_uint hard;
    uint on[2][DT];
    uint page[2][DT][DP];
    // the game between the turns in play, last solved: its worth, and of each side the turns
    // that are played, with their odds
    float2 v;
    uint n_mix[2];          // (n_mix[0] = 0: no answer)
    uint mix[2][DT];
    float2 odds[2][DT];
    uint chunk[2];          // where the best answers of each part of the lists go
    uint goal;              // 0: its worth is asked for; 1 + side: is it more than `cap` to them?
    atomic_uint chain;      // 0: the CPU's; else the kids of games of three ticks that wait for it
    float2 cap;
    atomic_uint live;       // it is one of those, and not done
    uint pic;               // the picture its key is of, plus one; 0: not known; bit 8: it is done, and
                            // `v` and `cap` are what it is worth at least and at most (`duo_why`); bit 9: it
                            // has a `GPlace`
};
static_assert(sizeof(GDuo) == 4192, "GDuo");
constant uint PART = 32;    // turns of a part
struct GPart {              // a part of a list, then the turn in it that does best
    float2 best;
    uint node, at;          // (at: its first turn, bit 31: theirs; then the turn, or NO_PAGE)
};
struct GPool {              // the pages nobody has
    atomic_uint n;
    uint pad[15];
    uint page[1];
};
struct GQueue {             // lines waiting: node | side << 24 | line << 25
    atomic_uint n;
    uint pad[15];
    uint line[1];
};
struct GDone {
    uint node;              // (bit 31: the CPU has to do it)
    uint top[2];            // the turns played most, as codes
    uint why;               // (4: it is no less than `lo` and no more than `hi`, about `v`)
    ulong v, lo, hi;
};
struct GHelp {
    ulong k[2], o[2];
    uint world_x, pad;
    GState s;
};
struct GHead {              // what a trip has to say
    atomic_uint n_done, n_help, n_again;
    uint waiting;           // lines left for the next trip
    uint cap_help, n_in, best[2];
    uint cells, lines, played, misses, ones, back_room, back_other, mixed, games, rounds, no_page;
    float slack;            // a turn left out may do better by so many hp
    atomic_uint born_done, born_hard;
    uint pad[10];
};
static_assert(sizeof(GHead) == 128, "GHead");

// ---- what games of three ticks (`trio.metal`) keep

constant uint TAG = 0x7FC0AAAA;       // a cell that is no worth: then `y` is its kid's number, or
constant uint TNEW = 0xFFFFFFFF;      // nobody asked for it, or
constant uint TON_WAY = 0xFFFFFFFE;   // it is asked for
constant float FAR = 1e6f;            // no worth is that far from 0
struct GTrio {
    ulong key[2], other[2];
    uint n_on[2];
    atomic_uint wait;       // parts and answers on their way
    atomic_uint hard;       // why the CPU has to do it
    uint on[2][DT];
    uint page[2][DT][DP];
    uint node, ask;         // left-out turns to ask for at a time
    uint goal, tries;       // as in `GDuo`; looks at it so far
    float2 cap, lo, hi, near;
    float2 worth[2];        // the most a shot of a side adds to its move
    uint under[2];          // the turns that did best in the last game under it, as codes
    atomic_uint kids;       // all of them, by `sib` (number + 1)
    uint pad;
};
static_assert(sizeof(GTrio) == 3456, "GTrio");
struct GKid {               // a position two ticks from the end met under one of three
    ulong k[2];
    float2 lo, hi;
    float near;
    atomic_uint state;      // 1: asked for; from bit 8 on: how often it was
    int g;                  // the tick's gain that led to it
    uint trio;
    uint next, sib;         // the next that waits for the same game, of the same trio (number + 1)
    uint at;                // where they stand there: ours, theirs, x and y in 8 bits each
    uint pic;               // the picture its key is of
};
static_assert(sizeof(GKid) == 64, "GKid");
struct GAsk {               // a question about a kid
    uint kid, trio;
    uint at;                // side | line << 1 | turn << 8: the pair of turns that leads there
    uint goal;
    float2 cap;
    atomic_uint chain;      // all the kids that wait for the answer
    uint slot;              // where it stands in the table of games on their way
};
static_assert(sizeof(GAsk) == 32, "GAsk");
struct GFree {              // numbers nobody has
    atomic_uint n;
    uint pad[15];
    uint at[1];
};
struct GTHead {
    // two lists each of trios to look at and of questions: `half_r` and `half_w` take what comes
    uint half_r, half_w, run, n_run, asks, n_asks;
    atomic_uint n_ready[2], n_ask[2];
    atomic_uint n_birth, n_fin;
    uint had_slots, cap_ready, cap_ask, cap_part;
    uint first_ask, flight_mask, bounds_mask, lists_mask;
    float slack, trust;
    uint births, fin;       // where those lists start
    atomic_uint n_want, n_jobs;   // (`twos.metal`)
    uint turn;
    uint tiles;             // 0: shots are not settled by the tiles their move's answer rests on; else a
                            // group with so many left or fewer is asked for one by one
    atomic_uint why_not[4]; // moves whose tiles are not known: what they lead to is no game, it has no `GWhy`,
                            // one that says too little
    uint holds;             // what is known of one game is used in others (`holds.metal`); 2: only looked up, and they
                            // are solved all the same, to see whether it is so
    uint at[1];             // the lists: trios to look at (twice), questions born, trios done
};
constant uint OUT_WRONG = 34;   // (where `GOut3::wrong` is)
static_assert(sizeof(GTHead) == 136, "GTHead");

inline void trio_ready_now(device GTHead& h, uint id) {
    uint b = h.half_r;
    h.at[b * h.cap_ready + atomic_fetch_add_explicit(&h.n_ready[b], 1, memory_order_relaxed)] = id;
}
inline dd dd2(float2 a) { return dd{a.x, a.y}; }
inline float2 f2(dd a) { return float2(a.h, a.l); }

// Tells all that wait for a game of two ticks what it is worth, at least and at most.
inline void answer(device GKid* kids, device GTrio* trios, device GTHead& h, uint chain, dd lo, dd hi, float near, bool hard, uint2 top) {
    for (uint k = 0; k < 65536 && chain != 0; k++) {
        device GKid& q = kids[chain - 1];
        chain = q.next;
        if (!hard) {
            dd l = dd2(q.lo), u = dd2(q.hi);
            if (dd_lt(l, lo)) l = lo;
            if (dd_lt(hi, u)) u = hi;
            // (the last digits)
            if (dd_lt(u, l)) l = u;
            q.lo = f2(l);
            q.hi = f2(u);
            q.near = clamp(near, l.h, u.h);
        }
        q.next = 0;
        atomic_fetch_and_explicit(&q.state, 0xFFFFFFFE, memory_order_relaxed);
        device GTrio& t = trios[q.trio];
        uint id = q.trio;
        if (hard) atomic_store_explicit(&t.hard, 1, memory_order_relaxed);
        if (top.x != 0xFFFFFFFF) {
            t.under[0] = top.x;
            t.under[1] = top.y;
        }
        if (atomic_fetch_sub_explicit(&t.wait, 1, memory_order_relaxed) == 1) trio_ready_now(h, id);
    }
}
// Bounds, kept like worths (`table_put`): one half written is none.
inline void bounds_put(device ulong4* table, uint mask, ulong a, ulong b, ulong lo, ulong hi) {
    table[a & (ulong)mask] = ulong4(a ^ lo, b ^ rotl(hi, 17) ^ lo, lo, hi);
}

// What a game's answer rests on: it is worth at least `lo` and at most `hi` to us with any other shots
// of ours in the air as long as they touch none of the tiles `on[0]` (where the other fighter is, in
// each of the two ticks), and the same for theirs and `on[1]`. A tile is a bit, x and y each by 8, as
// seen from where that fighter stands, in the picture of the key. Kept so that one half
// written is none.
struct GWhy {
    ulong a, b;
    float2 lo, hi;
    ulong on[2][2];
};
static_assert(sizeof(GWhy) == 64, "GWhy");
constant uint WHY_BITS = 21;
inline Hsh why_mix(float2 lo, float2 hi, ulong o0, ulong o1, ulong o2, ulong o3) {
    ulong l = as_type<ulong>(lo), h = as_type<ulong>(hi);
    Hsh m;
    m.a = l * 0x9E3779B97F4A7C15UL + rotl(h, 21) * 0xD6E8FEB86659FD93UL + rotl(o0 * 0xE7037ED1A0B428DBUL, 7) + rotl(o1 * 0x8EBC6AF09C88C6E3UL, 31) + rotl(o2 * 0x589965CC75374CC3UL, 45) + o3 * 0x1D8E4E27C47D124FUL;
    m.b = h * 0xE7037ED1A0B428DBUL + rotl(l, 37) * 0x8EBC6AF09C88C6E3UL + rotl(o3 * 0x9E3779B97F4A7C15UL, 11) + rotl(o2 * 0xD6E8FEB86659FD93UL, 27) + rotl(o1 * 0x1D8E4E27C47D124FUL, 51) + o0 * 0x589965CC75374CC3UL;
    m.a ^= m.a >> 29;
    m.b ^= m.b >> 31;
    return m;
}
inline bool why_get(device const GWhy* t, ulong a, ulong b, thread GWhy& w) {
    w = t[a & ((1UL << WHY_BITS) - 1)];
    Hsh m = why_mix(w.lo, w.hi, w.on[0][0], w.on[0][1], w.on[1][0], w.on[1][1]);
    return (w.a ^ m.a) == a && (w.b ^ m.b) == b;
}
// A set of tiles seen from (x, y) in picture `pic`, and back.
inline ulong seen_from(ulong m, int x, int y, int pic) {
    if (m == ~0UL) return m;
    ulong o = 0;
    for (; m != 0; m &= m - 1) {
        uint k = ctz(m);
        int2 v = turned(pic, (int)(k & 7) - x, (int)(k >> 3) - y);
        o |= 1UL << tile8(v.x, v.y);
    }
    return o;
}
inline ulong seen_at(ulong m, int x, int y, int pic) {
    if (m == ~0UL) return m;
    ulong o = 0;
    for (; m != 0; m &= m - 1) {
        uint k = ctz(m);
        int2 v = turned_back(pic, (int)(k & 7), (int)(k >> 3));
        o |= 1UL << tile8(v.x + x, v.y + y);
    }
    return o;
}
// The tiles of a last tick's answer (`tiles_put`) around the tile (x, y), x and y by 8. (`far`: it may
// have been pushed.)
inline ulong around8(uint m, int x, int y, bool far) {
    if (m == TILES_ALL) return ~0UL;
    ulong o = 0;
    for (; m != 0; m &= m - 1) {
        int k = (int)ctz(m), dx = k % 5 - 2, dy = k / 5 - 2;
        for (int i = far ? -5 : 0; i <= (far ? 5 : 0); i += 5) {
            for (int j = far ? -5 : 0; j <= (far ? 5 : 0); j += 5) {
                if (iabs_(dx + i) <= 4 && iabs_(dy + j) <= 4) o |= 1UL << tile8(x + dx + i, y + dy + j);
            }
        }
    }
    return o;
}

inline uint take(device atomic_uint& n, uint k, uint most) {
    uint was = atomic_load_explicit(&n, memory_order_relaxed);
    while (was + k <= most) {
        if (atomic_compare_exchange_weak_explicit(&n, &was, was + k, memory_order_relaxed, memory_order_relaxed)) return was;
    }
    return 0xFFFFFFFF;
}
inline void queue(device GQueue& q, uint e) { q.line[atomic_fetch_add_explicit(&q.n, 1, memory_order_relaxed)] = e; }

// The first turn in play of a side: the one it was given to start with, as a code, or the move of
// it, or the usual one.
inline uint first_on(device const uint* codes, device const GNode& q, uint z, uint want, uint usual) {
    uint at = 0, sure = 0;
    for (uint i = 0; i < q.n[z] && sure < 3; i++) {
        uint c = codes[q.codes[z] + i], s = c == want ? 3 : c == (want & 255) ? 2 : c == usual ? 1 : 0;
        if (s > sure) {
            at = i;
            sure = s;
        }
    }
    return at;
}
// (`d.on[z][0]`: the turns to start with, as codes)
inline void begin_duo(uint n, device GDuo& d, device const GNode& q, device const uint* codes, device GQueue& now, uint2 usual) {
    for (uint z = 0; z < 2; z++) {
        d.on[z][0] = first_on(codes, q, z, d.on[z][0], usual[z]);
        d.n_on[z] = 1;
        d.page[z][0][0] = NO_PAGE;
    }
    atomic_store_explicit(&d.wait, 2, memory_order_relaxed);
    atomic_store_explicit(&d.hard, 0, memory_order_relaxed);
    queue(now, n);
    queue(now, n | 1 << 24);
}

// What the CPU sends: new games (bit 31), and lines to ask again.
kernel void duo_in(device const uint* in [[buffer(8)]],
                   device GHead& head [[buffer(11)]],
                   device const GNode* nodes [[buffer(16)]],
                   device const uint* codes [[buffer(17)]],
                   device GDuo* duos [[buffer(21)]],
                   device GQueue& now [[buffer(24)]],
                   uint gid [[thread_position_in_grid]]) {
    uint e = in[gid];
    if ((e >> 31) == 0) return queue(now, e);
    uint n = e & 0xFFFFFF;
    begin_duo(n, duos[n], nodes[n], codes, now, uint2(head.best[0], head.best[1]));
}

inline void way_of(thread const Ctx& c, thread const Win& W, thread const GProj& p, thread GWay& w) {
    w.owner = (char)p.owner;
    w.damage = (short)p.damage;
    w.kept = 0;
    w.m = 0;
    w.n = -1;
    Fl f;
    int2 on[7];
    int k = 0;
    if (!fl_of(c, W, p, f)) return;
    int end = fl_tick(c, W, f, on, k);
    if (end == 2) return;
    for (int i = 0; i < k; i++) {
        w.on[2 * i] = (char)on[i].x;
        w.on[2 * i + 1] = (char)on[i].y;
    }
    w.n = (char)k;
    if (end == 1) return;
    w.kept = 1;
    if (fl_tick(c, W, f, on, k) == 2) {
        w.m = -1;
        return;
    }
    for (int i = 0; i < k; i++) {
        w.then[2 * i] = (char)on[i].x;
        w.then[2 * i + 1] = (char)on[i].y;
    }
    w.m = (char)k;
}

// The shots in the air of a new game's position, as `GWay`s.
kernel void duo_ways(constant GRules* worlds [[buffer(0)]],
                     device const uchar* walls [[buffer(1)]],
                     device const uint* in [[buffer(8)]],
                     device GWay* ways [[buffer(9)]],
                     device GNode* nodes [[buffer(16)]],
                     constant GWin* wins [[buffer(21)]],
                     device const uchar* legs [[buffer(24)]],
                     device const GState* states [[buffer(28)]],
                     uint gid [[thread_position_in_grid]]) {
    uint e = in[gid];
    if ((e >> 31) == 0) return;
    uint n = e & 0xFFFFFF;
    device GNode& q = nodes[n];
    device const GState& s = states[n];
    CTX(c)
    c.R = &worlds[q.world_x & 127];
    c.walls = walls;
    Win W;
    W.w = &wins[q.world_x & 127];
    W.legs = legs;
    for (int j = 0; j < s.n_proj; j++) {
        GProj p = s.p[j];
        GWay w;
        way_of(c, W, p, w);
        ways[n * GP + j] = w;
    }
    q.quick = 1;
}

kernel void duo_round(device GQueue& now [[buffer(24)]],
                      device GQueue& next [[buffer(25)]],
                      device Trip& n [[buffer(26)]],
                      uint gid [[thread_position_in_grid]]) {
    groups(n.g_lay, atomic_load_explicit(&now.n, memory_order_relaxed));
    atomic_store_explicit(&next.n, 0, memory_order_relaxed);
    atomic_store_explicit(&n.n_miss, 0, memory_order_relaxed);
    atomic_store_explicit(&n.n_play, 0, memory_order_relaxed);
    atomic_store_explicit(&n.n_ones, 0, memory_order_relaxed);
    atomic_store_explicit(&n.n_ends, 0, memory_order_relaxed);
    atomic_store_explicit(&n.n_any, 0, memory_order_relaxed);
    atomic_store_explicit(&n.n_first, 0, memory_order_relaxed);
    atomic_store_explicit(&n.n_mixed, 0, memory_order_relaxed);
    atomic_store_explicit(&n.n_need, 0, memory_order_relaxed);
    atomic_store_explicit(&n.n_hard, 0, memory_order_relaxed);
    atomic_store_explicit(&n.n_cells, 0, memory_order_relaxed);
    atomic_store_explicit(&n.n_lines, 0, memory_order_relaxed);
    atomic_store_explicit(&n.n_base, 0, memory_order_relaxed);
    atomic_store_explicit(&n.n_slots, 0, memory_order_relaxed);
    atomic_store_explicit(&n.n_ready, 0, memory_order_relaxed);
    atomic_store_explicit(&n.n_parts, 0, memory_order_relaxed);
    atomic_store_explicit(&n.n_big, 0, memory_order_relaxed);
    atomic_store_explicit(&n.end_cells, n.cap_cells, memory_order_relaxed);
    atomic_store_explicit(&n.n_pages, 0, memory_order_relaxed);
    atomic_store_explicit(&n.end_pages, 0xFFFFFFFF, memory_order_relaxed);
}

// So many of `most`, or `NONE`. It only ever counts up, so nobody has to try again because of
// another; from the first that finds too little left on, nobody gets any, and `end` says where
// that was.
constant uint NONE = 0xFFFFFFFF;
// (what is there and says more to a side stays)
inline void why_put(device GWhy* whys, ulong a, ulong b, thread GWhy& w) {
    GWhy y;
    if (why_get(whys, a, b, y)) {
        for (uint z = 0; z < 2; z++) {
            dd was = z == 0 ? dd2(y.hi) : dd_neg(dd2(y.lo)), now = z == 0 ? dd2(w.hi) : dd_neg(dd2(w.lo));
            bool had = y.on[z][0] != ~0UL && y.on[z][1] != ~0UL, has = w.on[z][0] != ~0UL && w.on[z][1] != ~0UL;
            uint many = popcount(y.on[z][0]) + popcount(y.on[z][1]), few = popcount(w.on[z][0]) + popcount(w.on[z][1]);
            if (had != has ? !had : dd_lt(now, was) || (!dd_lt(was, now) && few <= many)) continue;
            if (z == 0) w.hi = y.hi; else w.lo = y.lo;
            w.on[z][0] = y.on[z][0];
            w.on[z][1] = y.on[z][1];
        }
    }
    Hsh m = why_mix(w.lo, w.hi, w.on[0][0], w.on[0][1], w.on[1][0], w.on[1][1]);
    w.a = a ^ m.a;
    w.b = b ^ m.b;
    whys[a & ((1UL << WHY_BITS) - 1)] = w;
}
inline uint claim(device atomic_uint& n, device atomic_uint& end, uint k, uint most) {
    if (atomic_load_explicit(&n, memory_order_relaxed) + k > most) return NONE;
    uint was = atomic_fetch_add_explicit(&n, k, memory_order_relaxed);
    if (was + k <= most) return was;
    atomic_fetch_min_explicit(&end, was, memory_order_relaxed);
    return NONE;
}

// A line gets pages for its cells and a place in the round, or waits for the next.
kernel void duo_lay(device uint* base_line [[buffer(10)]],
                    device GHead& head [[buffer(11)]],
                    device const GNode* nodes [[buffer(16)]],
                    device GLine* lines [[buffer(18)]],
                    device uint* cell_line [[buffer(19)]],
                    device GDuo* duos [[buffer(21)]],
                    device GPool& pool [[buffer(23)]],
                    device const GQueue& now [[buffer(24)]],
                    device GQueue& next [[buffer(25)]],
                    device Trip& n [[buffer(26)]],
                    uint gid [[thread_position_in_grid]]) {
    // (from the end: what was begun is finished first, before its last ticks leave the table)
    uint all = atomic_load_explicit(&now.n, memory_order_relaxed);
    if (gid >= all) return;
    uint e = now.line[all - 1 - gid], node = e & 0xFFFFFF, z = (e >> 24) & 1, l = (e >> 25) & 31;
    device GDuo& d = duos[node];
    device const GNode& q = nodes[node];
    uint cells = q.n[1 - z], nb = q.nb[1 - z];
    if (d.page[z][l][0] == NO_PAGE) {
        uint k = (cells + PAGE - 1) / PAGE, all = atomic_load_explicit(&pool.n, memory_order_relaxed);
        uint was = claim(n.n_pages, n.end_pages, k, all);
        if (was == NONE) {
            head.no_page = 1;
            return queue(next, e);
        }
        for (uint i = 0; i < k; i++) d.page[z][l][i] = pool.page[all - was - k + i];
    }
    uint first = claim(n.n_cells, n.end_cells, cells, n.cap_cells);
    if (first == NONE) return queue(next, e);
    // (as many bodies as cells at the most, so there is room)
    uint base = atomic_fetch_add_explicit(&n.n_base, nb, memory_order_relaxed);
    uint room = cells + cells / 2;
    room = room <= 1 ? 1 : 1u << (32 - clz(room - 1));
    GLine o;
    o.node = node;
    o.first = first;
    o.turn = d.on[z][l] | z << 31;
    o.base = base;
    o.slots = atomic_fetch_add_explicit(&n.n_slots, room, memory_order_relaxed);
    o.mask = room - 1;
    o.pad[0] = e;
    o.pad[1] = 0;
    uint at = atomic_fetch_add_explicit(&n.n_lines, 1, memory_order_relaxed);
    lines[at] = o;
    uint i = 0;
    for (; i + 4 <= cells; i += 4) *(device packed_uint4*)(cell_line + first + i) = packed_uint4(at);
    for (; i < cells; i++) cell_line[first + i] = at;
    for (i = 0; i < nb; i++) base_line[base + i] = at;
}

kernel void duo_laid(device uint* base_line [[buffer(10)]],
                     device uint* cell_line [[buffer(19)]],
                     device GPool& pool [[buffer(23)]],
                     device Trip& n [[buffer(26)]],
                     uint gid [[thread_position_in_grid]]) {
    uint pages = min(atomic_load_explicit(&n.n_pages, memory_order_relaxed), atomic_load_explicit(&n.end_pages, memory_order_relaxed));
    atomic_fetch_sub_explicit(&pool.n, pages, memory_order_relaxed);
    uint cells = min(atomic_load_explicit(&n.n_cells, memory_order_relaxed), atomic_load_explicit(&n.end_cells, memory_order_relaxed)), nb = atomic_load_explicit(&n.n_base, memory_order_relaxed);
    atomic_store_explicit(&n.n_cells, cells, memory_order_relaxed);
    groups(n.g_cells, cells);
    groups(n.g_base, nb);
    groups(n.g_lines, atomic_load_explicit(&n.n_lines, memory_order_relaxed));
    groups(n.g_slots, atomic_load_explicit(&n.n_slots, memory_order_relaxed));
    for (uint i = cells; (i & 31) != 0; i++) cell_line[i] = 0xFFFFFFFF;
    for (uint i = nb; (i & 31) != 0; i++) base_line[i] = 0xFFFFFFFF;
}

// The cells go to their line's pages. (A line's last number: 1 there was no room for some of
// it, 2 a last tick of it is the CPU's, 4 a pair of it is.)
kernel void duo_cells(device const uint* stands [[buffer(12)]],
                      device atomic_uint* line_words [[buffer(18)]],
                      device const uint* cell_line [[buffer(19)]],
                      device const GCell* outs [[buffer(20)]],
                      device const GDuo* duos [[buffer(21)]],
                      device dd* cells [[buffer(22)]],
                      device uint* rests [[buffer(29)]],
                      uint gid [[thread_position_in_grid]]) {
    uint at = cell_line[gid];
    if (at == 0xFFFFFFFF) return;
    device const GLine& ln = ((device const GLine*)line_words)[at];
    GCell c = outs[stands[gid]];
    dd v;
    if (c.what == C_HIT) {
        v = dd_add(dd_of(c.g), dd_from(c.v));
    } else if (c.what == C_EVEN) {
        v = dd_of((float)(c.g + (int)(long)c.v));
    } else {
        atomic_fetch_or_explicit(&line_words[at * 8 + 7], c.what == C_FULL ? 1 : c.what == C_MISS ? 2 : 4, memory_order_relaxed);
        return;
    }
    uint e = ln.pad[0], i = gid - ln.first;
    uint to = duos[ln.node].page[(e >> 24) & 1][(e >> 25) & 31][i / PAGE] * PAGE + i % PAGE;
    cells[to] = v;
    rests[to] = (uint)(ushort)c.floor[0] | (uint)(ushort)c.floor[1] << 16;
}

constant uint BODIES8 = 64;

// The last ticks that are left are the CPU's.
kernel void duo_help(device const GState* miss_states [[buffer(4)]],
                     device GHelp* help [[buffer(9)]],
                     device GHead& head [[buffer(11)]],
                     device const GNode* nodes [[buffer(16)]],
                     device const GLine* lines [[buffer(18)]],
                     device const uint* cell_line [[buffer(19)]],
                     device const Trip& n [[buffer(26)]],
                     device const GMiss* misses [[buffer(27)]],
                     uint gid [[thread_position_in_grid]]) {
    if (gid >= min(atomic_load_explicit(&n.n_miss, memory_order_relaxed), n.cap_miss)) return;
    device const GMiss& r = misses[gid];
    if (r.rep != gid || r.what == M_SURE || r.what == M_DONE || (r.what == M_BACK && (r.val & 0x6000) != 0)) return;
    uint at = atomic_fetch_add_explicit(&head.n_help, 1, memory_order_relaxed);
    if (at >= head.cap_help) return;
    device GHelp& h = help[at];
    for (int k = 0; k < 2; k++) {
        h.k[k] = r.k[k];
        h.o[k] = r.o[k];
    }
    h.world_x = nodes[lines[cell_line[r.cell]].node].world_x;
    h.s = miss_states[gid];
}

kernel void duo_count(device uint* ready [[buffer(7)]],
                      device GHead& head [[buffer(11)]],
                      device uint* again [[buffer(13)]],
                      device const GLine* lines [[buffer(18)]],
                      device GDuo* duos [[buffer(21)]],
                      device GQueue& next [[buffer(25)]],
                      device Trip& n [[buffer(26)]],
                      uint gid [[thread_position_in_grid]]) {
    if (gid >= atomic_load_explicit(&n.n_lines, memory_order_relaxed)) return;
    device const GLine& ln = lines[gid];
    device GDuo& d = duos[ln.node];
    uint bad = ln.pad[1];
    if ((bad & 4) != 0) {
        atomic_store_explicit(&d.hard, 1, memory_order_relaxed);
    } else if ((bad & 2) != 0) {
        again[atomic_fetch_add_explicit(&head.n_again, 1, memory_order_relaxed)] = ln.pad[0];
        return;
    } else if ((bad & 1) != 0) {
        return queue(next, ln.pad[0]);
    }
    if (atomic_fetch_sub_explicit(&d.wait, 1, memory_order_relaxed) == 1) ready[atomic_fetch_add_explicit(&n.n_ready, 1, memory_order_relaxed)] = ln.node;
}

// Also adds up what the round did.
kernel void duo_ready(device GHead& head [[buffer(11)]],
                      device Trip& n [[buffer(26)]],
                      uint gid [[thread_position_in_grid]]) {
    uint k = atomic_load_explicit(&n.n_ready, memory_order_relaxed), cells = atomic_load_explicit(&n.n_cells, memory_order_relaxed);
    groups(n.g_ready, k);
    // (a group for each)
    groups(n.g_solve, 32 * k);
    head.games += k;
    head.cells += cells;
    head.lines += atomic_load_explicit(&n.n_lines, memory_order_relaxed);
    head.played += atomic_load_explicit(&n.n_play, memory_order_relaxed);
    head.misses += atomic_load_explicit(&n.n_miss, memory_order_relaxed);
    head.ones += atomic_load_explicit(&n.n_ones, memory_order_relaxed);
    head.mixed += atomic_load_explicit(&n.n_mixed, memory_order_relaxed);
    head.rounds += cells != 0 ? 1 : 0;
}

inline dd cell_of(device const GDuo& d, device const dd* cells, uint z, uint l, uint i) {
    return cells[d.page[z][l][i / PAGE] * PAGE + i % PAGE];
}

// The game between the turns in play.
template <int K>
inline void solve_duo(threadgroup Room<K, dd>& w, uint node, device GPart* parts, device const GNode* nodes, device GDuo* duos, device const dd* cells, device Trip& n, uint lane) {
    device GDuo& d = duos[node];
    device const GNode& q = nodes[node];
    int k[2] = {(int)d.n_on[0], (int)d.n_on[1]};
    bool hard = atomic_load_explicit(&d.hard, memory_order_relaxed) != 0;
    dd odds[2][K], v = dd_of(0);
    if (!hard) {
        for (int c = (int)lane; c < k[0] * k[1]; c += 32) w.m[c] = cell_of(d, cells, 0, c / k[1], d.on[1][c % k[1]]);
        all_see();
        hard = !small_game<K>(w, k[0], k[1], v, odds[0], odds[1], lane);
    }
    if (lane != 0) return;
    d.n_mix[0] = 0;
    if (hard) return;
    d.v = float2(v.h, v.l);
    for (uint z = 0; z < 2; z++) {
        uint c = 0;
        for (int j = 0; j < k[z]; j++) {
            if (odds[z][j].h <= 1e-12f) continue;
            d.mix[z][c] = (uint)j;
            d.odds[z][c++] = float2(odds[z][j].h, odds[z][j].l);
        }
        d.n_mix[z] = c;
        uint of = (q.n[z] + PART - 1) / PART, at = take(n.n_parts, of, n.cap_parts);
        // (no room for them: `duo_go` goes over the list itself)
        d.chunk[z] = at;
        for (uint i = 0; at != 0xFFFFFFFF && i < of; i++) {
            parts[at + i].node = node;
            parts[at + i].at = i * PART | z << 31;
        }
    }
}

kernel void duo_solve(device uint* ready [[buffer(7)]],
                      device GPart* parts [[buffer(14)]],
                      device const GNode* nodes [[buffer(16)]],
                      device GDuo* duos [[buffer(21)]],
                      device const dd* cells [[buffer(22)]],
                      device Trip& n [[buffer(26)]],
                      uint gid [[threadgroup_position_in_grid]],
                      uint lane [[thread_index_in_threadgroup]]) {
    threadgroup Room<DS, dd> w;
    if (gid >= atomic_load_explicit(&n.n_ready, memory_order_relaxed)) return;
    uint node = ready[gid];
    if (max(duos[node].n_on[0], duos[node].n_on[1]) > (uint)DS) {
        if (lane == 0) ready[n.cap_ready + atomic_fetch_add_explicit(&n.n_big, 1, memory_order_relaxed)] = node;
        return;
    }
    solve_duo<DS>(w, node, parts, nodes, duos, cells, n, lane);
}

kernel void big_groups(device Trip& n [[buffer(26)]], uint gid [[thread_position_in_grid]]) {
    groups(n.g_big, 32 * atomic_load_explicit(&n.n_big, memory_order_relaxed));
}

kernel void duo_solve_big(device const uint* ready [[buffer(7)]],
                          device GPart* parts [[buffer(14)]],
                          device const GNode* nodes [[buffer(16)]],
                          device GDuo* duos [[buffer(21)]],
                          device const dd* cells [[buffer(22)]],
                          device Trip& n [[buffer(26)]],
                          uint gid [[threadgroup_position_in_grid]],
                          uint lane [[thread_index_in_threadgroup]]) {
    threadgroup Room<DT, dd> w;
    if (gid >= atomic_load_explicit(&n.n_big, memory_order_relaxed)) return;
    solve_duo<DT>(w, ready[n.cap_ready + gid], parts, nodes, duos, cells, n, lane);
}

kernel void part_groups(device Trip& n [[buffer(26)]], uint gid [[thread_position_in_grid]]) {
    groups(n.g_parts, atomic_load_explicit(&n.n_parts, memory_order_relaxed));
}

// The turn from `from` up to `to` that does best against the other side's mix, of those left out.
inline uint best_of(device const GDuo& d, device const dd* cells, uint z, uint from, uint to, thread dd& best) {
    best = dd_of(-1e30f);
    uint put = NO_PAGE, o = 1 - z, k = d.n_mix[o];
    for (uint i = from; i < to; i++) {
        dd s = dd_of(0);
        for (uint j = 0; j < k; j++) s = dd_add(s, dd_mul(dd{d.odds[o][j].x, d.odds[o][j].y}, cell_of(d, cells, o, d.mix[o][j], i)));
        if (z == 1) s = dd_neg(s);
        if (!dd_lt(best, s)) continue;
        bool in = false;
        for (uint j = 0; j < d.n_on[z]; j++) in = in || d.on[z][j] == i;
        if (in) continue;
        best = s;
        put = i;
    }
    return put;
}

kernel void duo_best(device const GHead& head [[buffer(11)]],
                     device GPart* parts [[buffer(14)]],
                     device const GNode* nodes [[buffer(16)]],
                     device const GDuo* duos [[buffer(21)]],
                     device const dd* cells [[buffer(22)]],
                     device Trip& n [[buffer(26)]],
                     uint gid [[thread_position_in_grid]]) {
    if (gid >= atomic_load_explicit(&n.n_parts, memory_order_relaxed)) return;
    device GPart& p = parts[gid];
    uint z = p.at >> 31, from = p.at & 0x7FFFFFFF;
    dd best;
    p.at = best_of(duos[p.node], cells, z, from, min(from + PART, nodes[p.node].n[z]), best);
    p.best = float2(best.h, best.l);
}

// Puts back the best turn left out on each side, or is done.
kernel void duo_go(device GDone* done [[buffer(6)]],
                   device const uint* ready [[buffer(7)]],
                   device GHead& head [[buffer(11)]],
                   device GFree& slots [[buffer(12)]],
                   device const GPart* parts [[buffer(14)]],
                   device GTrio* trios [[buffer(18)]],
                   device GKid* kids [[buffer(19)]],
                   device GTHead& th [[buffer(20)]],
                   device ulong4* bounds [[buffer(27)]],
                   device const uint* lim [[buffer(15)]],
                   device const GNode* nodes [[buffer(16)]],
                   device const uint* codes [[buffer(17)]],
                   device GDuo* duos [[buffer(21)]],
                   device const dd* cells [[buffer(22)]],
                   device GPool& pool [[buffer(23)]],
                   device GQueue& next [[buffer(25)]],
                   device Trip& n [[buffer(26)]],
                   device ulong4* near_table [[buffer(30)]],
                   uint gid [[thread_position_in_grid]]) {
    if (gid >= atomic_load_explicit(&n.n_ready, memory_order_relaxed)) return;
    uint node = ready[gid];
    device GDuo& d = duos[node];
    device const GNode& q = nodes[node];
    uint k[2] = {d.n_on[0], d.n_on[1]}, put[2] = {NO_PAGE, NO_PAGE};
    bool hard = d.n_mix[0] == 0, full = false;
    // (the most a side gets against the other's mix)
    dd most[2] = {dd_of(0), dd_of(0)};
    for (uint z = 0; z < 2 && !hard; z++) {
        dd best = dd_of(-1e30f), own = z == 0 ? dd{d.v.x, d.v.y} : dd{-d.v.x, -d.v.y};
        if (d.chunk[z] == 0xFFFFFFFF) {
            put[z] = best_of(d, cells, z, 0, q.n[z], best);
        } else {
            for (uint i = 0; i < (q.n[z] + PART - 1) / PART; i++) {
                device const GPart& p = parts[d.chunk[z] + i];
                dd b = dd{p.best.x, p.best.y};
                if (p.at == NO_PAGE || (put[z] != NO_PAGE && !dd_lt(best, b))) continue;
                put[z] = p.at;
                best = b;
            }
        }
        most[z] = dd_lt(own, best) ? best : own;
        if (!dd_lt(dd_add(own, dd_of(head.slack)), best)) put[z] = NO_PAGE;
        full = full || (put[z] != NO_PAGE && k[z] == (uint)DT);
    }
    uint more = (put[0] != NO_PAGE ? 1 : 0) + (put[1] != NO_PAGE ? 1 : 0);
    bool bound = false;
    if (!hard && more != 0 && d.goal != 0) {
        uint z = d.goal - 1;
        dd cap = dd{d.cap.x, d.cap.y};
        bound = !dd_lt(dd_add(cap, dd_of(0.5f * head.slack)), most[z]) || dd_lt(dd_add(cap, dd_of(1.5f * head.slack)), dd_neg(most[1 - z]));
    }
    hard = hard || (full && !bound);
    if (!hard && !bound && more != 0) {
        atomic_store_explicit(&d.wait, more, memory_order_relaxed);
        for (uint z = 0; z < 2; z++) {
            if (put[z] == NO_PAGE) continue;
            d.on[z][k[z]] = put[z];
            d.page[z][k[z]][0] = NO_PAGE;
            d.n_on[z] = k[z] + 1;
            queue(next, node | z << 24 | k[z] << 25);
        }
        return;
    }
    // done, or the CPU's: its pages are free again
    for (uint z = 0; z < 2; z++) {
        uint of_line = (q.n[1 - z] + PAGE - 1) / PAGE;
        for (uint l = 0; l < k[z]; l++) {
            if (d.page[z][l][0] == NO_PAGE) continue;
            uint at = atomic_fetch_add_explicit(&pool.n, of_line, memory_order_relaxed);
            for (uint i = 0; i < of_line; i++) pool.page[at + i] = d.page[z][l][i];
        }
    }
    GDone o;
    o.node = node | (hard ? 0x80000000 : 0);
    o.v = 0;
    o.lo = 0;
    o.hi = 0;
    // (why the CPU has to: a pair of its own, no answer to the small game, too many turns)
    o.why = !hard ? (bound ? 4 : 0) : atomic_load_explicit(&d.hard, memory_order_relaxed) != 0 ? 1 : d.n_mix[0] == 0 ? 2 : 3;
    for (uint z = 0; z < 2; z++) {
        uint top = 0;
        for (uint j = 1; j < d.n_mix[z] && !hard; j++) top = d.odds[z][j].x > d.odds[z][top].x ? j : top;
        o.top[z] = codes[q.codes[z] + d.on[z][hard ? 0 : d.mix[z][top]]];
    }
    if (!hard) {
        dd v = dd{d.v.x, d.v.y};
        o.v = dd_bits(v);
        o.lo = dd_bits(dd_neg(most[1]));
        o.hi = dd_bits(most[0]);
        if (!bound) {
            table_put(near_table, lim[1], d.key[0], d.key[1], o.v, 0, 0);
            table_put(near_table, lim[1], d.other[0], d.other[1], dd_bits(dd_neg(v)), 0, 0);
        }
    }
    if (!hard && d.pic != 0) {
        d.pic |= 256;
        d.cap = f2(most[0]);
        d.v = f2(dd_neg(most[1]));
    }
    uint chain = atomic_load_explicit(&d.chain, memory_order_relaxed);
    if (chain != 0) {
        // (one that games of three ticks here asked for: they are told, and its place is free)
        if (bound) bounds_put(bounds, th.bounds_mask, d.key[0], d.key[1], o.lo, o.hi);
        dd v = dd_from(o.v);
        answer(kids, trios, th, chain, bound ? dd_neg(most[1]) : v, bound ? most[0] : v, v.h, hard, uint2(o.top[0], o.top[1]));
        atomic_store_explicit(&d.live, 0, memory_order_relaxed);
        slots.at[atomic_fetch_add_explicit(&slots.n, 1, memory_order_relaxed)] = node;
        atomic_fetch_add_explicit(&head.born_done, 1, memory_order_relaxed);
        if (hard) atomic_fetch_add_explicit(&head.born_hard, 1, memory_order_relaxed);
        return;
    }
    done[atomic_fetch_add_explicit(&head.n_done, 1, memory_order_relaxed)] = o;
}

// The most fighter `z` can take from the other in `r` ticks, all it can still fire and more shots in the
// air (`hits`) with it, about: with more hp than that the game does not end.
inline int all_harm(constant GRules& R, device const GState& s, uint z, int r) {
    int m = 0;
    for (int k = 0; k < R.n_attacks; k++) {
        int hurt = R.atk_damage[k] + (R.atk_kind[k] == K_BURST ? R.wall_slam_damage + R.fighter_collision_damage : 0);
        m += hurt * (1 + (r - 1) / imax_(R.atk_cooldown[k], 1));
    }
    for (int k = 0; k < s.n_proj; k++) m += s.p[k].owner == (int)z ? s.p[k].damage : 0;
    for (int k = 0; k < s.n_areas; k++) m += s.a[k].owner == (int)z ? s.a[k].damage : 0;
    m += R.fighter_collision_damage + (R.gun >= 0 ? R.hits * R.atk_damage[R.gun] : 0);
    if (R.pickups_on && R.has_power) m = (m * R.power_num + R.power_den - 1) / R.power_den;
    return m + r * (R.z_dbase + R.z_dstep * ((s.f[1 - z].ticks_outside + r) / imax_(R.z_dstep_ticks, 1)));
}

// What the answers of the round's games rest on: the tiles the other is on, by the turns it is held with,
// when the side whose worth is held down plays any of its moves. (It has a shot more in the air then, and
// cannot fire another: `GRules::hits` is for solves so long that it can.)
kernel void duo_why(constant GRules* worlds [[buffer(0)]],
                    device const uint* ready [[buffer(7)]],
                    device GWhy* whys [[buffer(8)]],
                    device const GWay* ways [[buffer(9)]],
                    device GHold* holds [[buffer(10)]],
                    device atomic_uint* wrong [[buffer(12)]],
                    device const GNode* nodes [[buffer(16)]],
                    device const uint* codes [[buffer(17)]],
                    device GDuo* duos [[buffer(21)]],
                    device const dd* cells [[buffer(22)]],
                    device Trip& n [[buffer(26)]],
                    device const GState* states [[buffer(28)]],
                    device const uint* rests [[buffer(29)]],
                    uint gid [[threadgroup_position_in_grid]],
                    uint lane [[thread_index_in_threadgroup]]) {
    threadgroup uint bare[BODIES8];
    if (gid >= atomic_load_explicit(&n.n_ready, memory_order_relaxed)) return;
    uint node = ready[gid];
    device GDuo& d = duos[node];
    uint pic = simd_broadcast_first(d.pic);
    if ((pic & 256) == 0) return;
    device const GNode& q = nodes[node];
    uint x = (q.world_x >> 8) & 1;
    constant GRules& R = worlds[q.world_x & 127];
    ulong all[2][2] = {{~0UL, ~0UL}, {~0UL, ~0UL}};
    for (uint z = 0; z < 2; z++) {
        uint o = 1 - z, k = d.n_mix[o], many = q.n[z], nb = q.nb[z];
        if (k > (uint)DS || nb > BODIES8) continue;
        device const uint* list = codes + q.codes[z];
        device const uint* body = list + many;
        for (uint b = lane; b < BODIES8; b += 32) bare[b] = NONE;
        all_see();
        for (uint i = lane; i < many; i += 32) {
            // (a turn that is its body alone)
            if (list[i] == body[many + body[i]]) bare[body[i]] = i;
        }
        all_see();
        dd top = dd_add(z == 0 ? dd2(d.cap) : dd_neg(dd2(d.v)), dd_of(1e-9f));
        // (a turn so bad that one hit more does not make up for it does not matter, as long as that
        // does not end the game)
        uint me = z == 0 ? x : 1 - x;
        // (can its repulsor push the other in the last tick?)
        bool far = false;
        for (int a = 0; a < R.n_attacks; a++) far = far || (R.atk_kind[a] == K_BURST && states[node].f[me].cd_attack[a] < 2);
        bool lives = R.gun >= 0 && states[node].f[1 - me].hp > all_harm(R, states[node], me, 2);
        dd need = dd_add(top, dd_of(lives ? -(float)(R.hits * shot_damage(R, R.gun, true)) : -FAR));
        ulong sum[2] = {0, 0};
        for (uint b = lane; b < nb; b += 32) {
            if (bare[b] == NONE) {
                sum[0] = sum[1] = ~0UL;
                continue;
            }
            dd s = dd_of(0);
            for (uint j = 0; j < k; j++) {
                dd v = cell_of(d, cells, o, d.mix[o][j], bare[b]);
                s = dd_add(s, dd_mul(dd2(d.odds[o][j]), z == 0 ? v : dd_neg(v)));
            }
            if (!dd_lt(need, s)) continue;
            // (what is left up to the bound covers a hit against some of the turns: first those with tiles that
            // are not known)
            float left = dd_add(top, dd_neg(s)).h - 1e-5f;
            for (uint go = 0; go < 2; go++) {
                for (uint j = 0; j < k; j++) {
                    uint l = d.mix[o][j], w = rests[d.page[o][l][bare[b] / PAGE] * PAGE + bare[b] % PAGE];
                    if (((w & TILES_ALL) == TILES_ALL) != (go == 0)) continue;
                    float hit = d.odds[o][j].x * -(need.h - top.h);
                    if (hit <= left) {
                        left -= hit;
                        continue;
                    }
                    int px = (int)(w >> 25) & 7, py = (int)(w >> 28) & 7;
                    sum[0] |= (w >> 31) != 0 ? 1UL << tile8(px, py) : 0;
                    sum[1] |= around8(w & TILES_ALL, px, py, far);
                }
            }
        }
        for (uint t = 0; t < 2; t++) all[z][t] = (ulong)simd_or((uint)sum[t]) | (ulong)simd_or((uint)(sum[t] >> 32)) << 32;
        all_see();
    }
    if (lane != 0) return;
    d.pic = 0;
    GWhy w;
    w.lo = d.v;
    w.hi = d.cap;
    for (uint z = 0; z < 2; z++) {
        device const GFighter& f = states[node].f[z == 0 ? 1 - x : x];
        for (uint t = 0; t < 2; t++) w.on[z][t] = seen_from(all[z][t], f.px, f.py, (int)(pic & 255) - 1);
    }
    why_put(whys, d.key[0], d.key[1], w);
    if ((pic & 512) == 0) return;
    GPlace st = ((device const GPlace*)(holds + (1u << HOLD_BITS)))[node];
    for (uint z = 0; z < 2; z++) {
        dd v = z == 0 ? dd2(d.cap) : dd_neg(dd2(d.v)), least = z == 0 ? dd2(d.v) : dd_neg(dd2(d.cap));
        if (st.side == z + 1 && dd_lt(dd_add(dd2(st.proof), dd_of(1e-4f)), least)) atomic_fetch_add_explicit(&wrong[OUT_WRONG], 1, memory_order_relaxed);
        if (all[z][0] == ~0UL || all[z][1] == ~0UL || v.h > 0.5f * FAR) continue;
        hold_put(holds, st, ways + node * GP, (uint)states[node].n_proj, z == 0 ? x : 1 - x, z, f2(v), all[z][0], all[z][1]);
    }
}

kernel void duo_end(device GHead& head [[buffer(11)]],
                    device const GQueue& now [[buffer(24)]],
                    uint gid [[thread_position_in_grid]]) {
    head.waiting = atomic_load_explicit(&now.n, memory_order_relaxed);
}
