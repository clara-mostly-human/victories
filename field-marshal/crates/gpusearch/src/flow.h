// The search as a steady flow: the tree stays with one processor core, and the graphics chip works out new positions
// (turns played, network, list of turns) in batches while the core goes on down the tree.
//
// A line goes down by the picking rule until it comes to a position nobody has been to:
//   its answer is there already    the line has its result at once, and the next one knows of it
//   its answer is not there yet    the line waits. It counts as a visit with the average of the pair of turns it took (at the
//                                  last position: of each turn), at every position on its way, until the answer comes
// A few lines are on their way down at the same time, one position each in turn, because most of a walk is waiting for memory:
// each asks for the next position's memory and lets the others go on. A line on its way counts with its turns' averages.
// At most 1 + cap * lines-so-far lines may wait below a position. One that finds a position full stops there, and keeps its
// visits on the way until the next batch comes in, so that the next lines look elsewhere.
// The graphics chip gets more than was asked for: the first pair of turns of every position that a line waited for, because
// that is where the next line through it goes.
//
// With `join` all ways to a position share one place in the tree, with its lines and results. That two ways lead to the same
// one is known when the answer for the second is there: its place then only says where the first is, the turns lead there from
// now on, and the line that waited ends with what the lines before it found there. A line's result goes to the turns it took
// itself. No way leads back to where it came from, because the tick is part of a position.
//
// Only the core writes the tree. The chip writes positions, lists of turns and one answer a position (`GGot`); lists start at
// 128 bytes, so that the core never writes in a line of memory that the chip is still writing.

struct GAsk {
    uint id, from;    // the position to work out, and the one before it (NONE: `id` is in place, only its answer is wanted)
    uint code[2];     // the turns between them
};
struct GGot {
    float v;
    uint result;      // as `GPos::result`; 256 when it did not fit
    uint acts[2], len[2];
    GName name;
};
#define LIST_STEP 8   /* turns a list's room is a multiple of */
// Batches may be worked on side by side, so each of those out at once has a part of the store of lists to itself.
#define PARTS 4
#define PART_LEN(max_acts) ((max_acts) / PARTS / LIST_STEP * LIST_STEP)
#define ALL_PARTS (PARTS + 1)   /* and one more behind them that only the core writes (`FlowHow::own`) */
#define FLOW_VALUE(at, n) ((uint)(at) | (uint)(n) << 16)

#ifndef __METAL_VERSION__
// GNode::q in this search: asked for, there but no line has been, been to, the same position as another one
enum { N_AWAY = 0, N_READY = 1, N_SEEN = 2, N_SAME = 3 };

// The table of children: eight places a bucket, one line of memory. A position's first children lie in the bucket of its own
// number, which can be fetched before the turns are picked; the rest by pair. A place whose `from` was written in another
// round (`Flow::round`) is free, so emptying the table costs nothing.
struct FlowKid {
    uint from, id;      // the position | the round << NODE_BITS; the child + 1
    uint acts[2];       // where the child's lists start / LIST_STEP | the pair's turn << 24
};
#define BUCKET 8
#define NODE_BITS 21
#define ROOT_ROOM 256                          /* turns a root's list has room for: shots ahead of a moving target are added there */
#define ROOT_LIST(x) (LIST_STEP + (x) * ROOT_ROOM)
#define LIST0 (LIST_STEP + 2 * ROOT_ROOM)      /* where all the other lists begin (0 says "no lists" in the table of children) */

struct FlowHow {
    float c, fpu, cap;
    uint depth, most;     // most: lines waiting at once
    uint kids;            // pairs of turns worked out ahead, a position that a line waited for
    uint walkers;         // lines on their way down at once
    uint join;            // 1: all ways to a position share it; 2: and hear of the lines that came by the others
    uint max_nodes, max_acts;
    float even;           // the part of the shares that all turns of a list get alike (the chip's part uses it)
    uint known;           // boards whose numbers from the network the chip keeps, a power of two; 0: none (`net.metal`)
    uint together, heavy; // up to so many lines go down as one, one for every `heavy` lines that both turns have had; 1: each by itself
    uint armed;           // hand-overs written down ahead (the chip's part, `shim.m`)
    uint own;             // turns there is room for behind `max_acts`, for the lists of positions that `flow_put` brings
};
struct FlowStep {
    uint at, x, y;        // the position, and where the two turns taken there lie in the store of lists
    float a, b;           // what the line counts as here now, for fighter 0's turn (and the position) and for fighter 1's
};
struct FlowLine {
    uint len, node, acts[2];
    uint many;            // lines that go this way together so far (`flow_split`)
    uint start;           // where it began, with `Flow::direct`
    FlowStep step[80];
};
// The search may be one half of a larger one (`joint.rs`): some positions near the root are shared with the other half, and count its
// lines too. From those on this half only takes the pairs of turns that are its own. A line that picks another one is for the other half
// to do: it ends there, and keeps its visits until the two halves put their counts together (`flow_recall`), so that the next ones pick
// as if it was under way.
// (A pair that is D_LATER will be shared as soon as both trees have its lists. One that is D_LEAVES was this half's, and goes to the other one when the
// lines under way there have ended. No new ones go to either.)
// At a shared position there may be many times more such visits than lines, and results added while the sums are that large would lose
// their last digits for good. So its sums are kept in `Flow::exact` too, at the place that its `same` tells beside D_SHARED.
enum { D_SHARED = 1, D_OWN = 2, D_LATER = 3, D_LEAVES = D_LATER | 1 << 2 };
#define EXACT (1 + 2 * ROOT_ROOM)   /* the position's own, and those of each fighter's turns */
struct FlowAbroad {
    FlowStep step;
    uint many;
    uint pair;          // at its last step: the pair of turns it picked, NONE at the ones before
};
struct FlowTold {
    uint lines, at_once, walks, stopped, asked, ahead, deep, bad, joined;
};
// the positions of the tree by name; a place that was written in another round is free
struct FlowName {
    GName name;
    uint id, round;
};
// (for `flow_reach`) the position before, the place this one leads to, its lines
struct FlowWay {
    uint from, at, lines;
};
// The other half's tree (`wave.h`), where the core goes on after a pair that it was given: only what comes after a pair of its own is looked at, and the
// waves write nothing there.
struct FlowThere {
    const WNode* nodes;
    const GPos* pos;
    const GAct* acts;
    const WKid* kids;
    uint round, mask;
};
// One of the positions where this half's lines begin while it is given its own pieces of the tree (`joint.rs`): how many are to begin there until the halves tell
// each other something again, how many did, and those that stopped since the last answers came. `START_STOPS` of them, and none begins there before the next ones.
// `len` pairs of turns lead there from the root, from `Flow::before` `way` on: the lines count at the positions before it as if they had picked them.
struct FlowStart { uint at, want, way, len, got, stops; };
struct FlowPick { uint at, pair; };
#define START_STOPS 6
struct Flow {
    FlowHow H;
    bool direct;                                // lines begin at `starts` and not at the root
    std::vector<FlowStart> starts;
    std::vector<FlowPick> before;
    size_t start;                               // whose turn it is, and how many of its lines in a row began
    uint in_row;
    GNode* nodes;
    GPos* pos;
    GAct* acts;
    FlowKid* table;
    uint buckets, n_nodes, waiting, tired, walking;
    uint settled;                               // positions whose answers came
    uint part, tops[ALL_PARTS];                     // the length of a part of the store of lists; where the last list in each ends
    uint root, round;
    std::vector<float> dear[2];                 // what each of a fighter's turns at the root costs (`gs_flow_dear`); empty: nothing
    uint goal;                                  // no more lines than this, counted as `FlowTold::lines`
    int first;                                  // the fighter whose first turn is given (`flow_ponder`), -1 none, 2: the pair is (`flow_pair`)
    uint first_turn, started;                   // that turn; lines begun with it
    float left, least;                          // lines still to come for each through the root so far; and see `flow_wanted`
    std::vector<uint> pairs;                    // with `first` 2: the pairs of turns lines may begin with
    uint floor;                                 // and how many lines each of them is to have
    std::vector<double> odds;                   // how often the other fighter's turns go with it
    std::vector<uint> given;
    std::vector<uint> cuts;                     // the first position of every batch that has come back: the lists of a batch
                                                // lie behind those of the batches before it in the same part
    uint joins;                                 // `FlowHow::join` from the next planting on
    std::vector<FlowName> places;               // with `join`: every position's place
    std::vector<GName> names;                   // and its name
    uint names_round;
    std::vector<unsigned short> levels;         // and how many turns it is from the first position planted
    std::vector<uint> to, ways, order;          // (for `flow_keep`: `to` is where each position goes)
    std::vector<uint> stay;                     // (and those that stay)
    std::vector<FlowWay> way;
    std::vector<std::array<uint, ALL_PARTS>> pasts; // (and there: before where in each part no list of each batch lies)
    std::vector<std::array<uint, ALL_PARTS>> helds; // (and how much each batch's lists take in each part)
    std::vector<GAct> hold;
    std::vector<FlowLine> lines;
    std::vector<uint> room, ghosts;             // lines not in use; lines stopped
    std::vector<uint> walk;                     // the lines on their way down
    std::vector<GAsk> asks;                     // wanted, not handed over yet
    std::vector<std::pair<uint, uint>> kids;    // to be asked for when there is room: position, pair
    FlowTold told;
    float coarse;                               // sums of results from here on are rounded up or down by chance (`flow_add`)
    uint chance;
    uint weigh;                                 // from so many lines on a position is weighed (`flow_weigh`), 0: none is
    uint weigh_every;                           // and again after so many more, or a quarter more where that is less
    std::vector<uint> weighed;                  // and how many it has when that is done the next time
    float usual;                                // how often a fighter takes one of its usual turns in place of its best (`flow_usual`), 0: never
    uint usual_from;                            // at positions with so many lines and more
    bool apart;                                 // one half of a search (`FlowAbroad`)
    // This half takes a pair that a line of its picks and nobody has, while less than `core` of its picks since the last recall are its own, and
    // while the other half can't have had more than `little` lines there.
    float core, little, grain;
    uint owned, lent;                           // its picks since then: its own, and those for the other half
    uint most_lent;                             // beyond so many of the latter none counts for several any more
    std::vector<std::pair<uint, uint>> took;    // the positions it took, and their lines then
    std::vector<FlowAbroad> abroad;
    std::vector<uint> shared;                   // the shared positions, and their sums of results
    std::vector<double> exact;
    // For each position that came over from the other half: its place there + 1, else 0. Its counts here are those it had there and all since then. What
    // comes after it stays there until a line of the core's comes to it (`flow_over`).
    std::vector<uint> links;
    FlowThere there;
};

