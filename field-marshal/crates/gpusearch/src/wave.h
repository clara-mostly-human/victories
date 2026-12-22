// The search in waves, all of it on the graphics chip: the tree lies in memory both chips see, and the chip makes its own lines.
//
// A wave sends up to `WAsk::width` lines down from the root at once, works out the new positions they end at, and counts what
// came of them; then the next one begins. Nobody but the chip has to do anything for that. The steps:
//   wave_late, _mend     a board         what the Neural Engine said since then
//   wave_open            one thread      how many lines the wave has
//   wave_split           a SIMD group    a position that several lines came to: how many of them go on to each of the positions after
//                                        it, which come next. A step for every level of
//                                        the tree, as many as the last waves needed (`WCount::reach`); one with nothing to do
//                                        costs a microsecond. (One step with a queue for all levels took longer: who has
//                                        nothing to do asks all the time, and the more ask the longer each word takes.)
//   wave_walk            a line          on by itself to the end of its way
//   wave_grow, _lists    a position      where a second line comes to: its place in the store, its lists of turns
//   wave_leaf, _read     a new position  the turns played; the board as each fighter sees it, and whether the network knows it
//   wave_send            a board         some of the new boards go to the Neural Engine
//   (the network, for the other boards that are new)
//   wave_back            a line          the network's numbers are kept; its result, counted at all the positions it went by
// The tree has no crossings, so in a wave a position is met by one item of `wave_split` or by one line of `wave_walk` and by nothing
// else: what is read there needs no lock, and only the sums on the way back do.
//
// Most new positions are never seen again. So a position gets its lists of turns, by far the largest part of it, only when a
// second line comes there; until then it says where the network's numbers for its two boards are (`rows`).
//
// A line whose board is still with the Neural Engine does not wait, nor does anybody for it: it counts at once with the average
// of the position before it, and what the board is worth more or less than that is added all the way up when it is known
// (`wave_late`, `wave_mend`). Its position is `W_AWAY` until then, and lines that come there meanwhile are dropped.
//
// Threads of one step that hear from each other do it by atomics alone, with `FENCE` between what is said and the word that it is.

#define TAIL 48          /* positions a line goes by itself, at most */
#define WMAX (1u << WAVE_BITS) /* most lines of a wave */
#define LEVELS 32        /* steps of `wave_split`, at most */
#define ITEMS (4 * WMAX) /* positions of a wave where several lines come to, at most */
#define ITEMS_LEFT WMAX  /* kept free when a level begins: it adds no more than half of that */
#define TODO_LEVEL (WMAX / 2) /* what `wave_split` has to do at a level: a position with many lines is there several times, once for each part of its work, but not more often than half its lines */
#define TODO (LEVELS * TODO_LEVEL)
#define SEQ_MOST 16      /* lines of a position picked one after another, at most */
#define NODE_BITS_ 23
#define KIDS 4           /* places in a bucket of the table of children: 64 bytes */
#define ACT_STEP 8       /* turns a list's room is a multiple of; its place is counted in these */

struct WNode {
    uint n;             // lines that went on from here
    float w;            // their results for fighter 0, added up
    float v;            // the network's value for fighter 0
    uint len;           // fighter 0's length | fighter 1's << 16; 0 until there are lists
    uint parent, pair;  // pair: fighter 0's turn << 16 | fighter 1's
    uint at[2];         // where its lists are, in `ACT_STEP`s; before that the numbers of its two boards (`WCount::rows`)
    uint place;         // where it stands in the table of children
    uint grown;         // its place among the positions + 1, 0: it has none
    uint state;         // W_READY, 1 to 3 how the game ended, W_AWAY
    uint spare;
};
#define W_READY 0
#define W_AWAY 4         /* a board of it is with the Neural Engine; `spare` boards */

struct WKid {
    uint from, id;      // the position | the round << NODE_BITS_; the child + 1
    uint at[2];         // where the child's lists are, 0: it has none, ENDED: the game is over there | the pair's turn << 24
};
#define ENDED 0xffffffu
struct WBoard {         // a board the network was asked about: its name, the wave that wrote it, where its numbers are
    uint a, b, now, row;
};
// The Neural Engine has a queue of its own: `PLACES_` places of `PLACE_VIEWS` boards each. A wave fills the ones it is given, and
// takes the answers out of the ones that are done.
#define PLACE_BITS 9
#define PLACE_VIEWS (1u << PLACE_BITS)
#define PLACES_ 32
#define PLACES_MOST 8    /* of a wave, to fill or to empty */
struct WAway {          // a board there: whose it is, where its numbers will be, its name
    uint node, row, a, b;
};
#define AWAY_ROW 0x80000000u /* `leaf_row`: the board's number among those that went away, not a row */
#define FRESH_ROW 0x40000000u /* its number among those that are new to the network */

struct WItem {          // several lines at one position
    uint node, q, at[2];
    uint up, x, y;      // the item before it, and the two turns taken there
    uint way;           // a number made of the turns that lead here: the same whatever order the threads came in
    uint n, len;        // the position's own, as in `WNode`
};
struct WLine {
    uint item, x, y;    // the item it comes from, and the two turns taken there
    uint node;          // where it is; with L_NEW: the position before the new one
    uint pair;          // with L_NEW: the turns
    uint at[2];
    uint state, len;    // `len`: steps in its tail
    uint leaf;          // its new position's place in this wave + 1, 0 none
    float v;
    uint id;            // the new position
    uint many;          // how many lines it stands for: more than one only where the game ends
};
enum { L_ON = 0, L_NEW = 1, L_GROW = 2, L_AGAIN = 3, L_VALUE = 4, L_STOP = 5 };
struct WStep { uint node, x, y; };
struct WSum {           // of an item: the lines that came back, and their results in 4096ths
    uint n;
    int w;
};

