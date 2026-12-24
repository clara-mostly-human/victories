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
    uint spare[2];
};
#define LIST_STEP 8   /* turns a list's room is a multiple of */
#define FLOW_VALUE(at, n) ((uint)(at) | (uint)(n) << 16)

#ifndef __METAL_VERSION__
enum { N_AWAY = 0, N_READY = 1, N_SEEN = 2 };  // GNode::q in this search: asked for, there but no line has been, been to
// (GNode::place: the line that waits for it + 1; weave: lines that wait below it; spare: its place in the table of children)

// The table of children: eight places a bucket, one line of memory. A position's first children lie in the bucket of its own
// number, which can be fetched before the turns are picked; the rest by pair.
struct FlowKid {
    uint from, id;      // id + 1, 0 none
    uint acts[2];       // where the child's lists start / LIST_STEP | the pair's turn << 24
};
#define BUCKET 8

struct FlowHow {
    float c, fpu, cap;
    uint depth, most;     // most: lines waiting at once
    uint kids;            // pairs of turns worked out ahead, a position that a line waited for
    uint walkers;         // lines on their way down at once
    uint max_nodes, max_acts;
};
struct FlowStep {
    uint at, pair;
    float a, b;           // what the line counts as here now, for fighter 0's turn (and the position) and for fighter 1's
};
struct FlowLine {
    uint len, stopped, node, acts[2], spare[3];
    FlowStep step[80];
};
#include <cstdio>
// why lines stop: 0 the position is full, 1 its last pair is being read for another line, 2 the store; and where in a row of stops
static unsigned long SC[3], SL[3], LV[2], RUNS, TAIL, INRUN, TIRED, SETTLES, LASTFULL_ROOTKID, FULLDEPTH[12], AWDEPTH[12];
static unsigned RUN;
struct SaySc { ~SaySc() { unsigned long all = SC[0] + SC[1] + SC[2];
  fprintf(stderr, "stops %lu: full %lu (%.1f levels), read for another %lu (%.1f levels), store %lu; lines that go on: %.1f levels; settles %lu, tired out %lu times: %lu stops in those last rows, %lu before; first full at depth", all, SC[0], (double)SL[0] / (SC[0] + 1), SC[1], (double)SL[1] / (SC[1] + 1), SC[2], (double)LV[1] / (LV[0] + 1), SETTLES, TIRED, TAIL, all - TAIL);
  for (int i = 0; i < 12; i++) fprintf(stderr, " %lu", FULLDEPTH[i]); fprintf(stderr, "; read for another at"); for (int i = 0; i < 12; i++) fprintf(stderr, " %lu", AWDEPTH[i]); fprintf(stderr, "\n"); } };
static SaySc saysc;
struct FlowTold {
    uint lines, at_once, walks, stopped, asked, ahead, deep, bad;
};
struct Flow {
    FlowHow H;
    GNode* nodes;
    GPos* pos;
    GAct* acts;
    FlowKid* table;
    uint buckets, n_nodes, waiting, tired, walking;
    uint settled, top;                          // positions whose answers came; where the last list so far ends
    std::vector<FlowLine> lines;
    std::vector<uint> room, ghosts;             // lines not in use; lines stopped
    std::vector<uint> walk;                     // the lines on their way down
    std::vector<GAsk> asks;                     // wanted, not handed over yet
    std::vector<std::pair<uint, uint>> kids;    // to be asked for when there is room: position, pair
    FlowTold told;
};

// no room for another position, counting the lists that positions still away may need
static inline bool flow_full(const Flow& f) { return f.n_nodes >= f.H.max_nodes || f.top + (size_t)(f.n_nodes - f.settled + 1) * 2 * TURNS_MAX > f.H.max_acts; }
static inline void fetch(const void* p) { __builtin_prefetch(p, 1, 3); }
static inline void fetch_line(const void* p) {
    fetch(p);
#ifndef __APPLE__
    fetch((const char*)p + 64);  // (lines of 64 bytes)
#endif
}