// where the lists of part `p` begin
static inline uint flow_part(const Flow& f, uint p) { return p == 0 ? LIST0 : p * f.part; }
// no room for another position, counting the lists that positions still away may need
static inline bool flow_full(const Flow& f) {
    uint most = 0;
    for (uint p = 0; p < PARTS; p++) most = std::max(most, f.tops[p] - p * f.part);
    return f.n_nodes >= f.H.max_nodes || most + (size_t)(f.n_nodes - f.settled + 1) * 2 * TURNS_MAX > f.part;
}
// (with GPUSEARCH_APART=1 in the environment of the build the parts of a line stay functions of their own, for a look at where
// the time goes)
#ifdef APART
#define PART __attribute__((noinline))
#else
#define PART
#endif
static inline void fetch(const void* p) { __builtin_prefetch(p, 1, 3); }
static inline void read_soon(const void* p) { __builtin_prefetch(p, 0, 3); }
static inline void fetch_line(const void* p) {
    fetch(p);
#ifndef __APPLE__
    fetch((const char*)p + 64);  // (lines of 64 bytes)
#endif
}

// The best turn of a list. Turns stand by their share, so no untried one but the first can win: that is at `hi` at the latest.
// Eight at a time, which most lists end with: a jump whose way nobody can guess costs as much as another eight.
PART static inline uint flow_best(const GAct* a, uint len, uint hi, float c_root, float unseen) {
    uint most = hi < len ? hi + 1 : len;
#ifdef __ARM_NEON
    float32x4_t un = vdupq_n_f32(unseen), one = vdupq_n_f32(1.0f), none = vdupq_n_f32(-1e30f);
    uint32x4_t last = vdupq_n_u32(most), i = {0, 1, 2, 3}, four = vdupq_n_u32(4);
    float top = -1e30f;
    uint at = 0;
    for (uint k = 0;;) {
        // (a list has room for a multiple of eight turns, so the last eight may be read whole)
        float32x4_t u[2];
        for (uint h = 0; h < 2; h++) {
            float32x4x4_t v = vld4q_f32((const float*)(a + k + 4 * h));
            uint32x4_t lines = vreinterpretq_u32_f32(v.val[2]);
            float32x4_t n = vcvtq_f32_u32(lines);
            float32x4_t q = vbslq_f32(vtstq_u32(lines, lines), vdivq_f32(v.val[3], n), un);
            u[h] = vbslq_f32(vcltq_u32(i, last), vaddq_f32(q, vdivq_f32(vmulq_n_f32(v.val[1], c_root), vaddq_f32(one, n))), none);
            i = vaddq_u32(i, four);
        }
        float t = vmaxvq_f32(vmaxq_f32(u[0], u[1]));
        float32x4_t all = vdupq_n_f32(t);
        uint8x8_t is = vmovn_u16(vuzp1q_u16(vreinterpretq_u16_u32(vceqq_f32(u[0], all)), vreinterpretq_u16_u32(vceqq_f32(u[1], all))));
        uint first = k + (uint)__builtin_ctzll(vget_lane_u64(vreinterpret_u64_u8(is), 0)) / 8;
        at = t > top ? first : at;
        top = t > top ? t : top;
        if ((k += 8) >= most) return at;
    }
#else
    float top = -1e30f;
    uint at = 0;
    for (uint k = 0; k < most; k++) {
        float n = (float)a[k].n, u = (a[k].n > 0 ? a[k].w / n : unseen) + c_root * a[k].prior / (1.0f + n);
        if (u > top) {
            top = u;
            at = k;
        }
    }
    return at;
#endif
}
// the same at a root whose turns have prices: all of them are looked at
static uint flow_best_dear(const GAct* a, uint len, const std::vector<float>& dear, float c_root, float unseen) {
    float top = -1e30f;
    uint at = 0;
    for (uint k = 0; k < len; k++) {
        float n = (float)a[k].n, u = (a[k].n > 0 ? a[k].w / n : unseen) - (k < dear.size() ? dear[k] : 0.0f) + c_root * a[k].prior / (1.0f + n);
        if (u > top) {
            top = u;
            at = k;
        }
    }
    return at;
}
// (one after the other: that way no bucket is the first one of more positions than another)
static inline FlowKid* flow_home(const Flow& f, uint node) { return f.table + (size_t)(node & (f.buckets - 1)) * BUCKET; }
static inline bool flow_free(const Flow& f, const FlowKid& k) { return k.from >> NODE_BITS != f.round; }
static inline bool flow_is(const Flow& f, const FlowKid& k, uint node, uint pair) { return k.from == (node | f.round << NODE_BITS) && (k.acts[0] >> 24) == pair >> 16 && (k.acts[1] >> 24) == (pair & 0xffff); }
// where the child stands in a bucket, BUCKET when it does not: all eight places at once, with no jump on where it is
static inline uint flow_look(const Flow& f, const FlowKid* b, uint node, uint pair) {
#ifdef __ARM_NEON
    uint32x4_t from = vdupq_n_u32(node | f.round << NODE_BITS), turns = vdupq_n_u32(pair >> 8 | (pair & 0xff));
    uint32x4x4_t v = vld4q_u32((const uint32_t*)b), w = vld4q_u32((const uint32_t*)(b + 4));
    // (each turn stands in the top byte of its number)
    uint32x4_t x = vandq_u32(vceqq_u32(v.val[0], from), vceqq_u32(vshrq_n_u32(vsriq_n_u32(v.val[2], v.val[3], 8), 16), turns));
    uint32x4_t y = vandq_u32(vceqq_u32(w.val[0], from), vceqq_u32(vshrq_n_u32(vsriq_n_u32(w.val[2], w.val[3], 8), 16), turns));
    uint64_t at = vget_lane_u64(vreinterpret_u64_u8(vmovn_u16(vuzp1q_u16(vreinterpretq_u16_u32(x), vreinterpretq_u16_u32(y)))), 0);
    return at ? (uint)__builtin_ctzll(at) / 8 : BUCKET;
#else
    for (uint k = 0; k < BUCKET; k++)
        if (flow_is(f, b[k], node, pair)) return k;
    return BUCKET;
#endif
}
// the child's place in the table, NULL: none
PART static inline FlowKid* flow_next(const Flow& f, uint node, uint pair) {
    FlowKid* b = flow_home(f, node);
    uint k = flow_look(f, b, node, pair);
    if (k < BUCKET) return b + k;
    if (flow_free(f, b[BUCKET - 1])) return NULL;  // (a bucket fills from the front)
    for (uint h = key_of(node, pair);; h++) {
        b = f.table + (size_t)(h & (f.buckets - 1)) * BUCKET;
        k = flow_look(f, b, node, pair);
        if (k < BUCKET) return b + k;
        if (flow_free(f, b[BUCKET - 1])) return NULL;
    }
}
// the child's place in the table; with `add`, a free place for it. NULL: none
static inline FlowKid* flow_kid(const Flow& f, uint node, uint pair, bool add) {
    FlowKid* b = flow_home(f, node);
    for (uint k = 0; k < BUCKET; k++) {
        if (flow_free(f, b[k])) return add ? b + k : NULL;
        if (flow_is(f, b[k], node, pair)) return b + k;
    }
    for (uint h = key_of(node, pair);; h++) {
        b = f.table + (size_t)(h & (f.buckets - 1)) * BUCKET;
        for (uint k = 0; k < BUCKET; k++) {
            if (flow_free(f, b[k])) return add ? b + k : NULL;
            if (flow_is(f, b[k], node, pair)) return b + k;
        }
    }
}
// empties the table
static void flow_forget(Flow& f) {
    if (++f.round >> (32 - NODE_BITS) != 0) {
        memset((void*)f.table, 0, (size_t)f.buckets * BUCKET * sizeof(FlowKid));
        f.round = 1;
    }
    if (f.H.join != 0) {
        if (f.places.empty()) {
            size_t n = 1024;
            while (n < 2 * (size_t)f.H.max_nodes) n *= 2;
            f.places.assign(n, FlowName{{0, 0}, 0, 0});
            f.names.resize(f.H.max_nodes);
            f.levels.resize(f.H.max_nodes);
            // (not at the first move, which would wait for the memory)
            f.to.resize(f.H.max_nodes);
            f.way.resize(f.H.max_nodes);
            f.order.resize(f.H.max_nodes);
            f.ways.resize(f.H.max_nodes);
            f.names_round = 0;
        }
        if (++f.names_round == 0) {
            for (FlowName& t : f.places) t.round = 0;
            f.names_round = 1;
        }
    }
}
// the place of the position with this name: `id`, from now on, when there was none
static inline uint flow_same(Flow& f, GName name, uint id) {
    size_t most = f.places.size() - 1;
    for (size_t h = name.a & most;; h = (h + 1) & most) {
        FlowName& t = f.places[h];
        if (t.round != f.names_round) {
            t = {name, id, f.names_round};
            return id;
        }
        if (t.name.a == name.a && t.name.b == name.b) return t.id;
    }
}
PART static uint flow_new(Flow& f, uint from, uint pair) {
    uint id = f.n_nodes++;
    GNode& d = f.nodes[id];
    memset((void*)&d, 0, sizeof d);
    d.parent = from;
    d.pair = pair;
    if (!f.links.empty()) f.links[id] = 0;
    if (!f.weighed.empty()) f.weighed[id] = 0;
    if (f.H.join != 0) f.levels[id] = from != NONE ? f.levels[from] + 1 : 0;
    if (from != NONE) {
        FlowKid* k = flow_kid(f, from, pair, true);
        *k = {from | f.round << NODE_BITS, id + 1, {(pair >> 16) << 24, (pair & 0xffff) << 24}};
        d.spare = (uint)(k - f.table);
        f.asks.push_back({id, from, {f.acts[f.nodes[from].acts[0] + (pair >> 16)].code, f.acts[f.nodes[from].acts[1] + (pair & 0xffff)].code}});
    } else {
        f.asks.push_back({id, NONE, {0, 0}});
    }
    return id;
}
// Position `id`, which `pair` leads to from `from`, is known from the other half only (`flow_known`): it gets lists of its own, in a new place. Returns that.
PART static uint flow_wake(Flow& f, uint from, uint pair, uint id) {
    float v = f.nodes[id].v;
    f.nodes[id].parent = NONE;
    uint now = flow_new(f, from, pair);
    f.nodes[now].v = v;
    f.nodes[now].hi[0] = 1;
    f.told.asked++;
    return now;
}
// The place in the other half's tree that `pair` leads to from its position `node`, + 1; 0: nothing yet. (The waves may be adding others next to it.)
static inline uint there_kid(const FlowThere& t, uint node, uint pair) {
    uint own = node | t.round << NODE_BITS_;
    for (uint h = key_of(node, pair) & t.mask;; h = (h + 1) & t.mask)
        for (uint k = 0; k < KIDS; k++) {
            const WKid& e = t.kids[(size_t)h * KIDS + k];
            if (e.from == own && e.at[0] >> 24 == pair >> 16 && e.at[1] >> 24 == (pair & 0xffff)) return e.id;
            if (e.from >> NODE_BITS_ != t.round) return 0;
        }
}
static uint flow_put(Flow& f, uint from, uint pair, const GPos& pos, float v, uint n, float w, uint len, const GAct* a, const GAct* b, uint link);
static bool flow_known(Flow& f, uint from, uint pair, float v, uint result);
// What the other half knows of the position that `pair` leads to from `node`, which came over from there, comes over too. false: it knows nothing, or there is no room.
PART static bool flow_over(Flow& f, uint node, uint pair) {
    uint id = there_kid(f.there, f.links[node] - 1, pair);
    if (id == 0) return false;
    const WNode& e = f.there.nodes[id - 1];
    if (e.state == W_READY && e.len != 0 && e.grown != 0)
        return flow_put(f, node, pair, f.there.pos[e.grown - 1], e.v, e.n, e.w, e.len, f.there.acts + (size_t)e.at[0] * ACT_STEP, f.there.acts + (size_t)e.at[1] * ACT_STEP, id) != NONE;
    return e.state < W_AWAY && flow_known(f, node, pair, e.v, e.state);
}
// `a` more for a position and fighter 0's turn there, and `b` for fighter 1's, where it is shared
static inline void flow_exact(Flow& f, const FlowStep& s, double a, double b) {
    const GNode& d = f.nodes[s.at];
    if (!f.apart || (d.same & 3) != D_SHARED) return;
    double* e = f.exact.data() + (size_t)(d.same >> 2) * EXACT;
    e[0] += a;
    e[1 + s.x - d.acts[0]] += a;
    e[1 + ROOT_ROOM + s.y - d.acts[1]] += b;
}
// `v` more for a sum of results. The larger the sum, the coarser are 32 bits: by .06 at 500,000 and more. Every line changes the sums by about as much
// as the line before it, so rounded to the nearest they would all be rounded the same way, and with a million lines a turn's average came out up to .013
// too high or too low, where good turns are .001 apart. So a large sum goes up or down by chance, as often as is right on average: what is left of
// a million of them is some .00003.
static inline void flow_add(Flow& f, float& w, float v) {
    if (fabsf(w) < f.coarse) {
        w += v;
        return;
    }
    uint b;
    float step;
    memcpy(&b, &w, 4);
    b &= 0x7f800000;
    memcpy(&step, &b, 4);
    f.chance = f.chance * 1664525 + 1013904223;
    w = (float)((double)w + v + ((double)f.chance * 0x1p-32 - 0.5) * (step * 0x1p-23f));
}
// the line counts as (a, b) at step `s` from now on (`many`: and so do as many as go with it)
static inline void flow_as(Flow& f, FlowStep& s, float a, float b, float many = 1.0f) {
    GNode& d = f.nodes[s.at];
    GAct &x = f.acts[s.x], &y = f.acts[s.y];
    flow_add(f, d.w, (a - s.a) * many);
    flow_add(f, x.w, (a - s.a) * many);
    flow_add(f, y.w, (b - s.b) * many);
    flow_exact(f, s, ((double)a - s.a) * many, ((double)b - s.b) * many);
    s.a = a;
    s.b = b;
}
// the line's result is `v`: every position on its way counts it. With `join` 2 a position that several ways lead to hands on
// the average of all its lines instead of this one's result, so that the ones before it hear of the lines that came by others.
PART static inline void flow_count(Flow& f, FlowLine& l, float v, uint waited) {
    bool hears = f.H.join > 1;
    for (uint k = l.len; k-- > 0;) {
        flow_as(f, l.step[k], v, -v);
        GNode& d = f.nodes[l.step[k].at];
        d.weave -= waited;
        if (hears && d.same != 0) v = (d.w + d.v) / (float)(d.n + 1);
    }
}
// What the turns of position `node` are worth is worked out anew from what is known after each of the other fighter's answers, as often as that one gives them now.
// A turn's own lines say something else. They are those that found room: where an answer leads to a position that waits for the network, or down a row of forced
// turns, the lines that wanted to go there stopped, and the turn's result comes from its other answers. One whose good answers are missing looks far better than it is.
// And its first lines count as much as its last ones, though they were worth what was known then.
// (An answer that nothing is known about: the turn is worth less by what that answer is better than the other fighter's others.)
#define WEIGH_MOST 256
PART static void flow_weigh(Flow& f, uint node) {
    GNode& d = f.nodes[node];
    uint len[2] = {std::min(d.len & 0xffff, d.hi[0]), std::min(d.len >> 16, d.hi[1])};
    if (len[0] > WEIGH_MOST || len[1] > WEIGH_MOST || d.n == 0) return;
    GAct* l[2] = {f.acts + d.acts[0], f.acts + d.acts[1]};
    float had[2][WEIGH_MOST], sum[2][WEIGH_MOST], all[2][WEIGH_MOST], n = (float)d.n, mean = d.w / n;
    // (answers that are given one time in a hundred count)
    uint often[2][WEIGH_MOST], many[2] = {0, 0};
    for (uint x = 0; x < 2; x++)
        for (uint i = 0; i < len[x]; i++) {
            const GAct& a = l[x][i];
            had[x][i] = a.n > 0 ? a.w / (float)a.n : 0.0f;
            sum[x][i] = all[x][i] = 0.0f;
            if ((float)a.n >= 0.01f * n) often[x][many[x]++] = i;
        }
    auto pair = [&](uint i, uint j, bool first, bool second) {
        const FlowKid* k = flow_next(f, node, i << 16 | j);
        float v = 0.0f;
        bool known = false;
        if (k != NULL) {
            const GNode& t = f.nodes[k->id - 1];
            known = t.q != N_AWAY || t.n > 0;
            v = (t.w + t.v) / (float)(t.n + 1);
        }
        if (first) {
            float m = (float)l[1][j].n;
            sum[0][i] += m * (known ? v : had[0][i] - (had[1][j] + mean));
            all[0][i] += m;
        }
        if (second) {
            float m = (float)l[0][i].n;
            sum[1][j] += m * (known ? -v : had[1][j] - (had[0][i] - mean));
            all[1][j] += m;
        }
    };
    for (uint q = 0; q < many[1]; q++)
        for (uint i = 0; i < len[0]; i++)
            if (l[0][i].n > 0) pair(i, often[1][q], true, (float)l[0][i].n >= 0.01f * n);
    for (uint p = 0; p < many[0]; p++)
        for (uint j = 0; j < len[1]; j++)
            if (l[1][j].n > 0 && (float)l[1][j].n < 0.01f * n) pair(often[0][p], j, false, true);
    // (a line under way counts as its turns' averages until it ends, which are not the same for both fighters: what that comes to stays, the line takes it back)
    double open = d.w;
    for (uint i = 0; i < len[1]; i++) open += l[1][i].w;
    // (both fighters' turns come to the same worth of the position, but for what is not known: the middle of the two)
    double w[2] = {0.0, 0.0};
    for (uint x = 0; x < 2; x++)
        for (uint i = 0; i < len[x]; i++) {
            if (l[x][i].n > 0 && all[x][i] > 0.0f) l[x][i].w = std::max(-1.0f, std::min(1.0f, sum[x][i] / all[x][i])) * (float)l[x][i].n;
            w[x] += l[x][i].w;
        }
    double off = 0.5 * (w[0] + w[1]) / n;
    for (uint x = 0; x < 2; x++)
        for (uint i = 0; i < len[x]; i++) l[x][i].w -= (float)((x == 0 ? off : off - open / n) * l[x][i].n);
    d.w = (float)(0.5 * (w[0] - w[1]));
}
static void flow_enter(Flow& f, FlowLine& l, uint node, uint acts0, uint acts1) {
    l.node = node;
    l.acts[0] = acts0;
    l.acts[1] = acts1;
    fetch(f.nodes + node);
    fetch_line(f.acts + acts0);
    fetch_line(f.acts + acts1);
    fetch_line(flow_home(f, node));
}
// With `first` 2: the pair of turns the next line begins with, the one with the fewest lines among those that have not got `floor` yet. (Lines on their
// way count.) One that nobody has been to, or whose position has as many lines waiting as it may, is passed over until the next answers. NONE: none is
// left for now.
static uint flow_pair(const Flow& f) {
    uint at = NONE, fewest = f.floor;
    for (uint pair : f.pairs) {
        const FlowKid* k = flow_next(f, f.root, pair);
        uint n = 0;
        if (k != NULL) {
            const GNode& t = f.nodes[k->id - 1];
            // (there is no use in more lines through a pair that ends the game)
            if (t.result != 0 || (t.q == N_AWAY && (t.place | t.hi[0]) != 0)) continue;
            // (its value came first, and its lists are still to come: `flow_settle`)
            if (t.q != N_AWAY && ((k->acts[0] | k->acts[1]) & 0xffffff) == 0) continue;
            if (t.q != N_AWAY && t.weave >= 1 + (uint)std::ceil(f.H.cap * (float)(t.n - t.weave))) continue;
            n = t.q == N_AWAY || t.q == N_READY ? 0 : 1 + t.n;
        }
        if (n < fewest) {
            fewest = n;
            at = pair;
        }
    }
    return at;
}
// a line from the top, when one may start
PART static bool flow_begin(Flow& f) {
    uint top = f.root, from = 0;
    if (f.direct) {
        size_t k = 0;
        for (; k < f.starts.size(); k++) {
            FlowStart& s = f.starts[f.start];
            if (s.got < s.want && (s.stops < START_STOPS || s.len == 0) && f.in_row <= s.want / 8) break;
            f.in_row = 0;
            f.start = f.start + 1 < f.starts.size() ? f.start + 1 : 0;
        }
        if (k == f.starts.size()) return false;
        from = (uint)f.start;
        top = f.starts[from].at;
    }
    uint many = f.H.walkers > 1 ? std::max(std::min(f.H.together, f.nodes[top].n / f.H.heavy), 1u) : 1, on = f.waiting + f.walking;
    size_t kept = f.walking - f.walk.size();  // (places for the lines that go down as part of another one)
    if (f.first == 2) {
        // (one at a time from the root on, so that each knows which pair the one before it took)
        for (uint slot : f.walk)
            if (f.lines[slot].len == 0) return false;
        if (flow_pair(f) == NONE) return false;
        many = 1;
    }
    if (on + many > f.H.most || f.told.lines + on + many > f.goal || f.room.size() < kept + many) many = 1;
    if (on >= f.H.most || f.tired >= 256 || f.room.size() <= kept || f.told.lines + on >= f.goal) return false;
    uint slot = f.room.back();
    f.room.pop_back();
    FlowLine& l = f.lines[slot];
    l.len = 0;
    l.many = many;
    l.start = from;
    if (f.direct) {
        f.starts[from].got += many;
        f.in_row += many;
        const FlowStart& s = f.starts[from];
        for (uint k = 0; k < s.len; k++) {
            const FlowPick& p = f.before[s.way + k];
            GNode& d = f.nodes[p.at];
            uint i = p.pair >> 16, j = p.pair & 0xffff;
            GAct &x = f.acts[d.acts[0] + i], &y = f.acts[d.acts[1] + j];
            FlowStep& t = l.step[k];
            t = {p.at, d.acts[0] + i, d.acts[1] + j, 0.0f, 0.0f};
            float a = x.n > 0 ? x.w / (float)x.n : d.v, b = y.n > 0 ? y.w / (float)y.n : -d.v;
            d.n += many;
            x.n += many;
            y.n += many;
            flow_as(f, t, a, b, (float)many);
            d.hi[0] = std::max(d.hi[0], i + 1);
            d.hi[1] = std::max(d.hi[1], j + 1);
        }
        l.len = s.len;
    }
    flow_enter(f, l, top, f.nodes[top].acts[0], f.nodes[top].acts[1]);
    f.walk.push_back(slot);
    f.walking += many;
    f.told.walks += many;
    return true;
}
enum { L_ON, L_DONE, L_WAITS, L_FULL, L_ABROAD };
// the other fighter's turn for the next line that begins with the given one: the one furthest behind its share
static uint flow_reply(Flow& f, uint many) {
    double best = -1e300;
    uint at = 0;
    f.started += many;
    for (uint i = 0; i < f.odds.size(); i++) {
        double behind = f.odds[i] * (double)f.started - (double)f.given[i];
        if (f.odds[i] > 0.0 && behind > best) {
            best = behind;
            at = i;
        }
    }
    f.given[at] += many;
    return at;
}
// Where many lines have been, a few that start together pick the same turns anyway, or nearly so: up to `together` of them go
// down as one, and each counts, one for every `heavy` lines that both turns have had. Where that is not enough for all of them
// half of them stay behind, and pick again after the others.
static void flow_split(Flow& f, FlowLine& l) {
    uint slot = f.room.back();
    f.room.pop_back();
    FlowLine& t = f.lines[slot];
    t.len = l.len;
    t.node = l.node;
    t.acts[0] = l.acts[0];
    t.acts[1] = l.acts[1];
    t.many = l.many / 2;
    t.start = l.start;
    l.many -= t.many;
    std::copy(l.step, l.step + l.len, t.step);
    f.walk.push_back(slot);
}
// A turn by chance, each as often as lines took it so far.
// Two fighters who both take what is best by the same counts step in time with each other. Where neither has one best turn, some pairs of turns never meet
// then, and the results are not those of the mixes the counts show: a table solved to +.20 came to +.12, after 1,000 lines as after 50,000. Where each of
// them now and then takes a usual turn whatever the other does, that ends. At positions with few lines the counts are not yet worth following.
static inline float flow_dice(Flow& f) {
    f.chance = f.chance * 1664525 + 1013904223;
    return (float)(mix(f.chance) >> 8) * 0x1p-24f;
}
static inline uint flow_usual(Flow& f, const GAct* a, uint hi, uint best) {
    if (flow_dice(f) >= f.usual) return best;
    uint all = 0;
    for (uint k = 0; k < hi; k++) all += a[k].n;
    uint at = (uint)(flow_dice(f) * (float)all);
    for (uint k = 0; k < hi; k++) {
        if (at < a[k].n) return k;
        at -= a[k].n;
    }
    return best;
}
// One position on; `v`: the result when the line is done.
// The line counts as one that waits, at every position on its way from the moment it comes by. Until it has its result it counts
// with the average of the pair of turns it took, without itself: that is known at the position they lead to.
// (`GROUP`: the line may stand for several. The others take the same way without all that is about groups)
template <bool GROUP> PART static inline int flow_on(Flow& f, uint slot, bool alone, float& v) {
    FlowLine& l = f.lines[slot];
    uint node = l.node, len = l.len;
    GNode& d = f.nodes[node];
    // (a pair of turns may be new where each of them is not)
    while (GROUP && l.many > 1 && d.n < f.H.heavy * l.many) flow_split(f, l);
    if (len > 0) {
        if ((d.q == N_READY) | (len >= f.H.depth)) {
            // (the line ends here after all)
            if (d.q == N_READY) {
                if (f.H.kids > 0) f.kids.push_back({node, 0});
                d.q = N_SEEN;
            }
            v = d.v;
            return L_DONE;
        }
        float m = (d.v + d.w) / (float)(1 + d.n);
        // (a line by itself is seen by nobody before it ends, and without the averages the sums stay exact)
        if (!alone) flow_as(f, l.step[len - 1], m, -m, GROUP ? (float)l.many : 1.0f);
    }
    uint n = d.n;
    if (node != f.root && d.weave >= 1 + (uint)std::ceil(f.H.cap * (float)(n - d.weave))) return L_FULL;
    // (a position that is shared with the other half of the search has more lines than this one knows of)
    if (f.weigh != 0 && n >= f.weigh && n >= f.weighed[node] && !(f.apart && (d.same & 3) == D_SHARED)) {
        flow_weigh(f, node);
        f.weighed[node] = n + std::min(n / 4, f.weigh_every);
    }
    GAct *a = f.acts + l.acts[0], *b = f.acts + l.acts[1];
    float c_root = f.H.c * sqrtf((float)(n > 0 ? n : 1)), un0 = d.v - f.H.fpu, un1 = -d.v - f.H.fpu;
    uint i, j;
    if (f.first == 2 && node == f.root) {
        uint pair = flow_pair(f);
        if (pair == NONE) return L_FULL;
        i = pair >> 16;
        j = pair & 0xffff;
    } else if (f.first >= 0 && node == f.root) {
        i = f.first == 0 ? f.first_turn : flow_reply(f, GROUP ? l.many : 1);
        j = f.first == 0 ? flow_reply(f, GROUP ? l.many : 1) : f.first_turn;
    } else {
        bool top = node == f.root;
        i = top && !f.dear[0].empty() ? flow_best_dear(a, d.len & 0xffff, f.dear[0], c_root, un0) : flow_best(a, d.len & 0xffff, d.hi[0], c_root, un0);
        j = top && !f.dear[1].empty() ? flow_best_dear(b, d.len >> 16, f.dear[1], c_root, un1) : flow_best(b, d.len >> 16, d.hi[1], c_root, un1);
        if (f.usual > 0.0f && n >= f.usual_from) {
            i = flow_usual(f, a, d.hi[0], i);
            j = flow_usual(f, b, d.hi[1], j);
        }
    }
    uint pair = i << 16 | j;
    a += i;
    b += j;
    FlowKid* k = flow_next(f, node, pair);
    if (k == NULL && !f.links.empty() && f.links[node] != 0 && flow_over(f, node, pair)) k = flow_next(f, node, pair);
    bool leads = k != NULL && ((k->acts[0] | k->acts[1]) & 0xffffff) != 0;
    while (GROUP && l.many > 1 && !(leads && std::min(a->n, b->n) >= f.H.heavy * l.many && len + 1 < f.H.depth)) {
        if (f.first >= 0 && node == f.root) {
            // (the others ask again)
            f.given[f.first == 0 ? j : i] -= l.many / 2;
            f.started -= l.many / 2;
        }
        flow_split(f, l);
    }
    uint many = GROUP ? l.many : 1;
    // (which of the two it is nobody can guess, so both are worked out)
    float qa = a->w / (float)a->n, qb = b->w / (float)b->n;
    float ga = alone ? 0.0f : (a->n > 0 ? qa : un0), gb = alone ? 0.0f : (b->n > 0 ? qb : un1);
    l.step[len] = {node, (uint)(a - f.acts), (uint)(b - f.acts), ga, gb};
    l.len = len + 1;
    d.n = n + many;
    flow_add(f, d.w, ga * (float)many);
    a->n += many;
    flow_add(f, a->w, ga * (float)many);
    b->n += many;
    flow_add(f, b->w, gb * (float)many);
    flow_exact(f, l.step[len], (double)ga * many, (double)gb * many);
    d.hi[0] = std::max(d.hi[0], i + 1);
    d.hi[1] = std::max(d.hi[1], j + 1);
    if (f.apart && (d.same & 3) == D_SHARED && (k == NULL || f.nodes[k->id - 1].same == 0 || (f.nodes[k->id - 1].same & 3) == D_LATER)) {
        float there = (float)(a->n - many) * (float)(b->n - many) / (float)(n > 0 ? n : 1);
        if ((float)f.owned > f.core * (float)(f.owned + f.lent) || there > f.little || (k != NULL && (f.nodes[k->id - 1].result != 0 || f.nodes[k->id - 1].same != 0))) return L_ABROAD;
        if (k == NULL || f.nodes[k->id - 1].place == NONE) {
            if (flow_full(f)) return L_FULL;
            if (k == NULL) {
                flow_new(f, node, pair);
                f.told.asked++;
            } else {
                flow_wake(f, node, pair, k->id - 1);
            }
            k = flow_next(f, node, pair);
        }
        f.nodes[k->id - 1].same = D_OWN;
        f.took.push_back({k->id - 1, f.nodes[k->id - 1].n});
    }
    if (k == NULL) {
        if (flow_full(f)) return L_FULL;
        uint to = flow_new(f, node, pair);
        f.told.asked++;
        f.nodes[to].place = slot + 1;
        return L_WAITS;
    }
    uint to = k->id - 1;
    if (!leads) {
        // no lists: its answer is not there, or the game ends there, or its value came first (`flow_settle`)
        GNode& t = f.nodes[to];
        if (t.q == N_AWAY) {
            if ((t.place | t.hi[0]) != 0) return L_FULL;
            t.place = slot + 1;
            return L_WAITS;
        }
        if (t.result == 0) {
            // (a position of the other half's, `flow_known`, gets its lists when a line wants to go on from there)
            if (t.place == NONE && !flow_full(f)) flow_wake(f, node, pair, to);
            return L_FULL;
        }
        t.q = N_SEEN;
        v = t.v;
        return L_DONE;
    }
    flow_enter(f, l, to, (k->acts[0] & 0xffffff) * LIST_STEP, (k->acts[1] & 0xffffff) * LIST_STEP);
    return L_ON;
}
PART static void flow_end(Flow& f, uint slot, int how, float v) {
    FlowLine& l = f.lines[slot];
    f.owned += how != L_ABROAD ? l.many : 0;
    if (how == L_DONE) {
        flow_count(f, l, v, 0);
        f.told.lines++;
        f.told.at_once++;
        if (l.len > f.told.deep) f.told.deep = l.len;
        f.tired = 0;
        f.room.push_back(slot);
        return;
    }
    if (how == L_ABROAD) {
        // (it counts for a few more where many went before: the other half is about to do lines there by the dozen, and every way down
        // costs this one time. The ones before it are in these counts, so without an end to it they would grow and grow)
        const FlowStep& e = l.step[l.len - 1];
        uint more = f.lent >= f.most_lent ? 0 : (uint)std::min(f.grain * (float)f.acts[e.x].n * (float)f.acts[e.y].n / (float)f.nodes[e.at].n, (float)std::min(f.most_lent - f.lent, 1000u));
        for (uint k = 0; k < l.len && more > 0; k++) {
            const FlowStep& s = l.step[k];
            f.nodes[s.at].n += more;
            flow_add(f, f.nodes[s.at].w, s.a * (float)more);
            f.acts[s.x].n += more;
            flow_add(f, f.acts[s.x].w, s.a * (float)more);
            f.acts[s.y].n += more;
            flow_add(f, f.acts[s.y].w, s.b * (float)more);
            flow_exact(f, s, (double)s.a * more, (double)s.b * more);
        }
        f.lent += l.many + more;
        for (uint k = 0; k < l.len; k++) f.abroad.push_back({l.step[k], l.many + more, NONE});
        const FlowStep& s = f.abroad.back().step;
        const GNode& d = f.nodes[s.at];
        f.abroad.back().pair = (s.x - d.acts[0]) << 16 | (s.y - d.acts[1]);
        f.tired = 0;
        f.room.push_back(slot);
        return;
    }
    if (how == L_FULL) {
        // (it keeps its visits until the next answers)
        f.told.stopped++;
        f.tired++;
        if (f.direct && l.start < f.starts.size()) {
            f.starts[l.start].got -= std::min(l.many, f.starts[l.start].got);
            f.starts[l.start].stops++;
        }
        f.ghosts.push_back(slot);
    } else {
        for (uint k = 0; k < l.len; k++) f.nodes[l.step[k].at].weave++;
        f.tired = 0;
        f.waiting++;
    }
}
// lines until `lines` have gone down or nothing can be done before the next answers. Returns how many went down
static int flow_walk(Flow& f, int lines) {
    int ended = 0;
    bool alone = f.H.walkers == 1 && f.H.most == 1;
    while (ended < lines) {
        while (f.walk.size() < f.H.walkers && flow_begin(f)) {}
        if (f.walk.empty()) break;
        for (size_t k = 0; k < f.walk.size();) {
            uint slot = f.walk[k];
            float v = 0.0f;
            int how = f.lines[slot].many > 1 ? flow_on<true>(f, slot, alone, v) : flow_on<false>(f, slot, alone, v);
            if (how == L_ON) {
                k++;
                continue;
            }
            f.walking -= f.lines[slot].many;
            flow_end(f, slot, how, v);
            ended++;
            // the next line takes its place, and goes on when the others have (where every line ends after one turn there
            // is no end of next lines)
            f.walk[k] = f.walk.back();
            f.walk.pop_back();
            if (f.walk.size() < f.H.walkers && flow_begin(f)) std::swap(f.walk[k++], f.walk.back());
        }
    }
    return ended;
}