struct WCfg {
    float c, fpu, even, cap;      // `cap`: a turn gets at most 1 + cap * lines-so-far of a wave,
    float share;                  // a wave has at most this part of the lines so far
    uint first;                   // and at least so many
    uint pair_n, seq;             // positions with fewer lines, and any with no more than `seq` of this wave, pick one after another
    uint max_nodes, max_grown, max_acts, ring;  // ring: boards whose numbers are kept, a power of two
    uint known_mask, kid_mask, round;
    float grow;                   // and the position after a pair of turns at most 1 + grow * lines-so-far
    uint other;                   // a line that finds no room takes the next best turn of one fighter: 0 never, 1 where a board is away, 2 always
    uint fill;                    // 1: lines that a pair of turns has no room for go to other pairs; 0: there are fewer of them
    float odds[TURNS_MAX + 1];    // with `WAsk::first_x`: the other fighter's turns' shares, added up
};
// what a hand-over says (slot 30)
#ifdef __METAL_VERSION__
#define HALVES device half*
#else
#define HALVES ulong
#endif
struct WAsk {
    uint value;                   // 0 (the network's kernels look here)
    uint width, stop, root;       // lines at most; none once so many went through the root
    int first_x;                  // the fighter whose first turn is given, -1 none
    uint first_turn;
    uint level;                   // of a step of `wave_split`
    uint now;                     // the wave's number, not that of the one before
    uint away, late;              // the Neural Engine's places to fill, and to empty
    uint x_row, y_row;            // numbers from one board to the next there, in and out
    uint levels, waves;           // steps of `wave_split` that are handed over; waves in the hand-over
    uint into[PLACES_MOST], from[PLACES_MOST];
    HALVES x_at[PLACES_MOST];     // and where they lie: the inputs of those to fill, the answers of those to empty
    HALVES y_at[PLACES_MOST];
};
#define A_WALK 0
#define A_LISTS 1
#define A_LEAF 2
#define A_FIRST 3
#define A_SECOND 4
#define A_THIRD 5
#define A_BACK 6
#define A_GROW 7
#define A_UP 8
#define A_SPLIT 9                 /* and one for every level more */
#define A_ALL (A_SPLIT + LEVELS)
struct WCount {
    // the store
    uint nodes, grown, acts, rows;       // `rows`: boards the network has read since the start; the last `ring` of them are there
    // what the search did since the tree was planted
    uint lines, waves, full, bad;        // full: 1, the store had no room for the next wave
    uint stopped, met, capped, deep;     // lines dropped at a position that is away; those that ended where another did; over the limit; the longest way of one alone
    uint steps, alone, grows, again;     // steps by lines alone; lines that went alone; positions that got their lists; boards read twice
    // the wave: its number, how many were ever begun, the lines it was to have, and what came of them
    uint now, begun, wide, lines_now, leaves, growing;
    uint away, may, gone;                // boards that would go to the Neural Engine, that may; all that ever went
    uint items, reach, spare[2];         // positions with several lines; the level the last waves went down to, one less every 16 waves
    uint args[A_ALL][3];
};

struct Wave {
    constant WCfg* C;
    constant WAsk* A;
    device WCount* N;
    device WNode* nodes;
    device GPos* pos;
    device GAct* acts;
    device WKid* kids;
    device WBoard* boards;
    device GRow* rows;
    device GFresh* fresh;
    device GSeen* seen;
    device WAway* away;        // PLACE_VIEWS a place of the Neural Engine
    device uint* filled;       // boards there
    // of the wave
    device WItem* items;
    device WSum* sums;
    device uint* todo;         // `TODO_OF`, TODO_LEVEL a level
    device WLine* lines;
    device WStep* tails;       // TAIL a line
    device uint* leaf;         // the line of each new position
    device uint* grow;         // the line of each position that gets its lists
    device GPos* leaf_pos;
    device uint* leaf_row;     // two a new position: how many boards ago the network read this one (or `AWAY_ROW`, `FRESH_ROW`)
    device uint* away_view;    // the view of each board that goes to the Neural Engine
};
// bytes of the wave's own memory, and where each part of it begins
#define SC_ITEMS 0
#define SC_SUMS (SC_ITEMS + ITEMS * sizeof(WItem))
#define SC_TODO (SC_SUMS + ITEMS * sizeof(WSum))
#define SC_LINES (SC_TODO + TODO * sizeof(uint))
#define SC_TAILS (SC_LINES + WMAX * sizeof(WLine))
#define SC_LEAF (SC_TAILS + WMAX * TAIL * sizeof(WStep))
#define SC_GROW (SC_LEAF + WMAX * sizeof(uint))
#define SC_POS (SC_GROW + WMAX * sizeof(uint))
#define SC_ROW (SC_POS + WMAX * sizeof(GPos))
#define SC_AWAY (SC_ROW + 2 * WMAX * sizeof(uint))
#define SC_ALL (SC_AWAY + PLACES_MOST * PLACE_VIEWS * sizeof(uint))

// `total` more in a list whose kernel takes 1 << `by` of them a thread group: where they go
inline uint more(device uint* count, device uint* groups, uint total, uint by) {
    uint base = aadd(count, total), all = (1u << by) - 1;
    uint g = ((base + total + all) >> by) - ((base + all) >> by);
    if (g != 0) aadd(groups, g);
    return base;
}
// Whether `q` lines at a position that had `n` pick their turns one after another.
inline bool one_by_one(thread const Wave& t, uint n, uint q) { return q <= t.C->seq || (n < t.C->pair_n && q <= SEQ_MOST); }
// SIMD groups that work on a position with `q` lines that don't: each goes through some of one fighter's turns, and the fewer
// those are the sooner the level is done. (No more than half the lines: TODO_LEVEL.)
#define PARTS_2 5u
#define PARTS_4 16u
#define PARTS_8 40u
#define PARTS_16 160u
inline uint parts_of(uint q) { return q >= PARTS_16 ? 16 : (q >= PARTS_8 ? 8 : (q >= PARTS_4 ? 4 : (q >= PARTS_2 ? 2 : 1))); }

inline bool kid_free(thread const Wave& t, uint from) { return from >> NODE_BITS_ != t.C->round; }
inline WKid kid_of(uint4 e) { WKid k; k.from = e.x; k.id = e.y; k.at[0] = e.z; k.at[1] = e.w; return k; }
// the child that the pair of turns leads to; `id` 0: none
inline WKid find_kid(thread const Wave& t, uint node, uint i, uint j) {
    uint own = node | t.C->round << NODE_BITS_;
    for (uint h = key_of(node, i << 16 | j) & t.C->kid_mask;; h = (h + 1) & t.C->kid_mask) {
        device const uint4* b = (device const uint4*)(t.kids + h * KIDS);
        uint4 e[KIDS];
        EACH for (uint k = 0; k < KIDS; k++) e[k] = b[k];
        uint4 found = uint4(0u);
        bool open = false;
        EACH for (uint k = 0; k < KIDS; k++) {
            if (e[k].x == own && (e[k].z >> 24) == i && (e[k].w >> 24) == j) found = e[k];
            open = open || kid_free(t, e[k].x);
        }
        if (found.y != 0 || open) return kid_of(found);
    }
}
// a place in the table for a new child
inline uint add_kid(thread const Wave& t, uint node, uint pair, uint id, bool over) {
    uint own = node | t.C->round << NODE_BITS_;
    for (uint h = key_of(node, pair) & t.C->kid_mask;; h = (h + 1) & t.C->kid_mask) {
        for (uint k = 0; k < KIDS; k++) {
            uint at = h * KIDS + k;
            device WKid& e = t.kids[at];
            for (uint was = e.from; kid_free(t, was);) {
                if (!acas(&e.from, was, own)) continue;
                e.id = id + 1;
                e.at[0] = (pair >> 16) << 24 | (over ? ENDED : 0);
                e.at[1] = (pair & 0xffff) << 24;
                return at;
            }
        }
    }
}
// whether the network's numbers for a board are still there
inline bool row_kept(thread const Wave& t, uint row) { return t.N->rows - row <= t.C->ring - 4 * WMAX; }
inline float frac(float x) { return x - floor(x); }
// A line's result, in whole 4096ths: sums of some thousands of them are exact, so they don't hang on the order the threads add in.
inline float whole(float v) { return floor(v * 4096.0f + 0.5f) * (1.0f / 4096.0f); }

