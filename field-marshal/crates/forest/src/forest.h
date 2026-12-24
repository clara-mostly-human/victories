// Many searches at once, each with a tree of its own: the steps, written once as Metal (`forest.metal`) and as C++ (`forest.cpp`).
//
// A single tree gives a graphics chip too little to do: to keep it busy thousands of lines have to be under way in it, and lines that
// know nothing of each other's results choose badly. Self-play has hundreds of searches going at the same time. So here every tree has
// a few lines under way (`FAsk::k`, one after another down the tree), and the network reads what all of them ended at together.
//
// A wave, step by step:
//   f_walk    a SIMD group a tree    `k` lines, one after another, from the root to a position that is not there yet
//   f_next    one thread             how many items each of the next steps has
//   f_grow    a position             where a second line came to: the position itself, from the one before it
//   f_lists   a SIMD group a list    ... and either fighter's turns there
//   f_leaf    a new position         the turns played, and the board as each fighter sees it
//   (the networks, for the boards they have not read lately: trees of several are in one wave, each network has rows of its own)
//   f_back    a line                 its result, counted at all positions it went by
// Nobody but a tree's own SIMD group touches it in `f_walk`, so there the counts are plain numbers. A line counts on its way down as
// what the position is worth so far (`FStep::est`); on the way back that is put right. A position that a line of this wave made or
// grows is `W_AWAY` until then, and a line that comes there meanwhile is dropped: it is taken back wherever it counted.
//
// A tree lies in one stretch of the store, `FTree` says where. Its positions have numbers of their own from 0, the root's, on. Each
// keeps the network's numbers for its two boards. The turns of a list stand by their share, and most positions never have more than
// the first few of them tried: a second line makes room for the first `ACT_STEP` alone, and the line that finds all of those tried asks
// for the rest (`L_WIDE`; it is taken back, and comes again). The processor makes the root, with whole lists, reads it, adds turns to it and moves a tree together, always while no wave that is out has the tree on its table.

#define TAIL 80          /* positions a line goes by, at most */
#define KIDS 4           /* places in a bucket of the table of children: 64 bytes */
#define ACT_STEP 8       /* turns a list's room is a multiple of; its place is counted in these */
#define LISTS_ROOM (2 * (TURNS_MAX / ACT_STEP)) /* what one position's lists take at most, in the same */
#define LINES_MOST 8192  /* lines of a wave */
#define PAIRS_MOST 64    /* pairs of the root's turns that lines can be asked for */
#define UNIT 256         /* bytes that the places in the store are counted in */

struct FNode {
    uint n;             // lines that went on from here
    float w;            // their results for fighter 0, added up
    float v;            // the network's value for fighter 0
    uint len;           // fighter 0's length | fighter 1's << 16; 0 until there are lists
    uint parent, pair;  // pair: fighter 0's turn << 16 | fighter 1's
    uint at[2];         // where the first `ACT_STEP` turns of its lists are, in `ACT_STEP`s, 0: it has none
    uint state;         // W_READY, 1 to 3 how the game ended, W_AWAY
    uint grown;         // its place among the positions + 1, 0: it has none
    uint more[2];       // where the others are; 0: they are not there
};
#define W_READY 0
#define W_AWAY 4

struct FTree {
    uint base;                                 // where its stretch of the store begins, in UNITs
    uint pos_at, acts_at, kids_at, rows_at;    // its parts, from there on (the positions of the tree come first)
    uint buckets;                              // of the table of children
    uint max_nodes, max_grown, max_acts;       // what there is room for (acts: in `ACT_STEP`s)
    uint nodes, grown, acts;                   // what is there
    uint full;                                 // 1: no room for the next lines
    uint dropped, steps;                       // lines that were taken back; positions that lines went by
    uint net;                                  // the network it is searched with, below NETS
    uint pairs;                                // not 0: every line begins with one of so many pairs of the root's turns, the one with the fewest lines
    GAims aim;
    uint pair[PAIRS_MOST], kid[PAIRS_MOST];    // they, and the position that each leads to + 1 (0: none yet)
};
struct FPlace { uint slot, stop; };            // a tree of the wave, and the lines its root is to have
struct FStep { uint node, x, y; float est; };  // x, y: the turns taken there, by their place in the tree's lists
struct FLine {
    uint slot, state;
    uint node, pair;    // the position before the new one, and the turns that lead there (L_WIDE: the position, and whose lists: 1, 2 or both)
    uint len, leaf, id; // steps; its new position's place in the wave + 1, 0 none; and its number in the tree
    float v;
};
enum { L_NONE = 0, L_NEW = 1, L_GROW = 2, L_VALUE = 3, L_STOP = 4, L_WIDE = 5 };