// the lines that were stopped take their visits back
PART static void flow_unstop(Flow& f) {
    for (uint slot : f.ghosts) {
        FlowLine& l = f.lines[slot];
        for (uint k = 0; k < l.len; k++) {
            FlowStep& s = l.step[k];
            GNode& d = f.nodes[s.at];
            flow_as(f, s, 0.0f, 0.0f, (float)l.many);
            d.n -= l.many;
            f.acts[s.x].n -= l.many;
            f.acts[s.y].n -= l.many;
        }
        f.room.push_back(slot);
    }
    f.ghosts.clear();
    f.tired = 0;
    for (FlowStart& s : f.starts) s.stops = 0;
}
// the lines that were for the other half take their visits back. Until the next time they count for about `most` at most
static void flow_recall(Flow& f, uint most) {
    for (FlowAbroad& l : f.abroad) {
        flow_as(f, l.step, 0.0f, 0.0f, (float)l.many);
        f.nodes[l.step.at].n -= l.many;
        f.acts[l.step.x].n -= l.many;
        f.acts[l.step.y].n -= l.many;
    }
    f.abroad.clear();
    f.owned = f.lent = 0;
    f.most_lent = most;
    for (uint k = 0; k < f.shared.size(); k++) {
        // (not all of them have been begun, and one may be given back)
        if (f.shared[k] == NONE || f.nodes[f.shared[k]].same != (D_SHARED | k << 2)) continue;
        GNode& d = f.nodes[f.shared[k]];
        const double* e = f.exact.data() + (size_t)k * EXACT;
        d.w = (float)e[0];
        for (uint x = 0; x < 2; x++)
            for (uint i = 0; i < d.hi[x]; i++) f.acts[d.acts[x] + i].w = (float)e[1 + x * ROOT_ROOM + i];
    }
}
// The positions that are D_LEAVES and still have lines under way after them, one for each such line; no more than `most` are written. Returns how many
// there are.
static uint flow_busy(const Flow& f, uint* out, uint most) {
    std::vector<bool> idle(f.lines.size(), false);
    for (uint slot : f.room) idle[slot] = true;
    uint n = 0;
    for (size_t slot = 0; slot < f.lines.size(); slot++) {
        if (idle[slot]) continue;
        // (the first position on its way that is not shared; one that is still going down may stand there)
        const FlowLine& l = f.lines[slot];
        uint k = 0;
        while (k < l.len && (f.nodes[l.step[k].at].same & 3) == D_SHARED) k++;
        uint at = k < l.len ? l.step[k].at : l.node;
        if (f.nodes[at].same != D_LEAVES) continue;
        if (n < most) out[n] = at;
        n++;
    }
    return n;
}
// Whether a line that is under way came by position `node`, or stands there.
static bool flow_passes(const Flow& f, uint node) {
    std::vector<bool> idle(f.lines.size(), false);
    for (uint slot : f.room) idle[slot] = true;
    for (size_t slot = 0; slot < f.lines.size(); slot++) {
        if (idle[slot]) continue;
        const FlowLine& l = f.lines[slot];
        if (l.node == node) return true;
        for (uint k = 0; k < l.len; k++)
            if (l.step[k].at == node) return true;
    }
    return false;
}
// What the other half found at the position that `pair` leads to from `from` counts here too, on top of what is there: `n` lines with results `w`, its lists
// `a` and `b` of `len` turns with theirs. `link`: its place there + 1, if what comes after it is to follow when it is wanted, else 0. Returns its place, NONE:
// there is no room, or its answer is out, or it has its turns in another order here; then nothing has changed.
static uint flow_put(Flow& f, uint from, uint pair, const GPos& pos, float v, uint n, float w, uint len, const GAct* a, const GAct* b, uint link) {
    const GAct* l[2] = {a, b};
    FlowKid* k = flow_kid(f, from, pair, false);
    uint id;
    if (k != NULL && f.nodes[k->id - 1].place != NONE) {
        id = k->id - 1;
        GNode& d = f.nodes[id];
        // (it counts here already, but for what it got meanwhile)
        if (link != 0 && f.links[id] == link) {
            if (n <= d.n || d.len != len) return id;
            for (uint x = 0; x < 2; x++)
                for (uint i = 0; i < (len >> (16 * x) & 0xffff); i++) {
                    f.acts[d.acts[x] + i] = l[x][i];
                    if (l[x][i].n > 0) d.hi[x] = std::max(d.hi[x], i + 1);
                }
            d.n = n;
            d.w = w;
            return id;
        }
        // (the two halves' networks don't agree to the last digit, so turns with next to the same share may stand in another order there)
        if (d.q != N_SEEN || d.result != 0 || d.len != len) return NONE;
        for (uint x = 0; x < 2; x++)
            for (uint i = 0; i < (len >> (16 * x) & 0xffff); i++)
                if (f.acts[d.acts[x] + i].code != l[x][i].code) return NONE;
        for (uint x = 0; x < 2; x++)
            for (uint i = 0; i < (len >> (16 * x) & 0xffff); i++) {
                GAct& t = f.acts[d.acts[x] + i];
                t.n += l[x][i].n;
                t.w += l[x][i].w;
                if (t.n > 0) d.hi[x] = std::max(d.hi[x], i + 1);
            }
    } else {
        uint room[2], at = f.tops[PARTS];
        for (uint x = 0; x < 2; x++) room[x] = ((len >> (16 * x) & 0xffff) + LIST_STEP - 1) / LIST_STEP * LIST_STEP;
        if (f.H.join != 0 || flow_full(f) || at + room[0] + room[1] > PARTS * f.part + f.H.own) return NONE;
        id = f.n_nodes++;
        f.settled++;
        GNode& d = f.nodes[id];
        memset((void*)&d, 0, sizeof d);
        d.parent = from;
        d.pair = pair;
        d.v = v;
        d.len = len;
        d.q = N_SEEN;
        for (uint x = 0; x < 2; x++) {
            d.acts[x] = at;
            at += room[x];
            for (uint i = 0; i < (len >> (16 * x) & 0xffff); i++) {
                f.acts[d.acts[x] + i] = l[x][i];
                if (l[x][i].n > 0) d.hi[x] = i + 1;
            }
        }
        f.tops[PARTS] = at;
        k = flow_kid(f, from, pair, true);
        *k = {from | f.round << NODE_BITS, id + 1, {(pair >> 16) << 24 | d.acts[0] / LIST_STEP, (pair & 0xffff) << 24 | d.acts[1] / LIST_STEP}};
        d.spare = (uint)(k - f.table);
        f.pos[id] = pos;
    }
    GNode& d = f.nodes[id];
    d.n += n;
    d.w += w;
    if (!f.links.empty()) f.links[id] = link;
    return id;
}
// The same for a position where no line went on from: the other half knows what it is worth, `v`, or how the game ended there, and has counted that.
static bool flow_known(Flow& f, uint from, uint pair, float v, uint result) {
    if (flow_kid(f, from, pair, false) != NULL) return true;
    if (f.H.join != 0 || flow_full(f)) return false;
    uint id = f.n_nodes++;
    f.settled++;
    GNode& d = f.nodes[id];
    memset((void*)&d, 0, sizeof d);
    d.parent = from;
    d.pair = pair;
    d.v = v;
    d.result = result;
    d.q = N_SEEN;
    d.place = result == 0 ? NONE : 0;
    if (!f.links.empty()) f.links[id] = 0;
    FlowKid* k = flow_kid(f, from, pair, true);
    *k = {from | f.round << NODE_BITS, id + 1, {(pair >> 16) << 24, (pair & 0xffff) << 24}};
    d.spare = (uint)(k - f.table);
    return true;
}
// position `id` is shared as the `k`th from now on, with the results that stand there
static void flow_share(Flow& f, uint k, uint id) {
    GNode& d = f.nodes[id];
    d.same = D_SHARED | k << 2;
    if (f.shared.size() <= k) {
        f.shared.resize(k + 1, NONE);
        f.exact.resize((size_t)(k + 1) * EXACT);
    }
    f.shared[k] = id;
    double* e = f.exact.data() + (size_t)k * EXACT;
    e[0] = d.w;
    for (uint x = 0; x < 2; x++)
        for (uint i = 0; i < (d.len >> (16 * x) & 0xffff); i++) e[1 + x * ROOT_ROOM + i] = f.acts[d.acts[x] + i].w;
}
// position `id` is the root from now on: its lists go where they have room to grow
static void flow_root(Flow& f, uint id) {
    GNode& d = f.nodes[id];
    f.root = id;
    d.q = N_SEEN;
    for (uint x = 0; x < 2; x++) {
        uint len = d.len >> (16 * x) & 0xffff;
        if (d.acts[x] != ROOT_LIST(x)) memmove((void*)(f.acts + ROOT_LIST(x)), (const void*)(f.acts + d.acts[x]), len * sizeof(GAct));
        d.acts[x] = ROOT_LIST(x);
    }
}
// how many lines a position must have for no more than `most` positions to have as many; `with`: how many have 0, 1, .. lines
// (the last place: that many or more)
static uint flow_least(const std::vector<uint>& with, uint most) {
    size_t sum = 0;
    uint n = (uint)with.size();
    while (n > 0 && (sum += with[n - 1]) <= most) n--;
    return n;
}
// With `join`: what stays of the tree in `flow_keep` has `to` other than NONE. A place that only says where the same position
// is stays when both that one and the position before it do. A position whose own way is gone takes over another way's.
static void flow_reach(Flow& f, int x, uint turn, uint most) {
    uint n = f.n_nodes, root = f.root;
    std::vector<uint>&to = f.to, &ways = f.ways, &order = f.order;
    std::vector<FlowWay>& w = f.way;
    // Turn by turn from the root on: a position is as many turns from the start as any way to it says. (What is read again and
    // again stands close together.)
    std::vector<uint> with(1 << 12), start(2, 0);
    uint many = (uint)with.size() - 1;
    for (uint i = 0; i < n; i++) {
        const GNode& d = f.nodes[i];
        bool leads = i != root && d.parent != NONE && (d.parent != root || x < 0 || (x == 0 ? d.pair >> 16 : d.pair & 0xffff) == turn);
        w[i] = {leads ? d.parent : NONE, d.q == N_SAME ? d.same : i, std::min(d.n, many)};
        size_t level = f.levels[i];
        if (level + 2 > start.size()) start.resize(level + 2, 0);
        start[level + 1]++;
    }
    for (size_t k = 1; k < start.size(); k++) start[k] += start[k - 1];
    for (uint i = 0; i < n; i++) order[start[f.levels[i]]++] = i;
    uint least = 0;
    for (int again = 0; again < 2; again++) {
        std::fill(to.begin(), to.begin() + n, NONE);
        to[root] = 0;
        with[w[root].lines]++;
        for (uint k = 0; k < n; k++) {
            uint i = order[k], t = w[i].at;
            if (w[i].from == NONE || to[w[i].from] == NONE || w[t].lines < least) continue;
            bool first = to[t] == NONE;
            to[i] = to[t] = 0;
            if (first || t == i) ways[t] = i;
            if (first) with[w[t].lines]++;
        }
        if (again == 0 && (least = flow_least(with, most)) == 0) break;
    }
    size_t stay = 0, same = 0;
    std::fill(with.begin(), with.end(), 0);
    for (uint i = 0; i < n; i++) {
        if (to[i] == NONE || i == root || w[i].at != i) continue;
        stay++;
        if (ways[i] != i) {
            GNode& d = f.nodes[i];
            d.parent = f.nodes[ways[i]].parent;
            d.pair = f.nodes[ways[i]].pair;
            to[ways[i]] = NONE;
        }
    }
    for (uint i = 0; i < n; i++) {
        if (to[i] == NONE || w[i].at == i) continue;
        with[w[w[i].from].lines]++;
        same++;
    }
    // (no more of the places that only point than half as many as positions may stay: the ones where most lines come by)
    size_t room = std::max(most / 2, 16u);
    uint by = same > room ? flow_least(with, (uint)room) : 0;
    if (by > 0)
        for (uint i = 0; i < n; i++)
            if (to[i] != NONE && w[i].at != i && w[w[i].from].lines < by) to[i] = NONE;
}
// The tree cut down to what lies under the root (with x >= 0: under turn `turn` of fighter `x` there), or of that the `most`
// positions that the most lines went on from, and moved together at the front of the store. The turns that lead to a position
// that goes keep its lines and results; the next line that comes there asks for it again. Only when nothing is out, no line
// waits and none is on its way. What stays is counted first, which changes nothing: when that is not done `seconds` after it began
// (the core was taken away, say) the tree is left as it was. KEEP_AMISS: the lists do not lie as they should, and nothing was moved.
enum { KEEP_DONE, KEEP_AMISS, KEEP_LATE };
static int flow_keep(Flow& f, int x, uint turn, uint most, double seconds) {
    auto begun = std::chrono::steady_clock::now();
    // (a position comes after the one it was made from, but not after all that lead to it with `join`)
    bool joined = f.H.join != 0;
    uint n = f.n_nodes, m = 0, root = f.root, from = joined ? 0 : root;
    std::vector<uint>& to = f.to;
    if (to.size() <= n) to.resize((size_t)f.H.max_nodes + 1);
    if (joined) {
        flow_reach(f, x, turn, most);
    } else {
        // How many lines each has that lies under the root. (One in four or five does, in no order that the core could guess,
        // so there is nothing to guess here: all are counted, the others where nobody looks.)
        std::vector<uint> with(1 << 12);
        uint many = (uint)with.size() - 1, sums[4][(1 << 12) + 1] = {};
        std::fill(to.begin(), to.begin() + from, NONE);
        to[n] = NONE;
        to[root] = std::min(f.nodes[root].n, many);
        with[to[root]]++;
        bool all = x < 0;
        uint by = x == 0 ? 16 : 0;
        for (uint i = from + 1; i < n; i++) {
            const GNode& d = f.nodes[i];
            uint c = std::min(d.n, many), up = to[std::min(d.parent, n)];
            bool under = (up != NONE) & ((d.parent != root) | all | ((d.pair >> by & 0xffff) == turn));
            to[i] = under ? c : NONE;
            sums[i & 3][under ? c : many + 1]++;
        }
        for (uint c = 0; c <= many; c++) with[c] += sums[0][c] + sums[1][c] + sums[2][c] + sums[3][c];
        // (a position has at least as many as the ones after it, so the way to one that stays, stays)
        uint least = flow_least(with, most);
        for (uint i = from; i < n; i++)
            if (i != root && to[i] != NONE && to[i] < least) to[i] = NONE;
    }
    std::vector<uint>& stay = f.stay;
    if (stay.size() <= n - from) stay.resize((size_t)f.H.max_nodes + 1);
    for (uint i = from; i < n; i++) {
        bool on = to[i] != NONE;
        stay[m] = i;
        to[i] = on ? m : NONE;
        m += on;
    }
    auto room = [](const GNode& d, uint x) { return ((d.len >> (16 * x) & 0xffff) + LIST_STEP - 1) / LIST_STEP * LIST_STEP; };
    // are the batches' lists one behind the other in their parts? and how much is there of each batch
    f.cuts.push_back(n);
    std::array<uint, ALL_PARTS> at;
    for (uint p = 0; p < ALL_PARTS; p++) at[p] = flow_part(f, p);
    std::array<uint, ALL_PARTS> past = at;
    f.pasts.clear();
    f.helds.clear();
    uint s = 0;
    for (size_t c = 0; c + 1 < f.cuts.size(); c++) {
        std::array<uint, ALL_PARTS> next = past, held;
        held.fill(0);
        for (; s < m && stay[s] < f.cuts[c + 1]; s++) {
            if (s + 12 < m) fetch(f.nodes + stay[s + 12]);
            const GNode& d = f.nodes[stay[s]];
            if (stay[s] == root) continue;  // (its lists have their own place)
            bool amiss = to[d.parent] == NONE;
            for (uint x = 0; x < 2; x++) {
                uint len = d.len >> (16 * x) & 0xffff, p = d.acts[x] / f.part;
                if (len == 0 && !amiss) continue;
                if (amiss || d.acts[x] < past[p]) {
                    f.cuts.pop_back();
                    return KEEP_AMISS;
                }
                next[p] = std::max(next[p], d.acts[x] + len);
                held[p] += room(d, x);
            }
        }
        f.pasts.push_back(past);
        f.helds.push_back(held);
        past = next;
    }
    if (std::chrono::duration<double>(std::chrono::steady_clock::now() - begun).count() > seconds) {
        f.cuts.pop_back();
        return KEEP_LATE;
    }
    s = 0;
    for (size_t c = 0; c + 1 < f.cuts.size(); c++) {
        const std::array<uint, ALL_PARTS>& held = f.helds[c];
        // Straight to their new place, unless that reaches into where this batch's own lie now.
        GAct* out[ALL_PARTS];
        std::array<uint, ALL_PARTS> start = at;
        uint aside = 0;
        for (uint p = 0; p < ALL_PARTS; p++)
            if (at[p] + held[p] > f.pasts[c][p]) aside += held[p];
        if (f.hold.size() < aside) f.hold.resize(2 * aside);
        aside = 0;
        for (uint p = 0; p < ALL_PARTS; p++) {
            bool straight = at[p] + held[p] <= f.pasts[c][p];
            out[p] = straight ? f.acts + at[p] : f.hold.data() + aside;
            if (!straight) aside += held[p];
        }
        for (; s < m && stay[s] < f.cuts[c + 1]; s++) {
            // (often only one position in five stays, so the next ones lie far apart)
            if (s + 32 < m) read_soon(f.nodes + stay[s + 32]);
            if (s + 16 < m) {
                uint i = stay[s + 16];
                const GNode& t = f.nodes[i];
                read_soon(f.pos + i);
                read_soon((const char*)(f.pos + i + 1) - 1);
                if (joined) read_soon(f.names.data() + i);
                for (uint x = 0; x < 2; x++)
                    for (uint k = 0; k < room(t, x); k += LIST_STEP) read_soon(f.acts + t.acts[x] + k);
            }
            uint i = stay[s];
            GNode d = f.nodes[i];
            if (i != root) {
                d.parent = to[d.parent];
                if (d.q == N_SAME) d.same = to[d.same];
                for (uint x = 0; x < 2; x++) {
                    uint r = room(d, x), p = d.acts[x] / f.part;
                    if (r == 0) continue;
                    const GAct* a = f.acts + d.acts[x];
                    GAct* b = out[p] + (at[p] - start[p]);
                    for (uint k = 0; k < r; k += LIST_STEP) memcpy((void*)(b + k), (const void*)(a + k), LIST_STEP * sizeof(GAct));
                    d.acts[x] = at[p];
                    at[p] += r;
                }
            } else {
                d.parent = NONE;
            }
            f.nodes[s] = d;
            if (!f.links.empty()) f.links[s] = f.links[i];
            if (joined) {
                f.names[s] = f.names[i];
                f.levels[s] = f.levels[i];
            }
            if (d.q != N_SAME) f.pos[s] = f.pos[i];
        }
        for (uint p = 0; p < ALL_PARTS; p++)
            if (held[p] > 0 && out[p] != f.acts + start[p]) memcpy((void*)(f.acts + start[p]), (const void*)out[p], held[p] * sizeof(GAct));
    }
    // what is still wanted
    size_t k = 0;
    for (GAsk a : f.asks) {
        if (a.id < from || to[a.id] == NONE) continue;
        a.id = to[a.id];
        a.from = to[a.from];
        f.asks[k++] = a;
    }
    f.asks.resize(k);
    k = 0;
    for (auto p : f.kids) {
        if (p.first < from || to[p.first] == NONE) continue;
        f.kids[k++] = {to[p.first], p.second};
    }
    f.kids.resize(k);
    f.n_nodes = m;
    f.root = root = to[root];
    for (uint p = 0; p < ALL_PARTS; p++) f.tops[p] = at[p];
    f.settled = m - (uint)f.asks.size();
    f.cuts.clear();
    for (uint i = 0; i < f.settled; i += 1024) f.cuts.push_back(i);
    // the table of children, and the one of names
    flow_forget(f);
    for (uint i = 0; i < m; i++) {
        if (i + 16 < m) {
            fetch(flow_home(f, f.nodes[i + 16].parent));
            if (joined) fetch(f.places.data() + (f.names[i + 16].a & (f.places.size() - 1)));
        }
        if (i == root) continue;
        GNode& d = f.nodes[i];
        uint at = d.q == N_SAME ? d.same : i;
        const GNode& e = f.nodes[at];
        FlowKid* t = flow_kid(f, d.parent, d.pair, true);
        *t = {d.parent | f.round << NODE_BITS, at + 1, {(d.pair >> 16) << 24, (d.pair & 0xffff) << 24}};
        if (e.len != 0) {
            t->acts[0] |= e.acts[0] / LIST_STEP;
            t->acts[1] |= e.acts[1] / LIST_STEP;
            if (joined && at == i) flow_same(f, f.names[i], i);
        }
        d.spare = (uint)(t - f.table);
    }
    return KEEP_DONE;
}