// ---------------------------------------------------------------- down the tree

inline void args_to(device uint* a, uint x, uint y) {
    a[0] = x;
    a[1] = y;
    a[2] = 1;
}
inline void put_item(thread const Wave& t, uint k, thread const WItem& c) {
    t.items[k] = c;
    WSum s;
    s.n = 0;
    s.w = 0;
    t.sums[k] = s;
}
#define TODO_OF(item, part) ((item) << 4 | (part))
inline void wave_open(thread const Wave& t) {
    device WCount& N = *t.N;
    N.begun += 1;
    uint n = t.nodes[t.A->root].n;
    uint wide = min(min(t.A->width, WMAX), max(t.C->first, (uint)(t.C->share * (float)n)));
    N.rows += t.fresh->n + min(N.away, N.may);
    N.away = 0;
    N.may = min(t.A->away, (uint)PLACES_MOST) * PLACE_VIEWS;
    EACH for (uint k = 0; k < PLACES_MOST; k++)
        if (k < t.A->away) t.filled[t.A->into[k]] = 0;
    t.fresh->now = t.A->now;
    t.fresh->n = 0;
    t.fresh->had = 0;
    if (n >= t.A->stop) wide = 0;
    else wide = min(wide, t.A->stop - n);
    N.full = N.nodes + wide > t.C->max_nodes || N.grown + wide > t.C->max_grown || N.acts + wide * (2 * TURNS_MAX / ACT_STEP) > t.C->max_acts ? 1 : 0;
    if (N.full != 0) wide = 0;
    N.wide = wide;
    N.waves += wide > 0 ? 1 : 0;
    N.lines_now = 0;
    N.leaves = 0;
    N.growing = 0;
    args_to(N.args[A_WALK], 0, 1);
    args_to(N.args[A_GROW], 0, 1);
    args_to(N.args[A_LISTS], 0, 1);
    args_to(N.args[A_LEAF], 0, 1);
    args_to(N.args[A_FIRST], 1, 0);
    args_to(N.args[A_SECOND], H2 / 32, 0);
    args_to(N.args[A_THIRD], OUT / 24, 0);
    args_to(N.args[A_BACK], 0, 1);
    args_to(N.args[A_UP], wide > 0 ? 1 : 0, 1);
    N.reach -= (N.begun & 15) == 0 && N.reach > 0 ? 1 : 0;
    EACH for (uint k = 1; k < LEVELS; k++) args_to(N.args[A_SPLIT + k], 0, 1);
    uint parts = wide == 0 ? 0 : (t.A->first_x < 0 && one_by_one(t, n, wide) ? 1 : parts_of(wide));
    if (wide != 0) {
        device const WNode& d = t.nodes[t.A->root];
        WItem r;
        r.node = t.A->root;
        r.q = wide;
        r.at[0] = d.at[0];
        r.at[1] = d.at[1];
        r.up = NONE;
        r.x = r.y = r.way = 0;
        r.n = n;
        r.len = d.len;
        put_item(t, 0, r);
        for (uint k = 0; k < parts; k++) t.todo[k] = TODO_OF(0, k);
    }
    N.items = 1;
    args_to(N.args[A_SPLIT], parts, 1);
    N.now = t.A->now;
}
inline void count_at(thread const Wave& t, uint x, uint y, uint n, float w) {
    aadd(&t.acts[x].n, n);
    faddd(&t.acts[x].w, w);
    aadd(&t.acts[y].n, n);
    faddd(&t.acts[y].w, -w);
}
// `n` lines with the results `w`, in 4096ths, came back to `item`: they count there and at every item before it. Nobody waits for
// anybody: `wave_up` puts what came together into the tree.
inline void came_back(thread const Wave& t, uint item, uint n, int w) {
    if (n == 0) return;
    for (; item != NONE; item = t.items[item].up) {
        aadd(&t.sums[item].n, n);
        aadd((device uint*)&t.sums[item].w, (uint)w);
    }
}
// ... an item a thread, once all lines are back
inline void wave_up(thread const Wave& t, uint k) {
    if (k >= t.N->items) return;
    WSum s = t.sums[k];
    if (s.n == 0) return;
    WItem I = t.items[k];
    float w = (float)s.w * (1.0f / 4096.0f);
    device WNode& d = t.nodes[I.node];
    d.n += s.n;
    d.w += w;
    if (I.up == NONE) t.N->lines += s.n;
    else count_at(t, I.x, I.y, s.n, w);
}