struct FBoard { uint a, b, now, row; };        // a board the network was asked about: its name, the wave that wrote it, where its numbers are
#define FRESH_ROW 0x40000000u  /* | the network << FRESH_NET | its place among the new boards of that */
#define FRESH_NET 27

// what a wave is told (slot 30)
struct FAsk {
    uint value;                 // 0 (the network's kernels look here)
    uint trees, k, now;         // trees on the table, lines of each, the wave's number (never 0)
    float c, fpu, even, share;  // share: a tree has at most 1 + share * the lines so far under way
    uint ring, known_mask;      // boards whose numbers are kept, and places for their names - 1: powers of two
    uint reads;                 // positions that somebody wants the network's numbers of, no tree's: read beside the lines' new ones
    uint salt[NETS];            // a network's own: what another one said of a board is not what this one says
    uint from[NETS];            // where the rows of the boards that are new to it begin: a multiple of 16, with room for all it can be asked
};
#define A_GROW 0
#define A_LISTS 1
#define A_LEAF 2
#define A_LAYERS 3  /* and from there on three for each network */
struct FCount {
    uint leaves, growing;       // of the wave that goes down
    uint n_leaves, n_growing;   // of the one that is worked out
    uint rows;                  // boards the network has read since the start
    uint had, bad, begun;       // boards it did not have to read; turns that did not fit: too many shots | frosts << 16 | too far << 24; waves
    uint args[A_LAYERS + 3 * NETS][3];
};

struct Forest {
    constant FAsk* A;
    device FCount* N;
    device GFresh* fresh;       // one a network: the network's kernels are run once for each, with its own weights and rows
    device GSeen* seen;
    device char* store;
    device FTree* trees;
    constant FTree* told;       // the same: what does not change, as the lists' function wants it
    device const FPlace* table;
    device GRow* ring;
    device FBoard* boards;
    device const GPos* asked;   // the positions of `FAsk::reads`, whose sight of each (0, 1) | the network << 1, and where the numbers go, ROW each
    device const uint* asked_view;
    device GRow* answers;
    // of the wave
    device FLine* lines;
    device FStep* tails;        // TAIL a line
    device uint* leaf;          // the line of each new position
    device uint* grow;          // the line of each position that gets its lists
    device GPos* leaf_pos;
    device uint* leaf_row;      // two a new position: where the network's numbers are (FRESH_ROW: new ones); NONE: the game is over there
};
#define SC_LINES 0
#define SC_TAILS (SC_LINES + LINES_MOST * sizeof(FLine))
#define SC_LEAF (SC_TAILS + LINES_MOST * TAIL * sizeof(FStep))
#define SC_GROW (SC_LEAF + LINES_MOST * sizeof(uint))
#define SC_ROW (SC_GROW + LINES_MOST * sizeof(uint))
#define SC_POS (SC_ROW + 2 * LINES_MOST * sizeof(uint))
#define SC_ALL (SC_POS + LINES_MOST * sizeof(GPos))

struct Grove {
    device FTree* T;
    device FNode* nodes;
    device GPos* pos;
    device GAct* acts;
    device uint4* kids;         // the position + 1 (0: free), the pair, the child + 1
    device GRow* rows;          // ROW a board, two boards a position
};
inline Grove grove(thread const Forest& w, uint slot) {
    Grove t;
    t.T = w.trees + slot;
    device char* base = w.store + (size_t)t.T->base * UNIT;
    t.nodes = (device FNode*)base;
    t.pos = (device GPos*)(base + (size_t)t.T->pos_at * UNIT);
    t.acts = (device GAct*)(base + (size_t)t.T->acts_at * UNIT);
    t.kids = (device uint4*)(base + (size_t)t.T->kids_at * UNIT);
    t.rows = (device GRow*)(base + (size_t)t.T->rows_at * UNIT);
    return t;
}