// the line that waited for position `id` has its result
PART static void flow_result(Flow& f, uint id, float v) {
    uint slot = f.nodes[id].place - 1;
    FlowLine& l = f.lines[slot];
    f.nodes[id].place = 0;
    flow_count(f, l, v, 1);
    f.told.lines++;
    if (l.len > f.told.deep) f.told.deep = l.len;
    f.waiting--;
    f.room.push_back(slot);
}
// the answer for `id` says that it is the same position as `same`: the turns lead there from now on
static void flow_joined(Flow& f, uint id, uint same) {
    GNode &d = f.nodes[id], &t = f.nodes[same];
    FlowKid& k = f.table[d.spare];
    k.id = same + 1;
    k.acts[0] |= t.acts[0] / LIST_STEP;
    k.acts[1] |= t.acts[1] / LIST_STEP;
    d.acts[0] = d.acts[1] = d.len = 0;
    d.q = N_SAME;
    d.same = same;
    t.same = 1;
    f.told.joined++;
    if (d.place == 0) return;
    if (t.q == N_READY) {
        t.q = N_SEEN;
        if (f.H.kids > 0) f.kids.push_back({same, 0});
    }
    flow_result(f, id, (t.w + t.v) / (float)(t.n + 1));
}
// The answers of a batch: `asks` as they were handed over. They may come in two parts, first A_VALUES, how the game stands and what the
// network makes of it, which is all that the waiting lines need, then A_LISTS, the lists of turns. Between the two no line goes on from there.
enum { A_VALUES = 1, A_LISTS = 2 };
static void flow_settle(Flow& f, const GAsk* asks, const GGot* got, uint n, uint what) {
    bool values = (what & A_VALUES) != 0, lists = (what & A_LISTS) != 0;
    flow_unstop(f);
    if (n > 0 && lists) {
        while (!f.cuts.empty() && f.cuts.back() >= asks[0].id) f.cuts.pop_back();
        f.cuts.push_back(asks[0].id);
    }
    if (lists) f.settled += n;
    for (uint i = 0; i < n; i++) {
        // (which lines end here and where they went is known: their memory is asked for a few answers ahead)
        if (i + 12 < n) {
            fetch(f.nodes + asks[i + 12].id);
            fetch(got + i + 12);
        }
        if (i + 8 < n) {
            const GNode& t = f.nodes[asks[i + 8].id];
            if (t.parent != NONE) fetch(f.table + t.spare);
            if (values && t.place != 0) {
                fetch_line(f.lines.data() + t.place - 1);
                fetch_line((const char*)(f.lines.data() + t.place - 1) + 128);
            }
            // its lists and the place of its children: the next line that comes here goes there
            if (f.H.kids > 0 && lists) {
                fetch(f.acts + got[i + 8].acts[0]);
                fetch(f.acts + got[i + 8].acts[1]);
                fetch_line(flow_home(f, asks[i + 8].id));
            }
        }
        if (f.H.join != 0) {
            // (where the position's name is or will be, then the position that is there already)
            size_t most = f.places.size() - 1;
            if (i + 7 < n) fetch(f.places.data() + (got[i + 7].name.a & most));
            if (i + 3 < n) {
                const FlowName& t = f.places[got[i + 3].name.a & most];
                if (t.round == f.names_round && t.name.b == got[i + 3].name.b) fetch(f.nodes + t.id);
            }
        }
        if (i + 5 < n && f.nodes[asks[i + 5].id].place != 0) {
            const FlowLine& t = f.lines[f.nodes[asks[i + 5].id].place - 1];
            for (uint k = 1; k < t.len; k++) fetch(f.nodes + t.step[k].at);
        }
        if (i + 2 < n && f.nodes[asks[i + 2].id].place != 0) {
            const FlowLine& t = f.lines[f.nodes[asks[i + 2].id].place - 1];
            for (uint k = 1; k < t.len; k++) {
                fetch(f.acts + t.step[k].x);
                fetch(f.acts + t.step[k].y);
            }
        }
        uint id = asks[i].id;
        GNode& d = f.nodes[id];
        const GGot& g = got[i];
        if (values) {
            if (g.result & 256) f.told.bad++;
            d.result = g.result & 255;
            d.v = d.result != 0 ? outcome_of(d.result) : g.v;
        }
        if (d.result == 0 && lists) {
            d.acts[0] = g.acts[0];
            d.acts[1] = g.acts[1];
            d.len = g.len[0] | g.len[1] << 16;
            for (uint x = 0; x < 2; x++) {
                uint p = std::min(g.acts[x] / f.part, (uint)PARTS - 1);
                f.tops[p] = std::max(f.tops[p], g.acts[x] + g.len[x]);
            }
            uint same = id;
            if (f.H.join != 0 && d.parent != NONE) {
                f.names[id] = g.name;
                same = flow_same(f, g.name, id);
            }
            if (same != id) {
                flow_joined(f, id, same);
                continue;
            }
            if (d.parent != NONE) {
                f.table[d.spare].acts[0] |= g.acts[0] / LIST_STEP;
                f.table[d.spare].acts[1] |= g.acts[1] / LIST_STEP;
            }
        }
        // (what is known of old has been counted: no line ends there for that again)
        if (values) d.q = d.hi[0] != 0 ? N_SEEN : N_READY;
        if (values) d.hi[0] = 0;
        if (id == f.root) {
            if (lists) flow_root(f, id);
            continue;
        }
        if (values && d.place != 0) {
            d.q = N_SEEN;
            flow_result(f, id, d.v);
        }
        if (d.q == N_SEEN && d.result == 0 && lists && f.H.kids > 0) f.kids.push_back({id, 0});
    }
}