// Pairs of turns, a thread each: the child + 1 or 0, where its lists are, and how many lines of a wave may go there: one where
// there is nothing yet, none while its board is with the Neural Engine, 1 + grow * the lines it had, or any number where the game is over.
// The lines it had, its lists' lengths, and what a line there is worth so far, if that is known (`here`: 1).
struct Pairs {
    vu id, k0, k1, room, n, len, here;
    vf mean;
};
inline void no_pairs(thread Pairs& p) {
    p.id = p.k0 = p.k1 = p.n = p.len = p.here = vu(0u);
    p.room = vu(1u);
    p.mean = vf(0.0f);
}
inline void look_up(thread const Wave& t, uint node, vu i, vu j, vb who, thread Pairs& p) {
    LANES(who) {
        WKid k = find_kid(t, node, AT(i), AT(j));
        uint at = k.at[0] & 0xffffffu, n = 0, len = 0, here = 0;
        float mean = 0.0f;
        if (k.id != 0) {
            device const WNode& d = t.nodes[k.id - 1];
            uint4 head = *(device const uint4*)&d;
            here = d.state != W_AWAY ? 1 : 0;
            n = head.x;
            len = head.w;
            mean = (as_type<float>(head.z) + as_type<float>(head.y)) / (float)(1 + n);
        }
        AT(p.id) = k.id;
        AT(p.k0) = at;
        AT(p.k1) = k.at[1] & 0xffffffu;
        AT(p.room) = at == ENDED ? 1u << 20 : (at != 0 ? 1u + (uint)(t.C->grow * (float)n) : (k.id == 0 ? 1u : here));
        AT(p.n) = n;
        AT(p.len) = len;
        AT(p.here) = here;
        AT(p.mean) = mean;
    }
}
// Lines go on: `many` of them by the turns `i` and `j` of position `node`, for every thread a pair of its own. Without `deeper` (there
// is no room for more items, or no level after this one) those that would go on together are one, by itself.
inline void go_on(thread const Wave& t, uint item, uint way, uint node, uint at0, uint at1, vu i, vu j, vu many, thread const Pairs& p, bool deeper, uint m) {
    vu id = p.id, k0 = p.k0, k1 = p.k1;
    vb some = many > vu(0u), over = k0 == vu(ENDED);
    if (!lanes_any(some)) return;
    vb down = some && many > vu(deeper ? 1u : NONE) && k0 != vu(0u) && !over;
    vb line = some && !down;
    vu one = select(vu(0u), vu(1u), down), two = select(vu(0u), vu(1u), line), three = select(vu(0u), many - vu(1u), line && !over);
    uint n1 = simd_sum(one), n2 = simd_sum(two), n3 = simd_sum(three);
    vu p1 = simd_prefix_exclusive_sum(one), p2 = simd_prefix_exclusive_sum(two);
    uint b1 = 0, b2 = 0, b3 = 0;
    vb alone = many < vu(t.C->seq + 1) || (p.n < vu(t.C->pair_n) && many < vu(SEQ_MOST + 1));
    vu parts = select(vu(1u), vu(2u), many >= vu(PARTS_2));
    parts = select(select(select(parts, vu(4u), many >= vu(PARTS_4)), vu(8u), many >= vu(PARTS_8)), vu(16u), many >= vu(PARTS_16));
    parts = select(vu(0u), select(parts, vu(1u), alone), down);
    uint n4 = n1 != 0 ? simd_sum(parts) : 0;
    vu p4 = simd_prefix_exclusive_sum(parts);
    ONE_LANE {
        if (n1 != 0) {
            b1 = more(&t.N->items, &t.N->args[A_UP][0], n1, 5);
            b3 = aadd(&t.N->args[A_SPLIT + t.A->level + 1][0], n4);
        }
        if (n2 != 0) {
            b2 = more(&t.N->lines_now, &t.N->args[A_WALK][0], n2, 5);
            aadd(&t.N->args[A_BACK][0], ((b2 + n2 + 31) >> 5) - ((b2 + 31) >> 5));
        }
        if (n3 != 0) aadd(&t.N->met, n3);
    }
    b1 = from_one(b1);
    b2 = from_one(b2);
    if (n1 != 0) {
        b3 = from_one(b3) + (t.A->level + 1) * TODO_LEVEL;
        LANES(down) {
            WItem c;
            c.node = AT(id) - 1;
            c.q = AT(many);
            c.at[0] = AT(k0);
            c.at[1] = AT(k1);
            c.up = item;
            c.x = at0 * ACT_STEP + AT(i);
            c.y = at1 * ACT_STEP + AT(j);
            c.way = way * 29 + (AT(i) << 5) + AT(i) + AT(j) * 5 + 1;
            c.n = AT(p.n);
            c.len = AT(p.len);
            put_item(t, b1 + AT(p1), c);
        }
        LANES(down) {
            for (uint k = 0; k < AT(parts); k++) t.todo[b3 + AT(p4) + k] = TODO_OF(b1 + AT(p1), k);
        }
    }
    LANES(line) {
        device WLine& L = t.lines[b2 + AT(p2)];
        L.item = item;
        L.x = at0 * ACT_STEP + AT(i);
        L.y = at1 * ACT_STEP + AT(j);
        L.node = AT(id) != 0 ? AT(id) - 1 : node;
        L.pair = AT(i) << 16 | AT(j);
        L.at[0] = AT(over) ? 0 : AT(k0);
        L.at[1] = AT(k1);
        L.many = AT(over) ? AT(many) : 1;
        L.state = AT(id) != 0 ? L_ON : L_NEW;
        L.len = 0;
        L.leaf = 0;
        L.v = 0.0f;
        L.id = 0;
    }
}

