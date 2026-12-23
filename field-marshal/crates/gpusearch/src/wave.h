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
//   wave_next            one thread      how many items each of the next steps has
//   wave_grow, _lists    a position      where a second line comes to: its place in the store, its lists of turns
//   wave_show            a position      and there they are for all lines after that
//   wave_leaf, _read     a new position  the turns played; the board as each fighter sees it, and whether the network knows it
//   wave_send            a board         some of the new boards go to the Neural Engine
//   (the network, for the other boards that are new)
//   wave_back            a line          the network's numbers are kept; its result, counted at all the positions it went by
//   wave_up              an item, a new  what came back to it goes into the tree; new positions are there for other lines
//                        position
// The tree has no crossings, so in a wave a position is met by one item of `wave_split` or by one line of `wave_walk` and by nothing
// else: what is read there needs no lock, and only the sums do.
//
// The way down (`wave_open` to `wave_walk`) is long and narrow: a few SIMD groups a level, who wait for memory. The rest is wide.
// So two waves run at once (`WAsk::both`): while the one has its positions worked out, the next one goes down, a level of it beside a
// piece of the other's work in each step. That one has no results yet, so
//   - a line counts at every position it comes by as it goes down, with what the position is worth so far (`est`). On the way back
//     what it is worth more or less than that is added.
//   - new positions are in the tree as soon as their line has found them, but `W_AWAY` until `wave_up`: nobody goes there.
//   - nothing that the way down reads is half written: lists are put into the tree by `wave_show` alone, in single words, and who
//     finds only some of them takes it that there are none yet.
//   - the groups that share a position's work may each find other sums in its lists. They still take different turns, so no pair of turns
//     gets more than it has room for; only all of them together may send a few lines more or less than came, and who has no place
//     for one drops it. What counts is what comes back.
// Each of the two has a memory of its own (`WOwn`, `SC_ALL`), by whether its number is even.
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
#define WMAX (1u << WAVE_BITS) /* most lines of a wave that go on by themselves in the end, and new positions */
#define WIDEST (4 * WMAX) /* most lines it begins with: many find no room on their way */
#define LEVELS 32        /* steps of `wave_split`, at most */
#define ITEMS (6 * WMAX) /* positions of a wave where several lines come to, at most */
#define ITEMS_LEFT (WIDEST / 2) /* kept free when a level begins: it adds no more than that */
#define TODO_LEVEL (WMAX / 4 * 5) /* what `wave_split` has to do at a level: a position with many lines is there several times, once for each part of its work, but not more often than half its lines */
#define TODO (LEVELS * TODO_LEVEL)
#define SEQ_MOST 16      /* lines of a position picked one after another, at most */

struct WBoard {         // a board the network was asked about: its name, the wave that wrote it, where its numbers are
    uint a, b, now, row;
};
// The Neural Engine has a queue of its own: `PLACES_` places of `PLACE_VIEWS` boards each. A wave fills the ones it is given, and
// takes the answers out of the ones that are done.
#define PLACE_BITS 9
#define PLACE_VIEWS (1u << PLACE_BITS)
#define PLACES_ 32
#define PLACES_MOST 8    /* of a wave, to fill or to empty */
#define PIECES 4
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
    float est;          // what each of its lines counts as until it is back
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
    float est;          // what it counts as until it is back
};
enum { L_ON = 0, L_NEW = 1, L_GROW = 2, L_AGAIN = 3, L_VALUE = 4, L_STOP = 5, L_PART = 6 }; // L_PART: only `id` of its `many` count
struct WStep { uint node, x, y; float est; };
struct WSum {           // of an item: the lines that came back, and their results in 4096ths
    uint n;
    int w;
};