// Whether a line will come to position `d` again, so that what comes after it is worth working out ahead: the lines that the
// one before it will still get, times the parts of its lines so far that took each of the two turns, are `least` or more.
static inline bool flow_wanted(const Flow& f, const GNode& d) {
    if (f.least <= 0.0f || d.parent == NONE) return true;
    const GNode& u = f.nodes[d.parent];
    float a = (float)f.acts[u.acts[0] + (d.pair >> 16)].n, b = (float)f.acts[u.acts[1] + (d.pair & 0xffff)].n;
    return a * b / (float)(u.n > 0 ? u.n : 1) * f.left >= f.least;
}
// the next batch, at most `most`: what lines wait for, then what they will likely want next. Returns how many
static uint flow_batch(Flow& f, GAsk* out, uint most) {
    static const uint order[6] = {0, 1, 1u << 16, 1u << 16 | 1, 2, 2u << 16};
    for (auto& k : f.kids) {
        const GNode& d = f.nodes[k.first];
        if (!flow_wanted(f, d)) continue;
        for (uint r = 0; r < f.H.kids && r < 6 && f.asks.size() < most && !flow_full(f); r++) {
            uint pair = order[r];
            if ((pair >> 16) >= (d.len & 0xffff) || (pair & 0xffff) >= (d.len >> 16) || flow_kid(f, k.first, pair, false) != NULL) continue;
            flow_new(f, k.first, pair);
            f.told.ahead++;
        }
    }
    f.kids.clear();
    uint n = (uint)f.asks.size() < most ? (uint)f.asks.size() : most;
    for (uint i = 0; i < n; i++) out[i] = f.asks[i];
    f.asks.erase(f.asks.begin(), f.asks.begin() + n);
    return n;
}
#endif