// tanh, for what a position is worth. No two chips round it the same. Where a tree is held against another's (and on the processor
// always) it is worked out in sums, products and quotients, one after another, which all do.
#ifndef __METAL_VERSION__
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
// A line's result, in whole 4096ths: sums of some thousands of them are exact, so they don't hang on the order the threads add in.
inline float whole(float v) { return rint(v * 4096.0f) * (1.0f / 4096.0f); }  // (halves to the even number: rounded up they would favor fighter 0)
inline float mean_of(uint n, float w, float v) { return whole((v + w) / (float)(1 + n)); }

// Where turn `i` of fighter `x`'s list at a position is.
inline uint act_at(device const FNode& d, uint x, uint i) { return (i < ACT_STEP ? d.at[x] : d.more[x] - 1) * ACT_STEP + i; }

// ---------------------------------------------------------------- down the tree

// The child that the pair of turns leads to, + 1; 0: there is none, and `hole` is a place for it.
inline uint find_kid(thread const Grove& t, uint buckets, uint node, uint pair, vu lane, thread uint& hole) {
    for (uint h = mulhi(key_of(node, pair), buckets);; h = h + 1 < buckets ? h + 1 : 0) {
        vu id = vu(0u), open = vu(NONE);
        LANES(lane < vu(KIDS)) {
            uint4 e = t.kids[h * KIDS + AT(lane)];
            AT(id) = e.x == node + 1 && e.y == pair ? e.z : 0;
            AT(open) = e.x == 0 ? h * KIDS + AT(lane) : NONE;
        }
        uint found = simd_sum(id);
        hole = simd_min(open);
        if (found != 0 || hole != NONE) return found;
    }
}