// The lists of a position, `R` turns of each a thread, and how `q` lines share them.
template <uint R>
inline void wave_split_by(thread const Wave& t, uint item, thread const WItem& I, uint part, bool deeper, uint m) {
    uint node = I.node, q = I.q, at0 = I.at[0], at1 = I.at[1], n = I.n, len[2] = {I.len & 0xffff, I.len >> 16};
    vu me = lane_numbers(m);
    vf prior[2 * R], w[2 * R];
    vu had[2 * R];
    EACH for (uint k = 0; k < 2 * R; k++) {
        uint x = k & 1, r = k >> 1;
        vu e = me + vu(32 * r);
        prior[k] = vf(-1.0f);
        w[k] = vf(0.0f);
        had[k] = vu(0u);
        uint at = (x == 0 ? at0 : at1) * ACT_STEP;
        LANES(e < vu(len[x])) {
            float4 a = as_floats(((device const uint4*)(t.acts + at))[AT(e)]);
            AT(prior[k]) = a.y;
            AT(had[k]) = as_type<uint>(a.z);
            AT(w[k]) = a.w;
        }
    }
    float value = t.nodes[node].v, un[2] = {value - t.C->fpu, -value - t.C->fpu}, c = t.C->c;
    bool given = I.up == NONE && t.A->first_x >= 0;
    if (!given && one_by_one(t, n, q)) {
        // One after another: a line under way counts as a visit with the average of the pair of turns it took. What there is after a
        // pair is known only once it is looked up, and to do that for one line after the other takes long. So all pick first, as if
        // nothing was there after the pairs that are not known yet; those are looked up together, and all pick again, until nobody
        // comes to a pair that is not known.
        // One that finds no more room there is worth a loss: the next ones go elsewhere.
        vu i = vu(0u), j = vu(0u), many = vu(0u), last = vu(0u);  // each thread's pair, its lines, and the round it was last picked in
        Pairs p;
        no_pairs(p);
        for (uint round = 1;; round++) {
            vf sum[2 * R];
            vu lines[2 * R];
            EACH for (uint k = 0; k < 2 * R; k++) {
                sum[k] = w[k];
                lines[k] = had[k];
            }
            many = vu(0u);
            vb fresh = many > vu(0u);
            bool all_known = true;
            for (uint k = 0; k < q; k++) {
                float c_root = c * sqrt((float)max(n + k, 1u)), best[2];
                uint to[2];
                vf u[2 * R];
                EACH for (uint x = 0; x < 2; x++) {
                    float top = -1e30f;
                    EACH for (uint r = 0; r < R; r++) {
                        uint a = 2 * r + x;
                        vf so_far = to_f(lines[a]);
                        u[a] = select(select(vf(un[x]), sum[a] / so_far, lines[a] > vu(0u)) + vf(c_root) * prior[a] / (vf(1.0f) + so_far), vf(-1e30f), prior[a] < vf(0.0f));
                        top = max(top, simd_max(u[a]));
                    }
                    best[x] = top;
                    to[x] = NONE;
                    EACH for (uint r = 0; r < R; r++) to[x] = min(to[x], simd_min(select(vu(NONE), me + vu(32 * r), u[2 * r + x] == vf(top))));
                }
                vb same = i == vu(to[0]) && j == vu(to[1]) && last > vu(0u);
                if (t.C->other != 0) {
                    vb full = same && !fresh && many >= p.room;
                    if (t.C->other == 1) full = full && p.room == vu(0u);
                    if (lanes_any(full)) {
                        // the next best turn of the fighter who loses less by it
                        uint next[2];
                        float less[2];
                        EACH for (uint x = 0; x < 2; x++) {
                            float top = -1e30f;
                            EACH for (uint r = 0; r < R; r++) {
                                uint a = 2 * r + x;
                                u[a] = select(u[a], vf(-1e30f), me + vu(32 * r) == vu(to[x]));
                                top = max(top, simd_max(u[a]));
                            }
                            less[x] = best[x] - top;
                            next[x] = NONE;
                            EACH for (uint r = 0; r < R; r++) next[x] = min(next[x], simd_min(select(vu(NONE), me + vu(32 * r), u[2 * r + x] == vf(top))));
                        }
                        uint x = less[0] <= less[1] ? 0 : 1;
                        if (less[x] < 1e20f) {
                            to[x] = next[x];
                            same = i == vu(to[0]) && j == vu(to[1]) && last > vu(0u);
                        }
                    }
                }
                if (!lanes_any(same)) {
                    // the thread whose pair was picked longest ago takes this one (there are twice as many as lines)
                    uint oldest = simd_min(last);
                    same = me == vu(simd_min(select(vu(NONE), me, last == vu(oldest))));
                    i = select(i, vu(to[0]), same);
                    j = select(j, vu(to[1]), same);
                    many = select(many, vu(0u), same);
                    fresh = fresh || same;
                    all_known = false;
                }
                many = select(many, many + vu(1u), same);
                last = select(last, vu(round), same);
                if (k + 1 == q) break;
                float mean = simd_max(select(vf(-1e30f), p.mean, same && !fresh && p.here > vu(0u)));
                bool there = mean > -1e29f;
                EACH for (uint x = 0; x < 2; x++) {
                    EACH for (uint r = 0; r < R; r++) {
                        uint a = 2 * r + x;
                        vb one = me + vu(32 * r) == vu(to[x]);
                        vf own = select(vf(un[x]), sum[a] / to_f(lines[a]), lines[a] > vu(0u));
                        sum[a] = select(sum[a], sum[a] + (there ? vf(x == 0 ? mean : -mean) : own), one);
                        lines[a] = select(lines[a], lines[a] + vu(1u), one);
                    }
                }
            }
            if (all_known) break;
            look_up(t, node, i, j, fresh, p);
        }
        vu over = select(vu(0u), many - p.room, many > p.room);
        uint lost = simd_sum(over);
        ONE_LANE if (lost != 0) aadd(&t.N->capped, lost);
        go_on(t, item, I.way, node, at0, at1, i, j, many - over, p, deeper, m);
        return;
    }
    // All at once: each fighter's turns get the lines that they would one after another, with their averages as they are, but for
    // the slow growth of the root of n; and none more than 1 + cap * the lines it had. (Where the averages of turns that had
    // thousands of lines change by a hair, one of them would get the whole wave otherwise, and so on down to a position with a
    // few lines, where next to all of them would end.) Then the two fighters' lines are put together so that each turn of the one
    // meets the turns of the other in proportion.
    float c_root = c * sqrt((float)max(n, 1u) + 0.5f * (float)q), most = (float)q;
    vf worth[2 * R], pull[2 * R], room[2 * R], add[2 * R];
    uint got[2];
    float salt = 0.754878f * (float)((t.N->now + I.way) & 1023);
    EACH for (uint x = 0; x < 2; x++) {
        float lo = -1e30f, up = -1e30f, least = 1e30f;
        EACH for (uint r = 0; r < R; r++) {
            uint a = 2 * r + x;
            vb in = prior[a] >= vf(0.0f);
            vf lines = to_f(had[a]);
            worth[a] = select(vf(-1e20f), select(vf(un[x]), w[a] / lines, had[a] > vu(0u)), in);
            pull[a] = select(vf(0.0f), vf(c_root) * prior[a], in);
            room[a] = select(vf(0.0f), clamp(floor(vf(1.0f) + vf(t.C->cap) * lines), 0.0f, most), in);
            lo = max(lo, simd_max(worth[a] + pull[a] / (lines + vf(most))));
            up = max(up, simd_max(worth[a] + pull[a] / (lines + vf(1.0f))));
            least = min(least, -simd_max(select(vf(-1e30f), vf(0.0f) - worth[a] - pull[a] / (lines + room[a]), in)));
        }
        // how many lines all turns get until none is worth more than `level`
#define UNTIL(level, a) select(min_of(floor(pull[a] / (vf(level) - worth[a])) - to_f(had[a]), room[a]), room[a], vf(level) <= worth[a])
        // (more than q lines above `lo`, no more than q above `over`)
        float over = up + 1.0f;
        for (uint k = 0; k < 16; k++) {
            float mid = k == 0 ? lo : (k == 1 ? up : 0.5f * (lo + up));
            uint sum = 0;
            EACH for (uint r = 0; r < R; r++) sum += simd_sum(vu(UNTIL(mid, 2 * r + x)));
            if (k == 0) {
                if (sum > q) continue;
                up = lo;  // (their rooms are full before)
                lo = least;
            } else if (sum > q) {
                lo = mid;
                continue;
            }
            over = up = mid;
            if (q - sum <= 1) break;
        }
        // and the rest goes to those that come next, in proportion
        uint sum = 0, next = 0;
        EACH for (uint r = 0; r < R; r++) {
            add[2 * r + x] = UNTIL(over, 2 * r + x);
            sum += simd_sum(vu(add[2 * r + x]));
            next += simd_sum(vu(UNTIL(lo, 2 * r + x)));
        }
        if (sum < q && next > sum) {
            float part = min((float)(q - sum) / (float)(next - sum), 1.0f), off = frac(salt);
            uint at = 0;
            EACH for (uint r = 0; r < R; r++) {
                vu more = vu(UNTIL(lo, 2 * r + x) - add[2 * r + x]), from = simd_prefix_exclusive_sum(more) + vu(at);
                at += simd_sum(more);
                add[2 * r + x] = add[2 * r + x] + floor(to_f(from + more) * vf(part) + vf(off)) - floor(to_f(from) * vf(part) + vf(off));
            }
            sum = 0;
            EACH for (uint r = 0; r < R; r++) sum += simd_sum(vu(add[2 * r + x]));
        }
#undef UNTIL
        got[x] = max(sum, 1u);
    }
    if (given) {
        // the first turn of one fighter is given, the other's come in the shares they had
        uint x = (uint)t.A->first_x, o = 1 - x;
        float at = frac(0.618034f * (float)(t.N->now & 1023));
        EACH for (uint r = 0; r < R; r++) {
            add[2 * r + x] = select(vf(0.0f), vf(most), me + vu(32 * r) == vu(t.A->first_turn));
            vu e = me + vu(32 * r);
            add[2 * r + o] = vf(0.0f);
            LANES(e < vu(len[o])) AT(add[2 * r + o]) = floor(most * t.C->odds[AT(e) + 1] + at) - floor(most * t.C->odds[AT(e)] + at);
        }
        got[0] = got[1] = q;
        uint sum = 0;
        EACH for (uint r = 0; r < R; r++) sum += simd_sum(vu(add[2 * r + o]));
        got[o] = max(sum, 1u);
    }
    // The turns of fighter `o` are gone through one after another, and what a pair has no room for goes to other turns of the other
    // one, who answers worse for it. So the two take turns at that, or the search would lean to one of them.
    uint o = given ? 0 : ((t.N->now + I.way) & 1), z = 1 - o;
    vf before[R];
    float all = (float)got[z];
    {
        uint sum = 0;
        EACH for (uint r = 0; r < R; r++) {
            vu a = vu(add[2 * r + z]);
            before[r] = to_f(simd_prefix_exclusive_sum(a) + vu(sum));
            sum += simd_sum(a);
        }
    }
    uint parts = parts_of(q), row = 0;
    EACH for (uint r = 0; r < R; r++) {
        uint left = LANE_BITS(add[2 * r + o] > vf(0.0f));
        while (left != 0) {
            uint i = ctz(left);
            left &= left - 1;
            if ((row++ & (parts - 1)) != part) continue;
            float lines = share_out(add[2 * r + o], i), off = frac(0.618034f * (float)i + salt);
            vu many[R], one = vu(32 * r + i);
            Pairs p[R];
            uint lost = 0;
            EACH for (uint s = 0; s < R; s++) {
                vf a = vf(lines) * before[s] / vf(all) + vf(off), b = vf(lines) * (before[s] + add[2 * s + z]) / vf(all) + vf(off);
                many[s] = vu(floor(b) - floor(a));
                no_pairs(p[s]);
                if (!lanes_any(many[s] > vu(0u))) continue;
                look_up(t, node, o == 0 ? one : me + vu(32 * s), o == 0 ? me + vu(32 * s) : one, many[s] > vu(0u), p[s]);
                lost += simd_sum(select(vu(0u), many[s] - p[s].room, many[s] > p[s].room));
            }
            if (lost != 0 && t.C->fill == 0) {
                EACH for (uint s = 0; s < R; s++) many[s] = select(many[s], p[s].room, many[s] > p[s].room);
                ONE_LANE aadd(&t.N->capped, lost);
            } else if (lost != 0) {
                // some have no room for all that would come: the others that lines of this wave were meant for take them, the first ones first
                uint at = 0;
                EACH for (uint s = 0; s < R; s++) {
                    vb wanted = add[2 * s + z] > vf(0.0f);
                    look_up(t, node, o == 0 ? one : me + vu(32 * s), o == 0 ? me + vu(32 * s) : one, wanted && many[s] == vu(0u), p[s]);
                    vu more = select(vu(0u), p[s].room - many[s], many[s] < p[s].room && (wanted || many[s] > vu(0u)));
                    more = select(more, vu(lost), more > vu(lost));
                    vu from = simd_prefix_exclusive_sum(more) + vu(at);
                    at += simd_sum(more);
                    many[s] = select(many[s], p[s].room, many[s] > p[s].room) + select(vu(0u), select(more, vu(lost) - from, from + more > vu(lost)), from < vu(lost));
                }
                if (at < lost) ONE_LANE aadd(&t.N->capped, lost - at);
            }
            EACH for (uint s = 0; s < R; s++) go_on(t, item, I.way, node, at0, at1, o == 0 ? one : me + vu(32 * s), o == 0 ? me + vu(32 * s) : one, many[s], p[s], deeper, m);
        }
    }
}
// `g`: the SIMD group, `m`: the thread's number in it
inline void wave_split(thread const Wave& t, uint g, uint m) {
    uint level = t.A->level, had = 0;
    ONE_LANE had = aload(&t.N->items);
    uint e = t.todo[level * TODO_LEVEL + g], item = e >> 4, part = e & 15, most = 0;
    WItem I = t.items[item];
    bool deeper = from_one(had) <= ITEMS - ITEMS_LEFT && level + 1 < t.A->levels;
    most = max(I.len & 0xffff, I.len >> 16);
    if (most <= 32) wave_split_by<1>(t, item, I, part, deeper, m);
    else if (most <= 64) wave_split_by<2>(t, item, I, part, deeper, m);
    else wave_split_by<TURNS_MAX / 32>(t, item, I, part, deeper, m);
    if (g == 0) ONE_LANE amax(&t.N->reach, level);
}