// the best turn of a list. Turns stand by their share, so no untried one but the first can win: that is at `hi` at the latest
static inline uint flow_best(const GAct* a, uint len, uint hi, float c_root, float unseen) {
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
static inline bool flow_is(const FlowKid& k, uint node, uint pair) { return k.from == node && (k.acts[0] >> 24) == pair >> 16 && (k.acts[1] >> 24) == (pair & 0xffff); }
// where (node, pair) stands in a bucket: BUCKET when it does not. All eight places at once: no jump on where it is
static inline uint flow_look(const FlowKid* b, uint node, uint pair) {
#ifdef __ARM_NEON
    uint32x4_t from = vdupq_n_u32(node), i = vdupq_n_u32(pair >> 16), j = vdupq_n_u32(pair & 0xffff);
    uint32x4x4_t v = vld4q_u32((const uint*)b), w = vld4q_u32((const uint*)(b + 4));
    // (a free place has id 0 and from 0: only at the first position could it be taken for a child)
    uint32x4_t x = vandq_u32(vandq_u32(vceqq_u32(v.val[0], from), vtstq_u32(v.val[1], v.val[1])), vandq_u32(vceqq_u32(vshrq_n_u32(v.val[2], 24), i), vceqq_u32(vshrq_n_u32(v.val[3], 24), j)));
    uint32x4_t y = vandq_u32(vandq_u32(vceqq_u32(w.val[0], from), vtstq_u32(w.val[1], w.val[1])), vandq_u32(vceqq_u32(vshrq_n_u32(w.val[2], 24), i), vceqq_u32(vshrq_n_u32(w.val[3], 24), j)));
    uint64_t at = vget_lane_u64(vreinterpret_u64_u8(vmovn_u16(vcombine_u16(vmovn_u32(x), vmovn_u32(y)))), 0);
    return at ? (uint)__builtin_ctzll(at) / 8 : BUCKET;
#else
    for (uint k = 0; k < BUCKET; k++)
        if (b[k].id != 0 && flow_is(b[k], node, pair)) return k;
    return BUCKET;
#endif
}
// the child that a line goes to next, NULL: none
static inline FlowKid* flow_next(const Flow& f, uint node, uint pair) {
    FlowKid* b = flow_home(f, node);
    for (uint h = key_of(node, pair);; h++) {
        uint k = flow_look(b, node, pair);
        if (k < BUCKET) return b + k;
        // (a bucket fills from the front)
        if (b[BUCKET - 1].id == 0) return NULL;
        b = f.table + (size_t)(h & (f.buckets - 1)) * BUCKET;
    }
}
// the child's place in the table; with `add`, a free place for it. NULL: none
static inline FlowKid* flow_kid(const Flow& f, uint node, uint pair, bool add) {
    FlowKid* b = flow_home(f, node);
    for (uint k = 0; k < BUCKET; k++) {
        if (b[k].id == 0) return add ? b + k : NULL;
        if (flow_is(b[k], node, pair)) return b + k;
    }
    for (uint h = key_of(node, pair);; h++) {
        b = f.table + (size_t)(h & (f.buckets - 1)) * BUCKET;
        for (uint k = 0; k < BUCKET; k++) {
            if (b[k].id == 0) return add ? b + k : NULL;
            if (flow_is(b[k], node, pair)) return b + k;
        }
    }
}
static uint flow_new(Flow& f, uint from, uint pair) {
    uint id = f.n_nodes++;
    GNode& d = f.nodes[id];
    memset((void*)&d, 0, sizeof d);
    d.parent = from;
    d.pair = pair;
    if (from != NONE) {
        FlowKid* k = flow_kid(f, from, pair, true);
        *k = {from, id + 1, {(pair >> 16) << 24, (pair & 0xffff) << 24}};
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
static bool flow_begin(Flow& f) {
    if (f.waiting + f.walking >= f.H.most || f.tired >= 256 || f.room.empty()) return false;
    uint slot = f.room.back();
    f.room.pop_back();
    FlowLine& l = f.lines[slot];
    l.len = 0;
    l.stopped = 0;
    flow_enter(f, l, 0, f.nodes[0].acts[0], f.nodes[0].acts[1]);
    f.walk.push_back(slot);
    f.walking++;
    f.told.walks++;
    return true;
}
enum { L_ON, L_DONE, L_WAITS, L_FULL };
// one position on; `v`: the result when the line is done
static inline int flow_on(Flow& f, uint slot, float& v) {
    FlowLine& l = f.lines[slot];
    uint node = l.node;
    GNode& d = f.nodes[node];
    uint n = d.n;
    if (node != 0 && d.weave >= 1 + (uint)std::ceil(f.H.cap * (float)(n - d.weave))) return L_FULL;
    GAct *a = f.acts + l.acts[0], *b = f.acts + l.acts[1];
    float c_root = f.H.c * sqrtf((float)(n > 0 ? n : 1)), un0 = d.v - f.H.fpu, un1 = -d.v - f.H.fpu;
    uint i = flow_best(a, d.len & 0xffff, d.hi[0], c_root, un0), j = flow_best(b, d.len >> 16, d.hi[1], c_root, un1);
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
    FlowKid* k = flow_next(f, node, pair);
    if (k == NULL) {
        if (flow_full(f)) return L_FULL;
        uint to = flow_new(f, node, pair);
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
// the line that `flow_on` has brought to a position with lists: whether it ends there after all
static inline int flow_there(Flow& f, uint slot, float& v) {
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
static void flow_end(Flow& f, uint slot, int how, float v) {
    FlowLine& l = f.lines[slot];
    if (how == L_DONE) {
        for (uint k = 0; k < l.len; k++) flow_as(f, l.step[k], v, -v);
        f.told.lines++;
        f.told.at_once++;
        if (l.len > f.told.deep) f.told.deep = l.len;
        f.tired = 0; RUN = 0; LV[0]++; LV[1] += l.len;
        f.room.push_back(slot);
        return;
    }
    // it counts with the averages of the pairs of turns it took, without itself
    l.stopped = how == L_FULL;
    if (l.stopped) { int why = l.node != l.step[l.len - 1].at ? 0 : 1; SC[why]++; SL[why] += l.len; (why ? AWDEPTH : FULLDEPTH)[l.len < 11 ? l.len : 11]++; RUN++; }
    else { LV[0]++; LV[1] += l.len; RUN = 0; }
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
// lines until `lines` have gone down or nothing can be done before the next answers. Returns how many went down
static int flow_walk(Flow& f, int lines) {
    int ended = 0;
    while (ended < lines) {
        while (f.walk.size() < f.H.walkers && flow_begin(f)) {}
        if (f.walk.empty()) break;
        for (size_t k = 0; k < f.walk.size();) {
            uint slot = f.walk[k];
            FlowLine& l = f.lines[slot];
            float v = 0.0f;
            int how = l.len > 0 ? flow_there(f, slot, v) : L_ON;
            if (how == L_ON) how = flow_on(f, slot, v);
            if (how == L_ON) {
                k++;
                continue;
            }
            f.walking--;
            flow_end(f, slot, how, v);
            ended++;
            // the next line takes its place at once
            f.walk[k] = f.walk.back();
            f.walk.pop_back();
            if (flow_begin(f)) std::swap(f.walk[k], f.walk.back());
        }
    }
    return ended;
}

// the answers of a batch: `asks` as they were handed over
static void flow_settle(Flow& f, const GAsk* asks, const GGot* got, uint n) {
    SETTLES++; if (RUN >= 256) { TIRED++; TAIL += RUN; } RUN = 0;
    // the lines that were stopped take their visits back
    for (uint slot : f.ghosts) {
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
    f.ghosts.clear();
    f.tired = 0;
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
            for (uint x = 0; x < 2; x++)
                if (g.acts[x] + g.len[x] > f.top) f.top = g.acts[x] + g.len[x];
            if (d.parent != NONE) {
                f.table[d.spare].acts[0] |= g.acts[0] / LIST_STEP;
                f.table[d.spare].acts[1] |= g.acts[1] / LIST_STEP;
            }
        }
        d.q = N_READY;
        if (d.place == 0) continue;
        uint slot = d.place - 1;
        FlowLine& l = f.lines[slot];
        d.place = 0;
        d.q = N_SEEN;
        for (uint k = 0; k < l.len; k++) {
            flow_as(f, l.step[k], d.v, -d.v);
            f.nodes[l.step[k].at].weave--;
        }
        f.told.lines++;
        if (l.len > f.told.deep) f.told.deep = l.len;
        f.waiting--;
        f.room.push_back(slot);
        if (d.result == 0 && f.H.kids > 0) f.kids.push_back({id, 0});
    }
}

// the next batch, at most `most`: what lines wait for, then what they will likely want next. Returns how many
static uint flow_batch(Flow& f, GAsk* out, uint most) {
    static const uint order[6] = {0, 1, 1u << 16, 1u << 16 | 1, 2, 2u << 16};
    for (auto& k : f.kids) {
        const GNode& d = f.nodes[k.first];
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