// Tree `g` of the table: its lines, one after another. Every number in the tree is read and written by the same thread of the group
// (the position's by the first, a turn's by the one that its place in the list falls to), so each sees what the last line left.
inline void f_walk(thread const Forest& w, uint g, uint m) {
    if (g >= w.A->trees) return;
    uint K = w.A->k, slot = w.table[g].slot, stop = w.table[g].stop;
    Grove t = grove(w, slot);
    device FTree& T = *t.T;
    vu lane = lane_numbers(m);
    uint go = 0, buckets = T.buckets;
    ONE_LANE {
        uint n = t.nodes[0].n;
        if (n < stop && T.full == 0) {
            go = min(min(K, stop - n), 1u + (uint)(w.A->share * (float)n));
            if (T.nodes + go > T.max_nodes || T.grown + go > T.max_grown || T.acts + go * LISTS_ROOM > T.max_acts) {
                T.full = 1;
                go = 0;
            }
        }
    }
    go = from_one(go);
    ONE_LANE for (uint i = go; i < K; i++) w.lines[g * K + i].state = L_NONE;
    // (`met`: the lines that each pair has, one kept by every thread; no pair ends the game)
    uint pairs = T.pairs;
    vu met[PAIRS_MOST / 32];
    for (uint p = 0; p < PAIRS_MOST / 32; p++) {
        vu e = lane + vu(32 * p);
        met[p] = vu(NONE);
        LANES(e < vu(pairs)) {
            uint kid = T.kid[AT(e)];
            AT(met[p]) = kid == 0 ? 0 : 1 + t.nodes[kid - 1].n;
        }
    }
    uint went = 0;
    for (uint i = 0; i < go; i++) {
        uint me = g * K + i, node = 0, len = 0, state = L_NONE, pair = 0, hole = NONE;
        device FStep* tail = w.tails + me * TAIL;
        float v = 0.0f;
        while (state == L_NONE) {
            uint4 h0 = uint4(0u), h1 = uint4(0u), h2 = uint4(0u);
            ONE_LANE {
                device const uint4* h = (device const uint4*)(t.nodes + node);
                h0 = h[0];
                h1 = h[1];
                h2 = h[2];
            }
            h0 = from_one(h0);
            h1 = from_one(h1);
            uint at0 = h1.z, at1 = h1.w, n = h0.x;
            float sum = as_type<float>(h0.y), own = as_type<float>(h0.z), est = mean_of(n, sum, own);
            if (at0 == 0) {
                // no lists: the game ends here, its answer is not there yet, or this is the second line that comes
                uint s = from_one(h2.x);
                v = own;
                // (a line as deep as lines go ends here: one step more would be written over the first of the line beside it)
                state = s == W_AWAY ? L_STOP : (s != W_READY || len >= TAIL ? L_VALUE : L_GROW);
                if (state != L_GROW) break;
                // (the turns taken are the first of both lists: `f_leaf` says where those are, and `f_back` counts them)
                ONE_LANE {
                    FStep s;
                    s.node = node;
                    s.x = s.y = NONE;
                    s.est = est;
                    tail[len] = s;
                    t.nodes[node].n = n + 1;
                    t.nodes[node].w = sum + est;
                    t.nodes[node].state = W_AWAY;
                }
                len++;
                pair = 0;
                find_kid(t, buckets, node, 0, lane, hole);
                break;
            }
            if (len >= TAIL) {
                v = own;
                state = L_VALUE;
                break;
            }
            device const uint4* a = (device const uint4*)t.acts;
            h2 = from_one(h2);
            uint len0 = h0.w & 0xffff, len1 = h0.w >> 16, x = 0, y = 0;
            uint forced = NONE;
            if (node == 0 && pairs != 0) {
                uint least = NONE;
                for (uint p = 0; p < PAIRS_MOST / 32; p++) {
                    uint low = simd_min(met[p]);
                    if (low < least) {
                        least = low;
                        forced = 32 * p + simd_min(select(vu(NONE), lane, met[p] == vu(low)));
                    }
                }
                uint both = 0;
                ONE_LANE both = T.pair[forced];
                both = from_one(both);
                x = both >> 16;
                y = both & 0xffff;
                LANES(lane == vu(forced & 31)) AT(met[forced >> 5]) += 1;
            }
            // (`near`, `far`: where the list would begin if all of it were with its first turns, or with the others)
            uint near0 = at0 * ACT_STEP, near1 = at1 * ACT_STEP, far0 = (h2.z - 1) * ACT_STEP, far1 = (h2.w - 1) * ACT_STEP;
            uint wide = (h2.z == 0 && len0 > ACT_STEP ? 1u : 0u) | (h2.w == 0 && len1 > ACT_STEP ? 2u : 0u);
            if (wide & 1) len0 = ACT_STEP;
            if (wide & 2) len1 = ACT_STEP;
            float c_root = w.A->c * sqrt((float)max(n, 1u)), un0 = own - w.A->fpu, un1 = -own - w.A->fpu, top0 = -1e30f, top1 = -1e30f;
            bool on0 = forced == NONE, on1 = on0;
            for (uint from = 0; on0 || on1; from += 32) {
                vu e = lane + vu(from), new0 = vu(0u), new1 = vu(0u);
                vf u0 = vf(-1e30f), u1 = vf(-1e30f);
                LANES(e < vu(len0)) {
                    uint4 q = a[(AT(e) < ACT_STEP ? near0 : far0) + AT(e)];
                    float k = (float)q.z;
                    AT(u0) = (q.z != 0 ? as_type<float>(q.w) / k : un0) + c_root * as_type<float>(q.y) / (1.0f + k);
                    AT(new0) = q.z == 0 ? 1 : 0;
                }
                LANES(e < vu(len1)) {
                    uint4 q = a[(AT(e) < ACT_STEP ? near1 : far1) + AT(e)];
                    float k = (float)q.z;
                    AT(u1) = (q.z != 0 ? as_type<float>(q.w) / k : un1) + c_root * as_type<float>(q.y) / (1.0f + k);
                    AT(new1) = q.z == 0 ? 1 : 0;
                }
                float m0 = simd_max(u0), m1 = simd_max(u1);
                if (m0 > top0) {
                    top0 = m0;
                    x = simd_min(select(vu(NONE), e, u0 == vf(m0)));
                }
                if (m1 > top1) {
                    top1 = m1;
                    y = simd_min(select(vu(NONE), e, u1 == vf(m1)));
                }
                // (The turns stand by their share, but for the root's. So past one that was never tried none was, and none has more of a claim.)
                bool all0 = !lanes_any(new0 != vu(0u)), all1 = !lanes_any(new1 != vu(0u));
                on0 = from + 32 < len0 && (node == 0 || all0);
                on1 = from + 32 < len1 && (node == 0 || all1);
                if (!all0) wide &= ~1u;
                if (!all1) wide &= ~2u;
            }
            if (wide != 0 && forced == NONE) {
                // all that are there were tried: the others have a claim now
                state = h2.x == W_AWAY ? L_STOP : L_WIDE;
                pair = wide;
                if (state == L_WIDE) ONE_LANE t.nodes[node].state = W_AWAY;
                break;
            }
            uint to0 = (x < ACT_STEP ? near0 : far0) + x, to1 = (y < ACT_STEP ? near1 : far1) + y;
            ONE_LANE {
                FStep s;
                s.node = node;
                s.x = to0;
                s.y = to1;
                s.est = est;
                tail[len] = s;
                t.nodes[node].n = n + 1;
                t.nodes[node].w = sum + est;
            }
            LANES(lane == vu(x & 31)) {
                device GAct& q = t.acts[to0];
                q.n += 1;
                q.w += est;
            }
            LANES(lane == vu(y & 31)) {
                device GAct& q = t.acts[to1];
                q.n += 1;
                q.w -= est;
            }
            len++;
            uint kid = find_kid(t, buckets, node, x << 16 | y, lane, hole);
            if (kid == 0) {
                pair = x << 16 | y;
                state = L_NEW;
                if (forced != NONE) ONE_LANE T.kid[forced] = T.nodes + 1;
                break;
            }
            node = kid - 1;
        }
        went += len;
        uint id = 0;
        ONE_LANE {
            FLine L;
            L.slot = slot;
            L.state = state;
            L.node = node;
            L.pair = pair;
            L.len = len;
            L.leaf = 0;
            L.v = v;
            if (state == L_NEW || state == L_GROW) {
                id = T.nodes;
                T.nodes = id + 1;
                uint k = aadd(&w.N->leaves, 1);
                w.leaf[k] = me;
                L.leaf = k + 1;
                FNode d;
                d.n = 0;
                d.w = d.v = 0.0f;
                d.len = 0;
                d.parent = node;
                d.pair = pair;
                d.at[0] = d.at[1] = 0;
                d.state = W_AWAY;
                d.grown = 0;
                d.more[0] = d.more[1] = 0;
                t.nodes[id] = d;
            }
            if (state == L_GROW) {
                t.nodes[node].grown = T.grown + 1;
                T.grown += 1;
                w.grow[aadd(&w.N->growing, 1)] = me;
            }
            if (state == L_WIDE) w.grow[aadd(&w.N->growing, 1)] = me;
            if (state == L_STOP || state == L_WIDE) T.dropped += 1;
            L.id = id;
            w.lines[me] = L;
        }
        if (state == L_NEW || state == L_GROW) {
            id = from_one(id);
            LANES(lane == vu(hole & (KIDS - 1))) {
                uint4 e;
                e.x = node + 1;
                e.y = pair;
                e.z = id + 1;
                e.w = 0;
                t.kids[hole] = e;
            }
        }
    }
    ONE_LANE T.steps += went;
}