// The best turn of a list for one more line. The turns stand by their share, and all but a few before the last one that was tried
// have been tried too, so nobody looks further than the eight turns where that ends.
struct Best {
    float top;
    uint at;
};
inline void better(thread Best& b, uint4 e, uint i, uint len, float c_root, float unseen) {
    float n = (float)e.z, u = (e.z > 0 ? as_type<float>(e.w) / n : unseen) + c_root * as_type<float>(e.y) / (1.0f + n);
    if (i < len && u > b.top) {
        b.top = u;
        b.at = i;
    }
}
inline void wave_walk(thread const Wave& t, uint me) {
    if (me >= t.N->lines_now) return;
    device WLine& L = t.lines[me];
    uint state = L.state;
    device WStep* tail = t.tails + me * TAIL;
    uint node = L.node, at0 = L.at[0], at1 = L.at[1], len = 0;
    float v = 0.0f;
    while (state == L_ON) {
        device const WNode& d = t.nodes[node];
        if (at0 == 0) {
            // (no lists: the game ends here, its answer is not there yet, or this is the second line that comes)
            uint s = d.state;
            v = d.v;
            state = s == W_AWAY ? L_STOP : (s != W_READY ? L_VALUE : (row_kept(t, d.at[0]) && row_kept(t, d.at[1]) ? L_GROW : L_AGAIN));
            break;
        }
        device const uint4 *a = (device const uint4*)(t.acts + at0 * ACT_STEP), *b = (device const uint4*)(t.acts + at1 * ACT_STEP);
        uint4 head = *(device const uint4*)&d;
        uint n = 0, len0 = 0, len1 = 0;
        float w = 0.0f, own = 0.0f, c_root = 0.0f;
        Best x = {-1e30f, 0u}, y = {-1e30f, 0u};
        bool on0 = true, on1 = true;
        // (eight turns of each list are asked for together with the position: most lines need no more)
        for (uint from = 0; on0 || on1; from += 8) {
            uint4 p[8], q[8];
            EACH for (uint k = 0; k < 8; k++) p[k] = a[from + k];
            EACH for (uint k = 0; k < 8; k++) q[k] = b[from + k];
            if (from == 0) {
                n = head.x;
                w = as_type<float>(head.y);
                own = as_type<float>(head.z);
                len0 = head.w & 0xffff;
                len1 = head.w >> 16;
                c_root = t.C->c * sqrt((float)max(n, 1u));
            }
            if (on0) EACH for (uint k = 0; k < 8; k++) better(x, p[k], from + k, len0, c_root, own - t.C->fpu);
            if (on1) EACH for (uint k = 0; k < 8; k++) better(y, q[k], from + k, len1, c_root, -own - t.C->fpu);
            on0 = on0 && p[7].z > 0 && from + 8 < len0;
            on1 = on1 && q[7].z > 0 && from + 8 < len1;
        }
        if (len >= TAIL - 1) {
            v = whole((own + w) / (float)(1 + n));
            state = L_VALUE;
            break;
        }
        WStep s;
        s.node = node;
        s.x = at0 * ACT_STEP + x.at;
        s.y = at1 * ACT_STEP + y.at;
        tail[len++] = s;
        WKid k = find_kid(t, node, x.at, y.at);
        if (k.id == 0) {
            L.pair = x.at << 16 | y.at;
            state = L_NEW;
            break;
        }
        node = k.id - 1;
        at0 = k.at[0] & 0xffffffu;
        if (at0 == ENDED) at0 = 0;
        at1 = k.at[1] & 0xffffffu;
    }
    L.node = node;
    L.state = state;
    L.len = len;
    L.v = v;
    if (state == L_NEW || state == L_GROW || state == L_AGAIN) {
        uint k = more(&t.N->leaves, &t.N->args[A_LEAF][0], 1, 5);
        t.leaf[k] = me;
        L.leaf = k + 1;
    }
    if (state == L_GROW) {
        // (the game is played on to 32 of them at a time, then each has a SIMD group for either fighter's list)
        uint k = more(&t.N->growing, &t.N->args[A_GROW][0], 1, 5);
        aadd(&t.N->args[A_LISTS][0], 2);
        t.grow[k] = me;
    }
    if (state == L_STOP) aadd(&t.N->stopped, 1);
    if (len > 0) aadd(&t.N->steps, len);
}

