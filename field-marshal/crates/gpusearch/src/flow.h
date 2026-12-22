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
    uint together;        // lines that start at once and go down level by level, those at one position together; 0: `walkers`, by turns
    uint again;           // how often a line that was stopped goes on from there when answers have come, before it is given up
    uint join;            // 1: all ways to a position share it; 2: and hear of the lines that came by the others
    uint max_nodes, max_acts;
    float grow;           // at a position with n lines the shares weigh c + grow * ln(1 + n / 500)
    float even;           // the part of the shares that all turns of a list get alike (the chip's part uses it)
    uint known;           // boards whose numbers from the network the chip keeps, a power of two; 0: none (`net.metal`)
};
struct FlowStep {
    uint at, pair;
    float a, b;           // what the line counts as here now, for fighter 0's turn (and the position) and for fighter 1's
};
struct FlowLine {
    uint len, stopped, node, acts[2], again, held, spare;   // held: goes on with its last pair of turns, not with a new one
    FlowStep step[80];
};
struct FlowTold {
    uint lines, at_once, walks, stopped, asked, ahead, deep, bad, again, levels, joined;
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
struct Flow {
    FlowHow H;
    GNode* nodes;
    GPos* pos;
    GAct* acts;
    FlowKid* table;
    uint buckets, n_nodes, waiting, tired, walking;
    uint settled;                               // positions whose answers came
    uint part, tops[PARTS];                     // the length of a part of the store of lists; where the last list in each ends
    uint root, round;
    uint goal;                                  // no more lines than this, counted as `FlowTold::lines`
    int first;                                  // the fighter whose first turn is given (`flow_ponder`), -1 none
    uint first_turn, started;                   // that turn; lines begun with it
    float left, least;                          // lines still to come for each through the root so far; and see `flow_wanted`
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
    std::vector<std::array<uint, PARTS>> pasts; // (and there: before where in each part no list of each batch lies)
    std::vector<std::array<uint, PARTS>> helds; // (and how much each batch's lists take in each part)
    std::vector<GAct> hold;
    std::vector<FlowLine> lines;
    std::vector<uint> room, ghosts;             // lines not in use; lines stopped
    std::vector<uint> back;                     // lines stopped before the last answers came: they go on before any new one
    size_t backs;                               // how many of `back` have
    std::vector<uint> walk;                     // the lines on their way down
    std::vector<GAsk> asks;                     // wanted, not handed over yet
    std::vector<std::pair<uint, uint>> kids;    // to be asked for when there is room: position, pair
    FlowTold told;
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

// what the shares weigh at a position with n lines
static inline float flow_weight(const Flow& f, uint n) {
    return (f.H.grow > 0.0f ? f.H.c + f.H.grow * logf(1.0f + (float)n / 500.0f) : f.H.c) * sqrtf((float)(n > 0 ? n : 1));
}
// the best turn of a list. Turns stand by their share, so no untried one but the first can win: that is at `hi` at the latest
PART static inline uint flow_best(const GAct* a, uint len, uint hi, float c_root, float unseen) {
    uint most = hi < len ? hi + 1 : len;
#ifdef __ARM_NEON
    float32x4_t top = vdupq_n_f32(-1e30f), cr = vdupq_n_f32(c_root), un = vdupq_n_f32(unseen), one = vdupq_n_f32(1.0f), zero = vdupq_n_f32(0.0f);
    uint32x4_t at = vdupq_n_u32(0), i = {0, 1, 2, 3}, four = vdupq_n_u32(4), last = vdupq_n_u32(most);
    for (uint k = 0; k < most; k += 4) {
        // (a list has room for a multiple of eight turns, so the last four may be read whole)
        float32x4x4_t v = vld4q_f32((const float*)(a + k));
        float32x4_t n = vcvtq_f32_u32(vreinterpretq_u32_f32(v.val[2]));
        float32x4_t q = vbslq_f32(vcgtq_f32(n, zero), vdivq_f32(v.val[3], n), un);
        float32x4_t u = vaddq_f32(q, vdivq_f32(vmulq_f32(cr, v.val[1]), vaddq_f32(one, n)));
        uint32x4_t up = vandq_u32(vcgtq_f32(u, top), vcltq_u32(i, last));
        top = vbslq_f32(up, u, top);
        at = vbslq_u32(up, i, at);
        i = vaddq_u32(i, four);
    }
    float t = vmaxvq_f32(top);
    return vminvq_u32(vorrq_u32(at, vmvnq_u32(vceqq_f32(top, vdupq_n_f32(t)))));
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
static inline FlowKid* flow_home(const Flow& f, uint node) { return f.table + (size_t)(mix(node + 1) & (f.buckets - 1)) * BUCKET; }
static inline bool flow_free(const Flow& f, const FlowKid& k) { return k.from >> NODE_BITS != f.round; }
static inline bool flow_is(const Flow& f, const FlowKid& k, uint node, uint pair) { return k.from == (node | f.round << NODE_BITS) && (k.acts[0] >> 24) == pair >> 16 && (k.acts[1] >> 24) == (pair & 0xffff); }
// where the child stands in a bucket, BUCKET when it does not: all eight places at once, with no jump on where it is
static inline uint flow_look(const Flow& f, const FlowKid* b, uint node, uint pair) {
#ifdef __ARM_NEON
    uint32x4_t from = vdupq_n_u32(node | f.round << NODE_BITS), i = vdupq_n_u32(pair >> 16), j = vdupq_n_u32(pair & 0xffff);
    uint32x4x4_t v = vld4q_u32((const uint32_t*)b), w = vld4q_u32((const uint32_t*)(b + 4));
    uint32x4_t x = vandq_u32(vceqq_u32(v.val[0], from), vandq_u32(vceqq_u32(vshrq_n_u32(v.val[2], 24), i), vceqq_u32(vshrq_n_u32(v.val[3], 24), j)));
    uint32x4_t y = vandq_u32(vceqq_u32(w.val[0], from), vandq_u32(vceqq_u32(vshrq_n_u32(w.val[2], 24), i), vceqq_u32(vshrq_n_u32(w.val[3], 24), j)));
    uint64_t at = vget_lane_u64(vreinterpret_u64_u8(vmovn_u16(vcombine_u16(vmovn_u32(x), vmovn_u32(y)))), 0);
    return at ? (uint)__builtin_ctzll(at) / 8 : BUCKET;
#else
    for (uint k = 0; k < BUCKET; k++)
        if (flow_is(f, b[k], node, pair)) return k;
    return BUCKET;
#endif
}
// the child's place in the table, NULL: none, and `room` is the place for it
PART static inline FlowKid* flow_next(const Flow& f, uint node, uint pair, FlowKid*& room) {
    FlowKid* b = flow_home(f, node);
    for (uint h = key_of(node, pair);; h++) {
        uint k = flow_look(f, b, node, pair);
        if (k < BUCKET) return b + k;
        if (flow_free(f, b[BUCKET - 1])) {  // (a bucket fills from the front)
            for (k = BUCKET - 1; k > 0 && flow_free(f, b[k - 1]);) k--;
            room = b + k;
            return NULL;
        }
        b = f.table + (size_t)(h & (f.buckets - 1)) * BUCKET;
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
// `k`: the place in the table that `flow_next` found for it
PART static uint flow_new(Flow& f, uint from, uint pair, FlowKid* k) {
    uint id = f.n_nodes++;
    GNode& d = f.nodes[id];
    memset((void*)&d, 0, sizeof d);
    d.parent = from;
    d.pair = pair;
    if (f.H.join != 0) f.levels[id] = from != NONE ? f.levels[from] + 1 : 0;
    if (from != NONE) {
        *k = {from | f.round << NODE_BITS, id + 1, {(pair >> 16) << 24, (pair & 0xffff) << 24}};
        d.spare = (uint)(k - f.table);
        f.asks.push_back({id, from, {f.acts[f.nodes[from].acts[0] + (pair >> 16)].code, f.acts[f.nodes[from].acts[1] + (pair & 0xffff)].code}});
    } else {
        f.asks.push_back({id, NONE, {0, 0}});
    }
    return id;
}
// the line counts as (a, b) at step `s` from now on
static inline void flow_as(Flow& f, FlowStep& s, float a, float b) {
    GNode& d = f.nodes[s.at];
    GAct &x = f.acts[d.acts[0] + (s.pair >> 16)], &y = f.acts[d.acts[1] + (s.pair & 0xffff)];
    d.w += a - s.a;
    x.w += a - s.a;
    y.w += b - s.b;
    s.a = a;
    s.b = b;
}
// the line's result is `v`: every position on its way counts it. With `join` 2 a position that several ways lead to hands on
// the average of all its lines instead of this one's result, so that the ones before it hear of the lines that came by others.
PART static inline void flow_count(Flow& f, FlowLine& l, float v) {
    for (uint k = l.len; k-- > 0;) {
        flow_as(f, l.step[k], v, -v);
        const GNode& d = f.nodes[l.step[k].at];
        if (d.same != 0 && f.H.join > 1) v = (d.w + d.v) / (float)(d.n + 1);
    }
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
// a line from the top, when one may start
PART static bool flow_begin(Flow& f) {
    if (f.waiting + f.walking >= f.H.most || f.told.lines + f.waiting + f.walking >= f.goal) return false;
    if (f.backs < f.back.size()) {
        uint slot = f.back[f.backs++];
        FlowLine& l = f.lines[slot];
        fetch(f.nodes + l.node);
        fetch_line(flow_home(f, l.node));
        l.held = l.node == l.step[l.len - 1].at;
        l.again++;
        f.walk.push_back(slot);
        f.walking++;
        f.told.again++;
        return true;
    }
    if (f.tired >= 256 || f.room.empty()) return false;
    uint slot = f.room.back();
    f.room.pop_back();
    FlowLine& l = f.lines[slot];
    l.len = 0;
    l.stopped = l.again = l.held = 0;
    flow_enter(f, l, f.root, f.nodes[f.root].acts[0], f.nodes[f.root].acts[1]);
    f.walk.push_back(slot);
    f.walking++;
    f.told.walks++;
    return true;
}
enum { L_ON, L_DONE, L_WAITS, L_FULL };
// the other fighter's turn for the next line that begins with the given one: the one furthest behind its share
static uint flow_reply(Flow& f) {
    double best = -1e300;
    uint at = 0;
    f.started++;
    for (uint i = 0; i < f.odds.size(); i++) {
        double behind = f.odds[i] * (double)f.started - (double)f.given[i];
        if (f.odds[i] > 0.0 && behind > best) {
            best = behind;
            at = i;
        }
    }
    f.given[at]++;
    return at;
}
// from the position `node` by the pair of turns that the line has taken there
static inline int flow_follow(Flow& f, uint slot, uint node, uint pair, float& v) {
    FlowLine& l = f.lines[slot];
    FlowKid *room = NULL, *k = flow_next(f, node, pair, room);
    if (k == NULL) {
        if (flow_full(f)) return L_FULL;
        uint to = flow_new(f, node, pair, room);
        f.told.asked++;
        f.nodes[to].place = slot + 1;
        return L_WAITS;
    }
    uint to = k->id - 1;
    if ((k->acts[0] & 0xffffff) == 0 && (k->acts[1] & 0xffffff) == 0) {
        // no lists: its answer is not there, or the game ends there
        GNode& t = f.nodes[to];
        if (t.q == N_AWAY) {
            if (t.place != 0) return L_FULL;
            t.place = slot + 1;
            return L_WAITS;
        }
        t.q = N_SEEN;
        v = t.v;
        return L_DONE;
    }
    flow_enter(f, l, to, (k->acts[0] & 0xffffff) * LIST_STEP, (k->acts[1] & 0xffffff) * LIST_STEP);
    return L_ON;
}
// one position on; `v`: the result when the line is done
PART static inline int flow_on(Flow& f, uint slot, float& v) {
    FlowLine& l = f.lines[slot];
    uint node = l.node;
    GNode& d = f.nodes[node];
    uint n = d.n;
    if (node != f.root && d.weave >= 1 + (uint)std::ceil(f.H.cap * (float)(n - d.weave))) return L_FULL;
    GAct *a = f.acts + l.acts[0], *b = f.acts + l.acts[1];
    float c_root = flow_weight(f, n), un0 = d.v - f.H.fpu, un1 = -d.v - f.H.fpu;
    uint i, j;
    if (f.first >= 0 && node == f.root) {
        i = f.first == 0 ? f.first_turn : flow_reply(f);
        j = f.first == 0 ? flow_reply(f) : f.first_turn;
    } else {
        i = flow_best(a, d.len & 0xffff, d.hi[0], c_root, un0);
        j = flow_best(b, d.len >> 16, d.hi[1], c_root, un1);
    }
    uint pair = i << 16 | j;
    a += i;
    b += j;
    // (a line by itself is seen by nobody before it ends, and without the averages the sums stay exact)
    bool alone = f.H.walkers == 1 && f.H.most == 1;
    float ga = alone ? 0.0f : (a->n > 0 ? a->w / (float)a->n : un0), gb = alone ? 0.0f : (b->n > 0 ? b->w / (float)b->n : un1);
    l.step[l.len++] = {node, pair, ga, gb};
    d.n++;
    d.w += ga;
    a->n++;
    a->w += ga;
    b->n++;
    b->w += gb;
    if (d.hi[0] <= i) d.hi[0] = i + 1;
    if (d.hi[1] <= j) d.hi[1] = j + 1;
    f.told.levels++;
    return flow_follow(f, slot, node, pair, v);
}
// the line that `flow_on` has brought to a position with lists: whether it ends there after all
PART static inline int flow_there(Flow& f, uint slot, float& v) {
    FlowLine& l = f.lines[slot];
    GNode& t = f.nodes[l.node];
    if (t.q == N_READY) {
        if (f.H.kids > 0) f.kids.push_back({l.node, 0});
        t.q = N_SEEN;
        v = t.v;
        return L_DONE;
    }
    if (l.len >= f.H.depth) {
        v = t.v;
        return L_DONE;
    }
    return L_ON;
}
PART static void flow_end(Flow& f, uint slot, int how, float v) {
    FlowLine& l = f.lines[slot];
    if (how == L_DONE) {
        flow_count(f, l, v);
        f.told.lines++;
        f.told.at_once++;
        if (l.len > f.told.deep) f.told.deep = l.len;
        f.tired = 0;
        f.room.push_back(slot);
        return;
    }
    // it counts with the averages of the pairs of turns it took, without itself
    l.stopped = how == L_FULL;
    for (uint k = 0; k < l.len; k++) {
        FlowStep& s = l.step[k];
        if (k + 1 < l.len) {
            const GNode& t = f.nodes[l.step[k + 1].at];
            float m = (t.v + t.w - l.step[k + 1].a) / (float)t.n;
            if (f.H.walkers > 1 || f.H.most > 1) flow_as(f, s, m, -m);
        } else if (l.stopped && l.node != s.at) {
            const GNode& t = f.nodes[l.node];
            float m = (t.v + t.w) / (float)(1 + t.n);
            flow_as(f, s, m, -m);
        }
        f.nodes[s.at].weave += 1 - l.stopped;
    }
    if (l.stopped) {
        f.told.stopped++;
        f.tired++;
        f.ghosts.push_back(slot);
    } else {
        f.tired = 0;
        f.waiting++;
    }
}
// Lines at one position, that pick their turns there one after another: its lists are read and worked out once.
struct FlowGroup { uint node, acts[2], from, n; };  // its lines: `n` from place `from` on
#define TOGETHER 32
struct FlowLevel {
    FlowGroup group[TOGETHER];
    uint slot[TOGETHER], groups, slots;
    void add(uint node, uint acts0, uint acts1, uint n) {
        group[groups++] = {node, {acts0, acts1}, slots, n};
    }
};
// a list as its picks need it: the average of each turn (a pick counts with it, so it stays) and its part of the share's bonus
struct FlowSide {
    float q[TURNS_MAX + ROOT_ROOM], r[TURNS_MAX + ROOT_ROOM];
    GAct* a;
    uint len, hi, have;
    float unseen;
    // eight more
    void more() {
#ifdef __ARM_NEON
        for (uint x = 0; x < 2; x++) {
            float32x4x4_t v = vld4q_f32((const float*)(a + have + 4 * x));
            float32x4_t n = vcvtq_f32_u32(vreinterpretq_u32_f32(v.val[2]));
            vst1q_f32(q + have + 4 * x, vbslq_f32(vcgtq_f32(n, vdupq_n_f32(0.0f)), vdivq_f32(v.val[3], n), vdupq_n_f32(unseen)));
            vst1q_f32(r + have + 4 * x, vdivq_f32(v.val[1], vaddq_f32(vdupq_n_f32(1.0f), n)));
        }
#else
        for (uint k = have; k < have + 8 && k < len; k++) {
            float n = (float)a[k].n;
            q[k] = a[k].n > 0 ? a[k].w / n : unseen;
            r[k] = a[k].prior / (1.0f + n);
        }
#endif
        have += 8;
        for (uint k = len; k < have; k++) q[k] = -1e30f, r[k] = 0.0f;
    }
    void open(GAct* list, uint length, uint tried, float un) {
        a = list; len = length; hi = tried; unseen = un; have = 0;
        // (as in `flow_best`: no untried turn but the first can win)
        do more(); while (have < len && have <= hi);
    }
    uint best(float c) const {
#ifdef __ARM_NEON
        float32x4_t top = vdupq_n_f32(-2e30f);
        uint32x4_t at = vdupq_n_u32(0), i = {0, 1, 2, 3}, four = vdupq_n_u32(4);
        for (uint k = 0; k < have; k += 4) {
            float32x4_t u = vfmaq_n_f32(vld1q_f32(q + k), vld1q_f32(r + k), c);
            uint32x4_t up = vcgtq_f32(u, top);
            top = vbslq_f32(up, u, top);
            at = vbslq_u32(up, i, at);
            i = vaddq_u32(i, four);
        }
        return vminvq_u32(vorrq_u32(at, vmvnq_u32(vceqq_f32(top, vdupq_n_f32(vmaxvq_f32(top))))));
#else
        uint at = 0;
        for (uint k = 1; k < have; k++)
            if (q[k] + c * r[k] > q[at] + c * r[at]) at = k;
        return at;
#endif
    }
    // turn `i` is picked once more
    void pick(uint i) {
        GAct& t = a[i];
        t.n++;
        t.w += q[i];
        r[i] = t.prior / (float)(1 + t.n);
        if (i >= hi) {
            hi = i + 1;
            if (have <= hi && have < len) more();
        }
    }
};
static void flow_out(Flow& f, uint slot, const FlowGroup& g, int how, float v) {
    FlowLine& l = f.lines[slot];
    l.node = g.node;
    l.acts[0] = g.acts[0];
    l.acts[1] = g.acts[1];
    f.walking--;
    flow_end(f, slot, how, v);
}
// one position on for the lines of a group (two or more), as `flow_there`, `flow_on` and `flow_follow` do for one
static void flow_share(Flow& f, const FlowGroup& g, const uint* slot, FlowLevel& next) {
    GNode& d = f.nodes[g.node];
    uint k = 0, m = g.n, len = f.lines[slot[0]].len;
    if (len > 0 && d.q == N_READY) {
        if (f.H.kids > 0) f.kids.push_back({g.node, 0});
        d.q = N_SEEN;
        flow_out(f, slot[k++], g, L_DONE, d.v);
    }
    if (len >= f.H.depth)
        while (k < m) flow_out(f, slot[k++], g, L_DONE, d.v);
    if (g.node != f.root && d.weave >= 1 + (uint)std::ceil(f.H.cap * (float)(d.n - d.weave)))
        while (k < m) flow_out(f, slot[k++], g, L_FULL, 0.0f);
    if (k == m) return;
    slot += k;
    m -= k;
    FlowSide A, B;
    A.open(f.acts + g.acts[0], d.len & 0xffff, d.hi[0], d.v - f.H.fpu);
    B.open(f.acts + g.acts[1], d.len >> 16, d.hi[1], -d.v - f.H.fpu);
    bool given = f.first >= 0 && g.node == f.root;
    uint n = d.n, pairs[TOGETHER], many[TOGETHER], of[TOGETHER], kinds = 0;
    float w = d.w;
    for (k = 0; k < m; k++) {
        float c = flow_weight(f, n);
        uint i, j;
        if (given) {
            i = f.first == 0 ? f.first_turn : flow_reply(f);
            j = f.first == 0 ? flow_reply(f) : f.first_turn;
            while (A.have <= i) A.more();
            while (B.have <= j) B.more();
        } else {
            i = A.best(c);
            j = B.best(c);
        }
        uint pair = i << 16 | j;
        FlowLine& l = f.lines[slot[k]];
        l.step[l.len++] = {g.node, pair, A.q[i], B.q[j]};
        n++;
        w += A.q[i];
        A.pick(i);
        B.pick(j);
        uint x = 0;
        while (x < kinds && pairs[x] != pair) x++;
        if (x == kinds) {
            pairs[kinds] = pair;
            many[kinds++] = 0;
        }
        many[x]++;
        of[k] = x;
    }
    d.n = n;
    d.w = w;
    d.hi[0] = A.hi;
    d.hi[1] = B.hi;
    f.told.levels += m;
    for (uint x = 0; x < kinds; x++) {
        // the lines that took this pair, in the order in which they did
        uint mine[TOGETHER], c = 0;
        for (k = 0; c < many[x]; k++)
            if (of[k] == x) mine[c++] = slot[k];
        FlowKid *room = NULL, *t = flow_next(f, g.node, pairs[x], room);
        if (t != NULL && ((t->acts[0] & 0xffffff) != 0 || (t->acts[1] & 0xffffff) != 0)) {
            uint to = t->id - 1, a0 = (t->acts[0] & 0xffffff) * LIST_STEP, a1 = (t->acts[1] & 0xffffff) * LIST_STEP;
            fetch(f.nodes + to);
            fetch_line(f.acts + a0);
            fetch_line(f.acts + a1);
            fetch_line(flow_home(f, to));
            next.add(to, a0, a1, c);
            for (uint y = 0; y < c; y++) next.slot[next.slots++] = mine[y];
            continue;
        }
        uint y = 0;
        if (t == NULL) {
            if (!flow_full(f)) {
                uint to = flow_new(f, g.node, pairs[x], room);
                f.told.asked++;
                f.nodes[to].place = mine[0] + 1;
                flow_out(f, mine[y++], g, L_WAITS, 0.0f);
            }
        } else if (GNode& u = f.nodes[t->id - 1]; u.q != N_AWAY) {
            u.q = N_SEEN;
            while (y < c) flow_out(f, mine[y++], g, L_DONE, u.v);
        } else if (u.place == 0) {
            u.place = mine[0] + 1;
            flow_out(f, mine[y++], g, L_WAITS, 0.0f);
        }
        while (y < c) flow_out(f, mine[y++], g, L_FULL, 0.0f);
    }
}
// `together` lines from the top to their end, or as many as may start. Returns how many went down
static int flow_down(Flow& f) {
    FlowLevel level[2];
    FlowLevel *now = &level[0], *next = &level[1];
    now->groups = now->slots = 0;
    uint most = std::min(f.H.together, (uint)TOGETHER), n = 0, top = 0;
    // (those that go on from where they were stopped come first, each by itself)
    while (n < most && flow_begin(f)) n++;
    for (uint slot : f.walk) {
        const FlowLine& l = f.lines[slot];
        if (l.len == 0) {
            top++;
            continue;
        }
        now->add(l.node, l.acts[0], l.acts[1], 1);
        now->slot[now->slots++] = slot;
    }
    if (top > 0) {
        now->add(f.root, f.nodes[f.root].acts[0], f.nodes[f.root].acts[1], top);
        for (uint slot : f.walk)
            if (f.lines[slot].len == 0) now->slot[now->slots++] = slot;
    }
    f.walk.clear();
    while (now->groups > 0) {
        next->groups = next->slots = 0;
        for (uint x = 0; x < now->groups; x++) {
            const FlowGroup& g = now->group[x];
            if (g.n > 1) {
                flow_share(f, g, now->slot + g.from, *next);
                continue;
            }
            uint slot = now->slot[g.from];
            FlowLine& l = f.lines[slot];
            float v = 0.0f;
            int how = L_ON;
            l.node = g.node;
            l.acts[0] = g.acts[0];
            l.acts[1] = g.acts[1];
            if (l.held) {
                l.held = 0;
                how = flow_follow(f, slot, l.node, l.step[l.len - 1].pair, v);
            } else {
                if (l.len > 0) how = flow_there(f, slot, v);
                if (how == L_ON) how = flow_on(f, slot, v);
            }
            if (how == L_ON) {
                next->add(l.node, l.acts[0], l.acts[1], 1);
                next->slot[next->slots++] = slot;
                continue;
            }
            f.walking--;
            flow_end(f, slot, how, v);
        }
        std::swap(now, next);
    }
    return (int)n;
}
// lines until `lines` have gone down or nothing can be done before the next answers. Returns how many went down
static int flow_walk(Flow& f, int lines) {
    int ended = 0;
    if (f.H.together > 1 && f.walk.empty()) {
        for (int n; ended < lines && (n = flow_down(f)) > 0;) ended += n;
        return ended;
    }
    while (ended < lines) {
        while (f.walk.size() < f.H.walkers && flow_begin(f)) {}
        if (f.walk.empty()) break;
        for (size_t k = 0; k < f.walk.size();) {
            uint slot = f.walk[k];
            FlowLine& l = f.lines[slot];
            float v = 0.0f;
            int how = L_ON;
            if (l.held) {
                l.held = 0;
                how = flow_follow(f, slot, l.node, l.step[l.len - 1].pair, v);
                if (how == L_ON) {
                    k++;
                    continue;
                }
            } else if (l.len > 0) how = flow_there(f, slot, v);
            if (how == L_ON) how = flow_on(f, slot, v);
            if (how == L_ON) {
                k++;
                continue;
            }
            f.walking--;
            flow_end(f, slot, how, v);
            ended++;
            // the next line takes its place, and goes on when the others have (where every line ends after one turn there
            // is no end of next lines)
            f.walk[k] = f.walk.back();
            f.walk.pop_back();
            if (flow_begin(f)) std::swap(f.walk[k++], f.walk.back());
        }
    }
    return ended;
}

// a line that was stopped takes its visits back
static inline void flow_undo(Flow& f, uint slot) {
    FlowLine& l = f.lines[slot];
    for (uint k = 0; k < l.len; k++) {
        FlowStep& s = l.step[k];
        GNode& d = f.nodes[s.at];
        flow_as(f, s, 0.0f, 0.0f);
        d.n--;
        f.acts[d.acts[0] + (s.pair >> 16)].n--;
        f.acts[d.acts[1] + (s.pair & 0xffff)].n--;
    }
    f.room.push_back(slot);
}
// all of them do
PART static void flow_unstop(Flow& f) {
    for (uint slot : f.ghosts) flow_undo(f, slot);
    for (size_t i = f.backs; i < f.back.size(); i++) flow_undo(f, f.back[i]);
    f.ghosts.clear();
    f.back.clear();
    f.backs = 0;
    f.tired = 0;
}
// answers have come: they go on from where they were stopped, but for those that have done so often enough
static void flow_onward(Flow& f) {
    f.back.erase(f.back.begin(), f.back.begin() + (long)f.backs);
    f.backs = 0;
    for (uint slot : f.ghosts) {
        if (f.lines[slot].again < f.H.again) f.back.push_back(slot);
        else flow_undo(f, slot);
    }
    f.ghosts.clear();
    f.tired = 0;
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
// waits and none is on its way. false: the lists do not lie as they should, and nothing was moved.
static bool flow_keep(Flow& f, int x, uint turn, uint most) {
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
    std::array<uint, PARTS> at;
    for (uint p = 0; p < PARTS; p++) at[p] = flow_part(f, p);
    std::array<uint, PARTS> past = at;
    f.pasts.clear();
    f.helds.clear();
    uint s = 0;
    for (size_t c = 0; c + 1 < f.cuts.size(); c++) {
        std::array<uint, PARTS> next = past, held;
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
                    return false;
                }
                next[p] = std::max(next[p], d.acts[x] + len);
                held[p] += room(d, x);
            }
        }
        f.pasts.push_back(past);
        f.helds.push_back(held);
        past = next;
    }
    s = 0;
    for (size_t c = 0; c + 1 < f.cuts.size(); c++) {
        const std::array<uint, PARTS>& held = f.helds[c];
        // Straight to their new place, unless that reaches into where this batch's own lie now.
        GAct* out[PARTS];
        std::array<uint, PARTS> start = at;
        uint aside = 0;
        for (uint p = 0; p < PARTS; p++)
            if (at[p] + held[p] > f.pasts[c][p]) aside += held[p];
        if (f.hold.size() < aside) f.hold.resize(2 * aside);
        aside = 0;
        for (uint p = 0; p < PARTS; p++) {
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
            if (joined) {
                f.names[s] = f.names[i];
                f.levels[s] = f.levels[i];
            }
            if (d.q != N_SAME) f.pos[s] = f.pos[i];
        }
        for (uint p = 0; p < PARTS; p++)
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
    for (uint p = 0; p < PARTS; p++) f.tops[p] = at[p];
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
    return true;
}

// the line that waited for position `id` has its result
PART static void flow_result(Flow& f, uint id, float v) {
    uint slot = f.nodes[id].place - 1;
    FlowLine& l = f.lines[slot];
    f.nodes[id].place = 0;
    flow_count(f, l, v);
    for (uint k = 0; k < l.len; k++) f.nodes[l.step[k].at].weave--;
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
// the answers of a batch: `asks` as they were handed over
static void flow_settle(Flow& f, const GAsk* asks, const GGot* got, uint n) {
    flow_onward(f);
    if (n > 0) {
        while (!f.cuts.empty() && f.cuts.back() >= asks[0].id) f.cuts.pop_back();
        f.cuts.push_back(asks[0].id);
    }
    f.settled += n;
    for (uint i = 0; i < n; i++) {
        // (which lines end here and where they went is known: their memory is asked for a few answers ahead)
        if (i + 12 < n) {
            fetch(f.nodes + asks[i + 12].id);
            fetch(got + i + 12);
        }
        if (i + 8 < n) {
            const GNode& t = f.nodes[asks[i + 8].id];
            if (t.parent != NONE) fetch(f.table + t.spare);
            if (t.place != 0) {
                fetch_line(f.lines.data() + t.place - 1);
                fetch_line((const char*)(f.lines.data() + t.place - 1) + 128);
            }
            // its lists and the place of its children: the next line that comes here goes there
            if (f.H.kids > 0) {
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
                const GNode& u = f.nodes[t.step[k].at];
                fetch(f.acts + u.acts[0] + (t.step[k].pair >> 16));
                fetch(f.acts + u.acts[1] + (t.step[k].pair & 0xffff));
            }
        }
        uint id = asks[i].id;
        GNode& d = f.nodes[id];
        const GGot& g = got[i];
        if (g.result & 256) f.told.bad++;
        d.result = g.result & 255;
        d.v = d.result != 0 ? outcome_of(d.result) : g.v;
        if (d.result == 0) {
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
        d.q = N_READY;
        if (id == f.root) {
            flow_root(f, id);
            continue;
        }
        if (d.place == 0) continue;
        d.q = N_SEEN;
        flow_result(f, id, d.v);
        if (d.result == 0 && f.H.kids > 0) f.kids.push_back({id, 0});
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
            FlowKid* room = NULL;
            if ((pair >> 16) >= (d.len & 0xffff) || (pair & 0xffff) >= (d.len >> 16) || flow_next(f, k.first, pair, room) != NULL) continue;
            flow_new(f, k.first, pair, room);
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