inline void args_to(device uint* a, uint x, uint y) {
    a[0] = x;
    a[1] = y;
    a[2] = 1;
}
inline void f_next(thread const Forest& w) {
    device FCount& N = *w.N;
    N.begun += 1;
    // (the boards of the wave before have their places now)
    for (uint q = 0; q < NETS; q++) {
        N.rows += w.fresh[q].n;
        N.had += w.fresh[q].had;
        w.fresh[q].now = w.A->now;
        w.fresh[q].n = w.fresh[q].had = 0;
        args_to(N.args[A_LAYERS + 3 * q], 1, 0);
        args_to(N.args[A_LAYERS + 3 * q + 1], H2 / 32, 0);
        args_to(N.args[A_LAYERS + 3 * q + 2], OUT / 24, 0);
    }
    N.n_leaves = N.leaves + w.A->reads;
    N.n_growing = N.growing;
    N.leaves = N.growing = 0;
    args_to(N.args[A_GROW], (N.n_growing + 31) / 32, 1);
    args_to(N.args[A_LISTS], 2 * N.n_growing, 1);
    args_to(N.args[A_LEAF], (N.n_leaves + 31) / 32, 1);
}

// ---------------------------------------------------------------- new positions

// the turns `pair` of a position with lists
inline void codes_of(thread const Grove& t, device const FNode& d, uint pair, thread uint* code) {
    code[0] = t.acts[act_at(d, 0, pair >> 16)].code;
    code[1] = t.acts[act_at(d, 1, pair & 0xffff)].code;
}
// a position where a second line comes gets a place of its own: the game is played on to it from the one before
inline void f_grow(thread const Forest& w, thread const World& c, uint k) {
    if (k >= w.N->n_growing) return;
    device const FLine& L = w.lines[w.grow[k]];
    if (L.state == L_WIDE) return;
    Grove t = grove(w, L.slot);
    device const FNode& d = t.nodes[L.node];
    device const FNode& b = t.nodes[d.parent];
    uint code[2];
    codes_of(t, b, d.pair, code);
    step(c, t.pos[b.grown - 1], t.pos[d.grown - 1], code[0], code[1]);
}
// Fighter `x`'s list at a position has `total` turns. Which of them get their room now (from `from` to before `to`), and how much of it.
inline uint room_of(device const FLine& L, uint x, uint total, thread uint& from, thread uint& to) {
    bool more = L.state == L_WIDE;
    from = more ? ACT_STEP : 0;
    to = more ? ((L.pair >> x & 1) != 0 ? total : 0) : min(total, (uint)ACT_STEP);
    return to > from ? (to - from + ACT_STEP - 1) / ACT_STEP : 0;
}
// ... and that they are there: `at` is what `room_of` got, and where turn `from` is.
inline void lists_at(device FNode& d, device const FLine& L, uint x, uint total, uint at) {
    if (L.state == L_WIDE) {
        if ((L.pair >> x & 1) != 0) d.more[x] = at;
        return;
    }
    d.at[x] = at;
    ((device ushort*)&d.len)[x] = (ushort)total;
}
// The turns are played: a line's new position is the first that comes after the one that just got its lists, or the one its turns lead to.
inline void f_leaf(thread const Forest& w, thread const World& c, uint k) {
    if (k >= w.N->n_leaves) return;
    uint made = w.N->n_leaves - w.A->reads;
    if (k >= made) {
        w.leaf_pos[k] = w.asked[k - made];
        w.leaf_row[2 * k] = w.leaf_row[2 * k + 1] = NONE;
        w.leaf_row[2 * k + (w.asked_view[k - made] & 1)] = 0;
        return;
    }
    uint me = w.leaf[k];
    device FLine& L = w.lines[me];
    Grove t = grove(w, L.slot);
    device FNode& d = t.nodes[L.id];
    device const FNode& b = t.nodes[L.node];
    uint code[2];
    if (L.state == L_GROW) {
        device FStep& s = w.tails[me * TAIL + L.len - 1];
        s.x = b.at[0] * ACT_STEP;
        s.y = b.at[1] * ACT_STEP;
    }
    codes_of(t, b, L.pair, code);
    uint result = step(c, t.pos[b.grown - 1], w.leaf_pos[k], code[0], code[1]) & 255;
    // (what did not fit for the first time here: a position's flags have all of it since the root)
    uint odd = w.leaf_pos[k].flags & ~(uint)t.pos[b.grown - 1].flags;
    if (odd != 0) aadd(&w.N->bad, (odd & F_SHOTS) != 0 ? 1u : ((odd & F_AREAS) != 0 ? 1u << 16 : 1u << 24));
    if (result != 0) {
        L.v = d.v = outcome_of(result);
        d.state = result;
    }
    w.leaf_row[2 * k] = w.leaf_row[2 * k + 1] = result != 0 ? NONE : 0u;
}
// One fighter's sight of a new position: what the network is told, and whether it was told the same lately. `v`: twice the position's
// place, and the fighter.
inline void f_read(thread const Forest& w, thread const World& c, uint v, device ushort* idx, device float* val, device ushort* cnt) {
    uint k = v >> 1;
    if (k >= w.N->n_leaves || w.leaf_row[v] == NONE) return;
    Out o = inputs_at(idx + v * CAPIN, val + v * CAPIN, true);
    cnt[v] = (ushort)encode(c, w.leaf_pos[k], (int)(v & 1), o);
    uint made = w.N->n_leaves - w.A->reads, q = k < made ? w.told[w.lines[w.leaf[k]].slot].net : w.asked_view[k - made] >> 1;
    o.name.a ^= w.A->salt[q];
    FBoard b = w.boards[o.name.a & w.A->known_mask];
    w.seen[v].a = o.name.a;
    w.seen[v].b = o.name.b;
    // (its numbers are still there, and will be until all lines of this wave have looked: those that are new now are written meanwhile)
    if (b.now != 0 && b.a == o.name.a && b.b == o.name.b && w.N->rows - b.row <= w.A->ring - 2 * LINES_MOST) {
        w.leaf_row[v] = b.row & (w.A->ring - 1);
        aadd(&w.fresh[q].had, 1);
        return;
    }
    // (four rows a group of the first layer, `TILE` a group of the others)
    uint row = aadd(&w.fresh[q].n, 1), layer = A_LAYERS + 3 * q;
    if ((row & 3) == 0) aadd(&w.N->args[layer][1], 1);
    if ((row & 15) == 0) {
        aadd(&w.N->args[layer + 1][1], 1);
        aadd(&w.N->args[layer + 2][1], 1);
    }
    w.seen[w.A->from[q] + row].view = v;
    w.leaf_row[v] = FRESH_ROW | q << FRESH_NET | row;
}
// ---------------------------------------------------------------- and back