struct WCfg {
    float c, fpu, even, cap;      // `cap`: a turn gets at most 1 + cap * lines-so-far of a wave (or `soon`),
    float share;                  // a wave has at most this part of the lines so far
    uint first;                   // and at least so many
    uint pair_n, seq;             // positions with fewer lines, and any with no more than `seq` of this wave, pick one after another
    uint max_nodes, max_grown, max_acts, ring;  // ring: boards whose numbers are kept, a power of two
    uint known_mask, kid_mask, round;
    float grow;                   // and the position after a pair of turns at most 1 + grow * lines-so-far
    uint other;                   // a line that finds no room takes the next best turn of one fighter: 0 never, 1 where a board is away, 2 always
    uint fill;                    // lines that a turn or a pair has no room for: 2: there are fewer, 0: those of a turn go to the next best ones, 1: and those of a pair to other pairs
    uint soon;                    // lines of a wave that a turn, or the position after a pair, has room for however few it had, once it has its lists
    float sink;                   // what a line of a wave that is under way counts for less than its turn's average, for those that come after it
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
    uint level;                   // of a step of `wave_split`; of another one: which piece of it | how many pieces << 16 (0: it is whole)
    uint now;                     // the wave's number, not that of the one before
    uint away, late;              // the Neural Engine's places to fill, and to empty
    uint x_row, y_row;            // numbers from one board to the next there, in and out
    uint levels, waves;           // steps of `wave_split` that are handed over; waves in the hand-over
    uint both, pieces[PIECES];    // 1: the next wave goes down while this one is worked out; pieces of `wave_grow`, `_lists`, `_leaf`, `_back`
    float bold;                   // so many times `WCfg::share`, `cap` and `grow`, for this wave
    float more;                   // and so many times `share`: that many of its lines are for one that will not end at the other half's pairs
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
#define A_SHOW 9
#define A_SPLIT 10                /* and one for every level more */
#define A_ALL (A_SPLIT + LEVELS)
// what came of a wave's lines so far
struct WOwn {
    uint wide, lines_now, leaves, growing;  // the lines it was to have, those that go on alone, new positions, those that get lists
    uint items, spare[3];                   // positions with several lines
    uint args[A_ALL][3];
};
struct WCount {
    // the store
    uint nodes, grown, acts, rows;       // `rows`: boards the network has read since the start; the last `ring` of them are there
    // what the search did since the tree was planted
    uint lines, waves, full, bad;        // full: 1, the store had no room for the next wave
    uint stopped, met, capped, deep;     // lines dropped at a position that is away; those that ended where another did; over the limit; the longest way of one alone
    uint steps, alone, grows, again;     // steps by lines alone; lines that went alone; positions that got their lists; boards read twice
    // the last wave's number; how often one was begun, or its second half
    uint now, begun;
    uint away, may, gone;                // boards that would go to the Neural Engine, that may; all that ever went
    uint reach;                          // the level the last waves went down to, one less every 16 waves
    uint lent, unpaid;                   // lines that ended at a position of the other half's (`W_LENT`), part of `lines`; those that found no `credit`
    uint credit, spare[3];               // how many more may (whole numbers below 0 too)
    WOwn own[2];                         // of the waves with an even number, and with an odd one
};

struct Wave {
    constant WCfg* C;
    constant WAsk* A;
    device WCount* N;
    device WOwn* O;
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
    device uint* listed;       // four a position of `grow`: where either fighter's list is, and its turns
    device GPos* leaf_pos;
    device uint* leaf_row;     // two a new position: how many boards ago the network read this one (or `AWAY_ROW`, `FRESH_ROW`); NONE: the game is over there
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
#define SC_LISTED (SC_GROW + WMAX * sizeof(uint))
#define SC_POS (SC_LISTED + 4 * WMAX * sizeof(uint))
#define SC_ROW (SC_POS + WMAX * sizeof(GPos))
#define SC_AWAY (SC_ROW + 2 * WMAX * sizeof(uint))
#define SC_ALL ((SC_AWAY + PLACES_MOST * PLACE_VIEWS * sizeof(uint) + 255) / 256 * 256)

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
inline uint add_kid(thread const Wave& t, uint node, uint pair, uint id) {
    uint own = node | t.C->round << NODE_BITS_;
    for (uint h = key_of(node, pair) & t.C->kid_mask;; h = (h + 1) & t.C->kid_mask) {
        for (uint k = 0; k < KIDS; k++) {
            uint at = h * KIDS + k;
            device WKid& e = t.kids[at];
            for (uint was = e.from; kid_free(t, was);) {
                if (!acas(&e.from, was, own)) continue;
                e.id = id + 1;
                e.at[0] = (pair >> 16) << 24;
                e.at[1] = (pair & 0xffff) << 24;
                return at;
            }
        }
    }
}
// Whether the network's numbers for a board are still there, and will be until the wave has made its lists from them. (Those of the last
// wave lie past `rows`: that goes on when the next one begins to work out its positions.)
inline bool row_kept(thread const Wave& t, uint row) { return row - (t.N->rows - (t.C->ring - 4 * WMAX)) < t.C->ring; }
inline float frac(float x) { return x - floor(x); }
// A line's result, in whole 4096ths: sums of some thousands of them are exact, so they don't hang on the order the threads add in.
// tanh, for what a position is worth. No two chips round it the same. Where a tree is held against another's (and on the processor always) it is
// worked out in sums, products and quotients, one after another, which all do.
#if !defined(__METAL_VERSION__) || defined(EXACT)
inline float worth_of(float x) {
    float y = 2.0f * min(fabs(x), 9.0f), k = floor(y * 1.44269504f + 0.5f), r = (y - k * 0.693359375f) + k * 2.12194440e-4f;
    float e = 1.0f + r * (1.0f + r * (0.5f + r * (0.166666667f + r * (0.0416666667f + r * (0.00833333333f + r * 0.00138888889f)))));
    for (int i = 0; i < (int)k; i++) e = e * 2.0f;
    float v = 1.0f - 2.0f / (e + 1.0f);
    return x < 0.0f ? -v : v;
}
#else
inline float worth_of(float x) { return tanh(x); }
#endif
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
inline float mean_of(uint n, float w, float v) { return whole((v + w) / (float)(1 + n)); }
// A wave begins: its lines stand at the root.
inline void wave_open(thread const Wave& t) {
    device WCount& N = *t.N;
    device WOwn& O = *t.O;
    aadd(&N.begun, 1);
    device const WNode& d = t.nodes[t.A->root];
    uint n = d.n;
    // (two at once: neither knows what the other one's lines come to, so together they are no more than one alone would be)
    float share = t.A->bold * t.A->more * t.C->share * (t.A->both != 0 ? 0.5f : 1.0f);
    uint wide = min(min(t.A->width, WIDEST), max(t.C->first, (uint)(share * (float)n)));
    if (n >= t.A->stop) wide = 0;
    else wide = min(wide, t.A->stop - n);
    // (the wave before may still have to make its lists)
    uint most = min(wide, WMAX), grow = most + N.own[(t.A->now + 1) & 1].growing;
    N.full = N.nodes + most > t.C->max_nodes || N.grown + grow > t.C->max_grown || N.acts + grow * (2 * TURNS_MAX / ACT_STEP) > t.C->max_acts ? 1 : 0;
    if (N.full != 0) wide = 0;
    N.waves += wide > 0 ? 1 : 0;
    N.reach -= (t.A->now & 15) == 0 && N.reach > 0 ? 1 : 0;
    N.now = t.A->now;
    O.wide = wide;
    O.lines_now = 0;
    O.leaves = 0;
    O.growing = 0;
    O.items = 1;
    args_to(O.args[A_WALK], 0, 1);
    EACH for (uint k = 1; k < LEVELS; k++) args_to(O.args[A_SPLIT + k], 0, 1);
    uint parts = wide == 0 ? 0 : (t.A->first_x < 0 && one_by_one(t, n, wide) ? 1 : parts_of(wide));
    WItem r;
    r.node = t.A->root;
    r.q = wide;
    r.at[0] = d.at[0];
    r.at[1] = d.at[1];
    r.up = NONE;
    r.x = r.y = r.way = 0;
    r.n = n;
    r.len = d.len;
    r.est = mean_of(n, d.w, d.v);
    put_item(t, 0, r);
    for (uint k = 0; k < parts; k++) t.todo[k] = TODO_OF(0, k);
    args_to(O.args[A_SPLIT], parts, 1);
}
// Its lines are all where they go: the thread groups of the steps after that, each step cut into some pieces.
inline uint groups_of(uint items, uint pieces) { return ((items + 31) / 32 + max(pieces, 1u) - 1) / max(pieces, 1u); }
inline void wave_next(thread const Wave& t) {
    device WCount& N = *t.N;
    device WOwn& O = *t.O;
    aadd(&N.begun, 1);
    N.capped += O.lines_now > WMAX ? O.lines_now - WMAX : 0;
    O.lines_now = min(O.lines_now, WMAX);
    // (the boards of the wave before have their places now)
    N.rows += t.fresh->n + min(N.away, N.may);
    N.away = 0;
    N.may = min(t.A->away, (uint)PLACES_MOST) * PLACE_VIEWS;
    EACH for (uint k = 0; k < PLACES_MOST; k++)
        if (k < t.A->away) t.filled[t.A->into[k]] = 0;
    t.fresh->now = t.A->now;
    t.fresh->n = 0;
    t.fresh->had = 0;
    args_to(O.args[A_GROW], groups_of(O.growing, t.A->pieces[0]), 1);
    args_to(O.args[A_LISTS], groups_of(64 * O.growing, t.A->pieces[1]), 1);
    args_to(O.args[A_SHOW], groups_of(O.growing, 1), 1);
    args_to(O.args[A_LEAF], groups_of(O.leaves, t.A->pieces[2]), 1);
    args_to(O.args[A_FIRST], 1, 0);
    args_to(O.args[A_SECOND], H2 / 32, 0);
    args_to(O.args[A_THIRD], OUT / 24, 0);
    args_to(O.args[A_BACK], groups_of(O.lines_now, t.A->pieces[3]), 1);
    args_to(O.args[A_UP], groups_of(max(O.wide > 0 ? O.items : 0u, O.leaves), 1), 1);
}
// The thread's item (or, with 32 of them a thread group, the group's) in a step that is cut into pieces.
inline uint piece_of(uint level, uint g) { return level >> 16 != 0 ? g * (level >> 16) + (level & 0xffff) : g; }
inline uint in_piece(uint level, uint i) { return piece_of(level, i >> 5) << 5 | (i & 31); }

inline void count_at(thread const Wave& t, uint x, uint y, uint n, float w) {
    if (n != 0) {
        aadd(&t.acts[x].n, n);
        aadd(&t.acts[y].n, n);
    }
    if (w != 0.0f) {
        faddd(&t.acts[x].w, w);
        faddd(&t.acts[y].w, -w);
    }
}
inline void count_there(thread const Wave& t, uint node, uint n, float w) {
    if (n != 0) aadd(&t.nodes[node].n, n);
    if (w != 0.0f) faddd(&t.nodes[node].w, w);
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
// ... an item a thread, once all lines are back: they were counted on their way down, all of them, with `est` each
inline void wave_up(thread const Wave& t, uint k) {
    if (k < t.O->items && t.O->wide > 0) {
        WSum s = t.sums[k];
        WItem I = t.items[k];
        uint n = s.n - I.q;
        float w = (float)s.w * (1.0f / 4096.0f) - (float)I.q * I.est;
        count_there(t, I.node, n, w);
        if (I.up == NONE) t.N->lines += s.n;
        else count_at(t, I.x, I.y, n, w);
    }
    // and a new position: other lines may come there, unless the Neural Engine has a board of it
    if (k < t.O->leaves && t.leaf_row[2 * k] != NONE) {
        device WNode& d = t.nodes[t.lines[t.leaf[k]].id];
        d.state = d.spare == 0 ? W_READY : W_AWAY;
    }
}

// Pairs of turns, a thread each: the child + 1 or 0, where its lists are, and how many lines of a wave may go there: one where
// there is nothing yet, none while its board is with the Neural Engine, 1 + grow * the lines it had or `soon`, or any number where the game is over.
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
        uint at = k.at[0] & 0xffffffu, at1 = k.at[1] & 0xffffffu, n = 0, len = 0, here = 0;
        float mean = 0.0f;
        if (k.id != 0) {
            device const WNode& d = t.nodes[k.id - 1];
            uint4 head = *(device const uint4*)&d;
            here = d.state != W_AWAY ? 1 : 0;
            n = head.x;
            len = head.w;
            mean = (as_type<float>(head.z) + as_type<float>(head.y)) / (float)(1 + n);
        }
        // (`wave_show` may be putting them there right now)
        if (at != ENDED && (at == 0 || at1 == 0 || len == 0)) at = at1 = 0;
        AT(p.id) = k.id;
        AT(p.k0) = at;
        AT(p.k1) = at1;
        AT(p.room) = at == ENDED ? 1u << 20 : (at != 0 ? max(1u + (uint)(t.A->bold * t.C->grow * (float)n), t.C->soon) : (k.id == 0 ? 1u : here));
        AT(p.n) = n;
        AT(p.len) = len;
        AT(p.here) = here;
        AT(p.mean) = mean;
    }
}
// Lines go on: `many` of them by the turns `i` and `j` of position `node`, for every thread a pair of its own. Without `deeper` (there
// is no room for more items, or no level after this one) those that would go on together are one, by itself.
// (Nothing is counted here: other SIMD groups may still be reading the same lists. Who takes an item or a line on does it.)
inline void go_on(thread const Wave& t, uint item, uint way, float est, uint node, uint at0, uint at1, vu i, vu j, vu many, thread const Pairs& p, bool deeper, uint m) {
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
            b1 = aadd(&t.O->items, n1);
            b3 = aadd(&t.O->args[A_SPLIT + t.A->level + 1][0], n4);
        }
        if (n2 != 0) b2 = more(&t.O->lines_now, &t.O->args[A_WALK][0], n2, 5);
        if (n3 != 0) aadd(&t.N->met, n3);
    }
    b1 = from_one(b1);
    b2 = from_one(b2);
    if (n1 != 0) {
        b3 = from_one(b3);
        LANES(down) {
            WItem c;
            c.node = AT(id) - 1;
            // (without a place on the list nobody goes on with it)
            c.q = b3 + AT(p4) < TODO_LEVEL ? AT(many) : 0;
            c.at[0] = AT(k0);
            c.at[1] = AT(k1);
            c.up = item;
            c.x = at0 * ACT_STEP + AT(i);
            c.y = at1 * ACT_STEP + AT(j);
            c.way = way * 29 + (AT(i) << 5) + AT(i) + AT(j) * 5 + 1;
            c.n = AT(p.n);
            c.len = AT(p.len);
            c.est = whole(AT(p.mean));
            put_item(t, b1 + AT(p1), c);
        }
        LANES(down) {
            for (uint k = 0; k < AT(parts); k++)
                if (b3 + AT(p4) + k < TODO_LEVEL) t.todo[(t.A->level + 1) * TODO_LEVEL + b3 + AT(p4) + k] = TODO_OF(b1 + AT(p1), k);
        }
    }
    LANES(line && p2 + vu(b2) < vu(WMAX)) {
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
        L.est = AT(p.here) != 0 ? whole(AT(p.mean)) : est;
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
        go_on(t, item, I.way, I.est, node, at0, at1, i, j, many - over, p, deeper, m);
        return;
    }
    // All at once: each fighter's turns get the lines that they would one after another, with their averages as they are, but for
    // the slow growth of the root of n; and none more than 1 + cap * the lines it had, or `soon`. (Where the averages of turns that had
    // thousands of lines change by a hair, one of them would get the whole wave otherwise, and so on down to a position with a
    // few lines, where next to all of them would end.) Then the two fighters' lines are put together so that each turn of the one
    // meets the turns of the other in proportion.
    // With `cut` the lines that a turn has no room for are left out of the wave, not given to the next best ones: those are worse, and
    // the position would be worth less than its best answer is, for as long as that has few lines. There a danger would look small.
    // One after another the lines would go to all the turns that a fighter mixes, since each one moves the averages. Here all of them see the same
    // ones, and went to the one turn that was best at the moment, on down to a few positions that had no room for them.
    // With `sink` each line that a turn gets makes it look worse to the next ones of the wave, as if it had come back with so much less than the average.
    // Turns that are as good as each other then share the wave as they shared the lines before it, and one that is clearly better gets it all.
    float c_root = c * sqrt((float)max(n, 1u) + 0.5f * (float)q), most = (float)q, sink = t.C->sink;
    vf worth[2 * R], pull[2 * R], room[2 * R], add[2 * R];
    uint got[2];
    float salt = 0.754878f * (float)((t.N->now + I.way) & 1023);
    bool cut = (t.C->fill & 2) != 0;
    uint left_out = 0;
    EACH for (uint x = 0; x < 2; x++) {
        float lo = -1e30f, up = -1e30f, least = 1e30f;
        EACH for (uint r = 0; r < R; r++) {
            uint a = 2 * r + x;
            vb in = prior[a] >= vf(0.0f);
            vf lines = to_f(had[a]);
            worth[a] = select(vf(-1e20f), select(vf(un[x]), w[a] / lines, had[a] > vu(0u)), in);
            pull[a] = select(vf(0.0f), vf(c_root) * prior[a], in);
            room[a] = select(vf(0.0f), cut ? vf(most) : clamp(floor(vf(1.0f) + vf(t.A->bold * t.C->cap) * lines), min((float)t.C->soon, most), most), in);
            lo = max(lo, simd_max(worth[a] + (pull[a] - vf(sink * (most - 1.0f))) / (lines + vf(most))));
            up = max(up, simd_max(worth[a] + pull[a] / (lines + vf(1.0f))));
            least = min(least, -simd_max(select(vf(-1e30f), vf(0.0f) - worth[a] - (pull[a] - vf(sink) * (room[a] - vf(1.0f))) / (lines + room[a]), in)));
        }
        // how many lines all turns get until none is worth more than `level`
#define UNTIL(level, a) select(min_of(floor((pull[a] + vf(sink) + (worth[a] - vf(level)) * to_f(had[a])) / (vf(level) - worth[a] + vf(sink))), room[a]), room[a], vf(level) <= worth[a] - vf(sink))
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
            if (sum == q) break;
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
        if (cut) {
            uint all = sum;
            sum = 0;
            EACH for (uint r = 0; r < R; r++) {
                uint a = 2 * r + x;
                add[a] = min_of(add[a], clamp(floor(vf(1.0f) + vf(t.A->bold * t.C->cap) * to_f(had[a])), (float)t.C->soon, 1e9f));
                sum += simd_sum(vu(add[a]));
            }
            left_out = max(left_out, all - sum);
        }
        got[x] = max(sum, 1u);
    }
    if (cut && !given) {
        got[0] = got[1] = max(got[0], got[1]);
        if (part == 0) ONE_LANE if (left_out != 0) aadd(&t.N->capped, left_out);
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
            if (lost != 0 && (t.C->fill & 1) == 0) {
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
            EACH for (uint s = 0; s < R; s++) go_on(t, item, I.way, I.est, node, at0, at1, o == 0 ? one : me + vu(32 * s), o == 0 ? me + vu(32 * s) : one, many[s], p[s], deeper, m);
        }
    }
}
// `g`: the SIMD group, `m`: the thread's number in it
inline void wave_split(thread const Wave& t, uint g, uint m) {
    uint level = t.A->level, had = 0;
    if (g >= TODO_LEVEL) return;
    ONE_LANE had = aload(&t.O->items);
    uint e = t.todo[level * TODO_LEVEL + g], item = e >> 4, part = e & 15, most = 0;
    WItem I = t.items[item];
    // (those that read the lists before it are done)
    if (part == 0) ONE_LANE {
        float w = (float)I.q * I.est;
        count_there(t, I.node, I.q, w);
        if (I.up != NONE) count_at(t, I.x, I.y, I.q, w);
    }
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
    if (me >= min(t.O->lines_now, WMAX)) return;
    device WLine& L = t.lines[me];
    uint state = L.state;
    device WStep* tail = t.tails + me * TAIL;
    uint node = L.node, at0 = L.at[0], at1 = L.at[1], len = 0, pair = L.pair;
    float v = 0.0f;
    count_at(t, L.x, L.y, L.many, (float)L.many * L.est);
    while (state == L_ON) {
        device const WNode& d = t.nodes[node];
        if (at0 == 0 && d.len != 0) {
            // (it got its lists since this line was sent here)
            at0 = d.at[0];
            at1 = d.at[1];
        }
        if (at0 == 0) {
            // (no lists: the game ends here, its answer is not there yet, or this is the second line that comes)
            uint s = d.state;
            v = d.v;
            if (s == W_LENT) {
                // (no more of them than the other half does until it says so, else every other turn looks as if it had too few)
                int left = (int)aadd(&t.N->credit, 0u - L.many);
                uint n = left <= 0 ? 0 : min((uint)left, L.many);
                L.id = n;
                if (n != 0) aadd(&t.nodes[node].spare, n);
                if (n != 0) aadd(&t.N->lent, n);
                if (n != L.many) aadd(&t.N->unpaid, L.many - n);
                state = n == L.many ? L_VALUE : L_PART;
                break;
            }
            state = s == W_AWAY ? L_STOP : (s != W_READY ? L_VALUE : (row_kept(t, d.at[0]) && row_kept(t, d.at[1]) ? L_GROW : L_AGAIN));
            if (state == L_GROW) {
                // (its turns there are the first of both lists: `wave_leaf` says where those are, and `wave_back` counts them)
                WStep s;
                s.node = node;
                s.x = s.y = NONE;
                s.est = mean_of(d.n, d.w, d.v);
                count_there(t, node, 1, s.est);
                tail[len++] = s;
                pair = 0;
            }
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
        s.est = mean_of(n, w, own);
        tail[len++] = s;
        count_there(t, node, 1, s.est);
        count_at(t, s.x, s.y, 1, s.est);
        WKid k = find_kid(t, node, x.at, y.at);
        if (k.id == 0) {
            pair = x.at << 16 | y.at;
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
        uint k = aadd(&t.O->leaves, 1), id = node;
        t.leaf[k] = me;
        L.leaf = k + 1;
        if (state != L_AGAIN) {
            // its new position is in the tree from now on, so that no line of the next wave makes it again
            id = aadd(&t.N->nodes, 1);
            WNode d;
            d.n = 0;
            d.w = d.v = 0.0f;
            d.len = 0;
            d.parent = node;
            d.pair = pair;
            d.at[0] = d.at[1] = 0;
            d.place = add_kid(t, node, pair, id);
            d.grown = 0;
            d.state = W_AWAY;
            d.spare = 0;
            t.nodes[id] = d;
        }
        L.id = id;
    }
    if (state == L_GROW) t.grow[aadd(&t.O->growing, 1)] = me;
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
    if (k >= t.O->growing) return;
    uint node = t.lines[t.grow[k]].node;
    device WNode& d = t.nodes[node];
    if (d.parent == NONE) return;  // (the first one of all is there)
    uint code[2], g = aadd(&t.N->grown, 1);
    codes_of(t, d.parent, d.pair, code);
    step(c, t.pos[t.nodes[d.parent].grown - 1], t.pos[g], code[0], code[1]);
    d.grown = g + 1;
}
// where the list of fighter `x` at the `k`th of them is, and its length: a thread group in `wave_lists`
inline void lists_at(thread const Wave& t, uint k, uint x, uint at, uint len) {
    t.listed[4 * k + x] = at;
    t.listed[4 * k + 2 + x] = len;
}
// The lists are in the tree.
inline void wave_show(thread const Wave& t, uint k) {
    if (k >= t.O->growing) return;
    uint at0 = t.listed[4 * k], at1 = t.listed[4 * k + 1];
    device WNode& d = t.nodes[t.lines[t.grow[k]].node];
    d.at[0] = at0;
    d.at[1] = at1;
    d.len = t.listed[4 * k + 2] | t.listed[4 * k + 3] << 16;
    if (d.place != NONE) {
        t.kids[d.place].at[0] |= at0;
        t.kids[d.place].at[1] |= at1;
    }
}
// The turns are played: a line's new position is the first that comes after the one that just got its lists, or the one its
// turns lead to; or, with L_AGAIN, one that is there and whose numbers from the network are gone.
inline void wave_leaf(thread const Wave& t, thread const World& c, uint k) {
    if (k >= t.O->leaves) return;
    uint me = t.leaf[k];
    device WLine& L = t.lines[me];
    device WNode& d = t.nodes[L.id];
    uint node = d.parent, pair = d.pair, state = L.state, code[2];
    device const WNode& b = t.nodes[node];
    if (state == L_GROW) {
        device WStep& s = t.tails[me * TAIL + L.len - 1];
        s.x = b.at[0] * ACT_STEP;
        s.y = b.at[1] * ACT_STEP;
    }
    codes_of(t, node, pair, code);
    uint how = step(c, t.pos[b.grown - 1], t.leaf_pos[k], code[0], code[1]);
    uint result = how & 255;
    if ((how & 256) != 0) aadd(&t.N->bad, 1);
    if (result != 0) {
        d.v = outcome_of(result);
        d.state = result;
        t.kids[d.place].at[0] |= ENDED;
    }
    // (what it counts as while its boards are with the Neural Engine: the average of the one before it)
    L.v = state == L_AGAIN || result != 0 ? d.v : mean_of(b.n, b.w, b.v);
    t.leaf_row[2 * k] = result != 0 ? NONE : 0u;
}
// One fighter's sight of a new position: what the network is told, and whether it was told the same before. `v`: twice the
// position's place, and the fighter.
inline void wave_read(thread const Wave& t, thread const World& c, uint v, device ushort* idx, device float* val, device ushort* cnt) {
    uint k = v >> 1;
    if (k >= t.O->leaves || t.leaf_row[2 * k] == NONE) return;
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
    if ((row & 3) == 0) aadd(&t.O->args[A_FIRST][1], 1);
    if ((row & 15) == 0) {
        aadd(&t.O->args[A_SECOND][1], 1);
        aadd(&t.O->args[A_THIRD][1], 1);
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
    return whole(worth_of((row_score(t.rows + (size_t)(a & (t.C->ring - 1)) * OUT) - row_score(t.rows + (size_t)(b & (t.C->ring - 1)) * OUT)) * 0.5f));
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
    if (me >= t.O->lines_now) return;
    device WLine& L = t.lines[me];
    uint state = L.state;
    float v = L.v;
    if (L.leaf != 0) {
        uint k = 2 * (L.leaf - 1);
        if (t.leaf_row[k] != NONE) {
            device WNode& d = t.nodes[L.id];
            float score[2] = {0.0f, 0.0f};
            uint a = row_of(t, out, k, score[0]), b = row_of(t, out, k + 1, score[1]);
            if (d.spare == 0) v = whole(worth_of((score[0] - score[1]) * 0.5f));
            d.v = v;
            d.at[0] = a;
            d.at[1] = b;
        }
        if (state == L_AGAIN) aadd(&t.N->again, 1);
    }
    if (L.item == NONE) return;  // (the first position of all)
    device const WStep* tail = t.tails + me * TAIL;
    uint len = L.len, n = state == L_STOP ? 0 : (state == L_PART ? L.id : L.many), off = n - L.many;
    float w = v * (float)n;
    count_at(t, L.x, L.y, off, w - (float)L.many * L.est);
    for (uint k = 0; k < len; k++) {
        WStep s = tail[k];
        count_there(t, s.node, off, w - s.est);
        if (state == L_GROW && k + 1 == len) count_at(t, s.x, s.y, n, w);
        else count_at(t, s.x, s.y, off, w - s.est);
    }
    if (n != 0) amax(&t.N->deep, len + 1);
    came_back(t, L.item, n, (int)floor(w * 4096.0f + 0.5f));
}