// ---------------------------------------------------------------- new positions

// the turns `pair` of a position with lists
inline void codes_of(thread const Wave& t, uint node, uint pair, thread uint* code) {
    code[0] = t.acts[t.nodes[node].at[0] * ACT_STEP + (pair >> 16)].code;
    code[1] = t.acts[t.nodes[node].at[1] * ACT_STEP + (pair & 0xffff)].code;
}
// a position where a second line comes gets a place in the store, and the game is played on to it from the one before
inline void wave_grow(thread const Wave& t, thread const World& c, uint k) {
    if (k >= t.N->growing) return;
    uint node = t.lines[t.grow[k]].node;
    device WNode& d = t.nodes[node];
    if (d.parent == NONE) return;  // (the first one of all is there)
    uint code[2], g = aadd(&t.N->grown, 1);
    codes_of(t, d.parent, d.pair, code);
    step(c, t.pos[t.nodes[d.parent].grown - 1], t.pos[g], code[0], code[1]);
    d.grown = g + 1;
}
// the place of a list of `len` turns: a thread group in `wave_lists`
inline void lists_at(thread const Wave& t, uint node, uint x, uint at, uint len) {
    device WNode& d = t.nodes[node];
    d.at[x] = at;
    aadd(&d.len, x == 0 ? len : len << 16);
    if (d.place != NONE) t.kids[d.place].at[x] |= at;
}
// The turns are played: a line's new position is the first that comes after the one that just got its lists, or the one its
// turns lead to.
inline void wave_leaf(thread const Wave& t, thread const World& c, uint k) {
    if (k >= t.N->leaves) return;
    uint me = t.leaf[k];
    device WLine& L = t.lines[me];
    uint node = L.node, pair = L.pair, id = node, state = L.state, code[2];
    if (state == L_GROW) {
        pair = 0;
        WStep s;
        s.node = node;
        s.x = t.nodes[node].at[0] * ACT_STEP;
        s.y = t.nodes[node].at[1] * ACT_STEP;
        // (there is room: a tail of `TAIL` ends before)
        t.tails[me * TAIL + L.len] = s;
        L.len += 1;
    }
    if (state == L_AGAIN) {
        // (the network's numbers for this position are gone: it is read once more)
        node = t.nodes[id].parent;
        pair = t.nodes[id].pair;
    } else {
        id = aadd(&t.N->nodes, 1);
    }
    codes_of(t, node, pair, code);
    uint how = step(c, t.pos[t.nodes[node].grown - 1], t.leaf_pos[k], code[0], code[1]);
    uint result = how & 255;
    if ((how & 256) != 0) aadd(&t.N->bad, 1);
    if (state != L_AGAIN) {
        WNode d;
        d.n = 0;
        d.w = 0.0f;
        d.v = outcome_of(result);
        d.len = 0;
        d.parent = node;
        d.pair = pair;
        d.at[0] = d.at[1] = 0;
        d.place = add_kid(t, node, pair, id, result != 0);
        d.grown = 0;
        d.state = result;
        d.spare = 0;
        t.nodes[id] = d;
    }
    L.id = id;
    // (what it counts as while its boards are with the Neural Engine: the average of the one before it)
    device const WNode& b = t.nodes[node];
    L.v = state == L_AGAIN ? t.nodes[id].v : (result != 0 ? outcome_of(result) : whole((b.v + b.w) / (float)(1 + b.n)));
    t.leaf_row[2 * k] = result != 0 ? NONE : 0u;
}
// One fighter's sight of a new position: what the network is told, and whether it was told the same before. `v`: twice the
// position's place, and the fighter.
inline void wave_read(thread const Wave& t, thread const World& c, uint v, device ushort* idx, device float* val, device ushort* cnt) {
    uint k = v >> 1;
    if (k >= t.N->leaves || t.nodes[t.lines[t.leaf[k]].id].state != W_READY) return;
    Out o = inputs_at(idx + v * CAPIN, val + v * CAPIN, true);
    o.name.a += SALT;
    cnt[v] = (ushort)encode(c, t.leaf_pos[k], (int)(v & 1), o);
    WBoard b = t.boards[o.name.a & t.C->known_mask];
    t.seen[v].a = o.name.a;
    t.seen[v].b = o.name.b;
    if (b.now != 0 && b.a == o.name.a && b.b == o.name.b && row_kept(t, b.row)) {
        t.leaf_row[v] = t.N->rows - b.row;
        aadd(&t.fresh->had, 1);
        return;
    }
    if (t.N->may != 0) {
        uint a = aadd(&t.N->away, 1);
        if (a < t.N->may) {
            aadd(&t.nodes[t.lines[t.leaf[k]].id].spare, 1);
            t.away_view[a] = v;
            t.leaf_row[v] = AWAY_ROW | a;
            return;
        }
    }
    uint row = aadd(&t.fresh->n, 1);
    if ((row & 3) == 0) aadd(&t.N->args[A_FIRST][1], 1);
    if ((row & 15) == 0) {
        aadd(&t.N->args[A_SECOND][1], 1);
        aadd(&t.N->args[A_THIRD][1], 1);
    }
    t.seen[row].view = v;
    t.leaf_row[v] = FRESH_ROW | row;
}
// A board goes to the Neural Engine: where it stands there (its inputs come there, a row of numbers a board), NONE: there is none.
// `v` is its view.
inline uint wave_send(thread const Wave& t, uint a, thread uint& v) {
    if (a >= min(t.N->away, t.N->may)) return NONE;
    uint place = t.A->into[a >> PLACE_BITS], at = (place << PLACE_BITS) + (a & (PLACE_VIEWS - 1));
    v = t.away_view[a];
    WAway w;
    w.node = t.lines[t.leaf[v >> 1]].id;
    w.row = t.N->rows + t.fresh->n + a;
    w.a = t.seen[v].a;
    w.b = t.seen[v].b;
    t.away[at] = w;
    aadd(&t.filled[place], 1);
    aadd(&t.N->gone, 1);
    return at;
}
// Its answers: first all are kept, as `row_of` does it; `y`: the board's numbers.
inline bool late_at(thread const Wave& t, uint i, thread WAway& w, thread uint& at) {
    uint place = t.A->from[i >> PLACE_BITS], k = i & (PLACE_VIEWS - 1);
    at = (place << PLACE_BITS) + k;
    if (k >= t.filled[place]) return false;
    w = t.away[at];
    return true;
}
inline void wave_late(thread const Wave& t, thread const WAway& w) {
    device WBoard& b = t.boards[w.a & t.C->known_mask];
    if (aswap(&b.now, t.A->now) == t.A->now) return;
    b.a = w.a;
    b.b = w.b;
    b.row = w.row;
}
inline float value_of(thread const Wave& t, uint a, uint b) {
    return whole(tanh((row_score(t.rows + (size_t)(a & (t.C->ring - 1)) * OUT) - row_score(t.rows + (size_t)(b & (t.C->ring - 1)) * OUT)) * 0.5f));
}
// Then what a position is worth more or less than it was counted for is added to all before it.
inline void wave_mend(thread const Wave& t, uint i) {
    WAway w;
    uint at;
    if (!late_at(t, i, w, at) || aadd(&t.nodes[w.node].spare, ~0u) != 1) return;
    device WNode& d = t.nodes[w.node];
    float v = value_of(t, d.at[0], d.at[1]), more = v - d.v;
    d.v = v;
    d.state = W_READY;
    uint id = w.node, up = d.parent, pair = d.pair;
    while (id != t.A->root && up != NONE) {
        device WNode& u = t.nodes[up];
        faddd(&t.acts[u.at[0] * ACT_STEP + (pair >> 16)].w, more);
        faddd(&t.acts[u.at[1] * ACT_STEP + (pair & 0xffff)].w, -more);
        faddd(&u.w, more);
        id = up;
        up = u.parent;
        pair = u.pair;
    }
}
// ---------------------------------------------------------------- and back