// The network's numbers for a new board go where all find them, and to the position they belong to. (Of several boards that want the
// same place in the table one gets it, the first.) Returns what the network says of it.
inline float row_of(thread const Forest& w, device const float* out, uint v, device GRow* to) {
    uint r = w.leaf_row[v], mask = w.A->ring - 1;
    if ((r & FRESH_ROW) == 0) {
        device const GRow* from = w.ring + (size_t)r * ROW;
        row_copy(to, from);
        return row_score(from);
    }
    uint q = (r & ~FRESH_ROW) >> FRESH_NET, row = w.N->rows, a = w.seen[v].a;
    r &= (1u << FRESH_NET) - 1;
    device const float* from = out + (size_t)(w.A->from[q] + r) * OUT;
    for (uint p = 0; p < q; p++) row += w.fresh[p].n;
    row += r;
    row_put(to, w.ring + (size_t)(row & mask) * ROW, from);
    device FBoard& b = w.boards[a & w.A->known_mask];
    if (aswap(&b.now, w.A->now) != w.A->now) {
        b.a = a;
        b.b = w.seen[v].b;
        b.row = row;
    }
    return from[0];
}
inline void f_back(thread const Forest& w, device const float* out, uint me) {
    if (me >= w.A->trees * w.A->k) return;
    device const FLine& L = w.lines[me];
    uint state = L.state, len = L.len;
    if (state == L_NONE) return;
    Grove t = grove(w, L.slot);
    float v = L.v;
    if (state == L_WIDE) {
        t.nodes[L.node].state = W_READY;
        state = L_STOP;
    }
    if (L.leaf != 0) {
        uint k = 2 * (L.leaf - 1);
        if (w.leaf_row[k] != NONE) {
            device GRow* to = t.rows + (size_t)(2 * L.id) * ROW;
            float a = row_of(w, out, k, to), b = row_of(w, out, k + 1, to + ROW);
            v = whole(worth_of((a - b) * 0.5f));
            t.nodes[L.id].v = v;
            t.nodes[L.id].state = W_READY;
        }
        if (state == L_GROW) t.nodes[L.node].state = W_READY;
    }
    device const FStep* tail = w.tails + me * TAIL;
    for (uint k = 0; k < len; k++) {
        FStep s = tail[k];
        float more = state == L_STOP ? -s.est : v - s.est;
        if (more != 0.0f) faddd(&t.nodes[s.node].w, more);
        if (state == L_GROW && k + 1 == len) {
            aadd(&t.acts[s.x].n, 1);
            aadd(&t.acts[s.y].n, 1);
            faddd(&t.acts[s.x].w, v);
            faddd(&t.acts[s.y].w, -v);
            continue;
        }
        if (state == L_STOP) {
            aadd(&t.nodes[s.node].n, NONE);
            aadd(&t.acts[s.x].n, NONE);
            aadd(&t.acts[s.y].n, NONE);
        }
        if (more != 0.0f) {
            faddd(&t.acts[s.x].w, more);
            faddd(&t.acts[s.y].w, -more);
        }
    }
}
// the numbers that somebody asked for (`FAsk::reads`)
inline void f_answer(thread const Forest& w, device const float* out, uint i) {
    if (i >= w.A->reads) return;
    row_of(w, out, 2 * (w.N->n_leaves - w.A->reads + i) + (w.asked_view[i] & 1), w.answers + (size_t)i * ROW);
}