// The number of a board of a new position, by what `leaf_row` has. If it was new to the network, its numbers are kept now. (Of several
// that want the same place in the table one gets it, the first.) `score`: what the network says of it.
inline uint row_of(thread const Wave& t, device const float* out, uint v, thread float& score) {
    uint r = t.leaf_row[v], first = t.N->rows;
    if ((r & AWAY_ROW) != 0) return first + t.fresh->n + (r & ~AWAY_ROW);
    if ((r & FRESH_ROW) == 0) {
        score = row_score(t.rows + (size_t)((first - r) & (t.C->ring - 1)) * OUT);
        return first - r;
    }
    device const float* from = out + (size_t)(r & ~FRESH_ROW) * OUT;
    uint row = first + (r & ~FRESH_ROW);
    score = from[0];
    row_put(t.rows + (size_t)(row & (t.C->ring - 1)) * OUT, from);
    uint a = t.seen[v].a;
    device WBoard& b = t.boards[a & t.C->known_mask];
    if (aswap(&b.now, t.A->now) != t.A->now) {
        b.a = a;
        b.b = t.seen[v].b;
        b.row = row;
    }
    return row;
}
inline void wave_back(thread const Wave& t, device const float* out, uint me) {
    if (me >= t.N->lines_now) return;
    device WLine& L = t.lines[me];
    uint state = L.state;
    float v = L.v;
    if (L.leaf != 0) {
        device WNode& d = t.nodes[L.id];
        if (d.state == W_READY) {
            float score[2] = {0.0f, 0.0f};
            uint a = row_of(t, out, 2 * (L.leaf - 1), score[0]), b = row_of(t, out, 2 * (L.leaf - 1) + 1, score[1]);
            if (d.spare == 0) v = whole(tanh((score[0] - score[1]) * 0.5f));
            else d.state = W_AWAY;
            d.v = v;
            d.at[0] = a;
            d.at[1] = b;
        }
        if (state == L_AGAIN) aadd(&t.N->again, 1);
    }
    if (L.item == NONE) return;  // (the first position of all)
    device const WStep* tail = t.tails + me * TAIL;
    uint len = L.len, n = state == L_STOP ? 0 : L.many;
    float w = v * (float)n;
    if (n != 0) {
        count_at(t, L.x, L.y, n, w);
        for (uint k = 0; k < len; k++) {
            WStep s = tail[k];
            aadd(&t.nodes[s.node].n, n);
            faddd(&t.nodes[s.node].w, w);
            count_at(t, s.x, s.y, n, w);
        }
        amax(&t.N->deep, len + 1);
    }
    came_back(t, L.item, n, (int)floor(w * 4096.0f + 0.5f));
}
