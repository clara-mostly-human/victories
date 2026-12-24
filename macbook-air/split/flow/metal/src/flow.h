// The search as a steady flow: the tree stays with one processor core, and the graphics chip works out new positions
// (turns played, network, list of turns) in batches while the core goes on down the tree.
//
// A line goes down by the picking rule until it comes to a position nobody has been to:
//   its answer is there already    the line has its result at once, and the next one knows of it
//   its answer is not there yet    the line waits. It counts as a visit with the average of the pair of turns it took (at the
//                                  last position: of each turn), at every position on its way, until the answer comes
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
#include <vector>
#ifdef __ARM_NEON
#include <arm_neon.h>
#endif

enum { N_AWAY = 0, N_READY = 1, N_SEEN = 2 };  // GNode::q in this search: asked for, there but no line has been, been to
// (GNode::place: the line that waits for it + 1; GNode::weave: lines that wait below it)

struct FlowHow {
    float c, fpu, cap;
    uint depth, most;     // most: lines waiting at once
    uint kids;            // pairs of turns worked out ahead, a position that a line waited for
    uint max_nodes, max_acts;
};
struct FlowStep {
    uint at, pair;
    float guess;            // what the line counts as here (fighter 0's side)
};
// (a line's steps lie together: most lines fit one or two lines of memory)
struct alignas(64) FlowLine {
    uint node, len, stopped;
    float last;             // fighter 1's side of the last step
    FlowStep on[80];
};
// asks for the memory at `p` ahead of its use: a hint, it changes nothing that is computed
#define FLOW_SOON(p) __builtin_prefetch((const void*)(p), 1, 3)
struct FlowTold {
    uint lines, at_once, walks, stopped, asked, ahead, deep, bad;
};
struct Flow {
    FlowHow H;
    GNode* nodes;
    GPos* pos;
    GAct* acts;
    uint* hash;
    uint hash_mask, n_nodes, waiting, tired;
    std::vector<FlowLine> lines;
    std::vector<uint> room, ghosts;             // lines not in use; lines stopped
    std::vector<GAsk> asks;                     // wanted, not handed over yet
    std::vector<std::pair<uint, uint>> kids;    // to be asked for when there is room: position, pair
    FlowTold told;
};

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
// (GNode::spare: the position last gone to from here + 1. The next line often goes there too, and is spared the table)
static inline uint flow_child(const Flow& f, uint node, uint pair) {
    uint was = f.nodes[node].spare;
    if (was != 0 && f.nodes[was - 1].pair == pair) return was - 1;
    for (uint h = key_of(node, pair) & f.hash_mask;; h = (h + 1) & f.hash_mask) {
        uint id = f.hash[h];
        if (id == 0) return NONE;
        if (f.nodes[id - 1].parent == node && f.nodes[id - 1].pair == pair) return id - 1;
    }
}
static uint flow_new(Flow& f, uint from, uint pair) {
    uint id = f.n_nodes++;
    GNode& d = f.nodes[id];
    memset((void*)&d, 0, sizeof d);
    d.parent = from;
    d.pair = pair;
    if (from != NONE) {
        uint h = key_of(from, pair) & f.hash_mask;
        while (f.hash[h]) h = (h + 1) & f.hash_mask;
        f.hash[h] = id + 1;
        f.asks.push_back({id, from, {f.acts[f.nodes[from].acts[0] + (pair >> 16)].code, f.acts[f.nodes[from].acts[1] + (pair & 0xffff)].code}});
    } else {
        f.asks.push_back({id, NONE, {0, 0}});
    }
    return id;
}
static inline void flow_add(Flow& f, uint node, uint pair, uint n, float v, float v1) {
    GNode& d = f.nodes[node];
    uint i0 = pair >> 16, i1 = pair & 0xffff;
    GAct &a = f.acts[d.acts[0] + i0], &b = f.acts[d.acts[1] + i1];
    d.n += n;
    d.w += v;
    a.n += n;
    a.w += v;
    b.n += n;
    b.w += v1;
    if (d.hi[0] <= i0) d.hi[0] = i0 + 1;
    if (d.hi[1] <= i1) d.hi[1] = i1 + 1;
}

// one line. false: nothing more to do before the next answers come
static bool flow_line(Flow& f) {
    if (f.waiting >= f.H.most || f.tired >= 256 || f.room.empty()) return false;
    uint slot = f.room.back();
    FlowLine& l = f.lines[slot];
    l.len = 0;
    f.told.walks++;
    uint node = 0;
    float v;
    for (;;) {
        GNode& d = f.nodes[node];
        if (d.spare != 0) FLOW_SOON(&f.nodes[d.spare - 1]);
        uint n = d.n, under = d.weave;
        if (node != 0 && under >= 1 + (uint)std::ceil(f.H.cap * (float)(n - under))) {
            l.node = node;
            goto full;
        }
        float c_root = f.H.c * sqrtf((float)(n > 0 ? n : 1));
        uint i = flow_best(f.acts + d.acts[0], d.len & 0xffff, d.hi[0], c_root, d.v - f.H.fpu), j = flow_best(f.acts + d.acts[1], d.len >> 16, d.hi[1], c_root, -d.v - f.H.fpu);
        uint pair = i << 16 | j, to = flow_child(f, node, pair);
        l.on[l.len].at = node;
        l.on[l.len++].pair = pair;
        if (to == NONE) {
            if (f.n_nodes >= f.H.max_nodes) return false;
            to = flow_new(f, node, pair);
            f.told.asked++;
            f.nodes[to].place = slot + 1;
            l.node = to;
            goto wait;
        }
        d.spare = to + 1;
        GNode& k = f.nodes[to];
        if (k.q == N_AWAY) {
            l.node = to;
            if (k.place != 0) goto full;
            k.place = slot + 1;
            goto wait;
        }
        if (k.result != 0 || k.q == N_READY || l.len >= f.H.depth) {
            if (k.q == N_READY && k.result == 0) {
                f.kids.push_back({to, 0});
                FLOW_SOON(&f.hash[key_of(to, 0) & f.hash_mask]);
                FLOW_SOON(f.acts + k.acts[0]);
                FLOW_SOON(f.acts + k.acts[1]);
            }
            k.q = N_SEEN;
            v = k.v;
            break;
        }
        node = to;
    }
    for (uint k = 0; k < l.len; k++) flow_add(f, l.on[k].at, l.on[k].pair, 1, v, -v);
    f.told.lines++;
    f.told.at_once++;
    if (l.len > f.told.deep) f.told.deep = l.len;
    f.tired = 0;
    return true;
full:
    f.told.stopped++;
    f.tired++;
    l.stopped = 1;
    goto count;
wait:
    f.tired = 0;
    f.waiting++;
    l.stopped = 0;
count:
    f.room.pop_back();
    for (uint k = 0; k < l.len; k++) {
        FlowStep& o = l.on[k];
        GNode& d = f.nodes[o.at];
        const GNode& t = f.nodes[k + 1 < l.len ? l.on[k + 1].at : l.node];
        if (t.q != N_AWAY) {
            o.guess = (t.v + t.w) / (float)(1 + t.n);
            l.last = -o.guess;
        } else {
            const GAct &a = f.acts[d.acts[0] + (o.pair >> 16)], &b = f.acts[d.acts[1] + (o.pair & 0xffff)];
            o.guess = a.n > 0 ? a.w / (float)a.n : d.v - f.H.fpu;
            l.last = b.n > 0 ? b.w / (float)b.n : -d.v - f.H.fpu;
        }
        // (with one line at a time nobody looks before the answer comes, and without the average the sums stay exact)
        if (f.H.most == 1) o.guess = l.last = 0.0f;
        d.weave += 1 - l.stopped;
    }
    // (the averages first, then the visits: a position's average is taken before this line is in it)
    for (uint k = 0; k < l.len; k++) flow_add(f, l.on[k].at, l.on[k].pair, 1, l.on[k].guess, k + 1 < l.len ? -l.on[k].guess : l.last);
    if (l.stopped) f.ghosts.push_back(slot);
    return true;
}

// the answers of a batch: `asks` as they were handed over
static void flow_settle(Flow& f, const GAsk* asks, const GGot* got, uint n) {
    // the lines that were stopped take their visits back, the last one first
    while (!f.ghosts.empty()) {
        FlowLine& l = f.lines[f.ghosts.back()];
        for (uint k = 0; k < l.len; k++) flow_add(f, l.on[k].at, l.on[k].pair, 0u - 1u, -l.on[k].guess, k + 1 < l.len ? l.on[k].guess : -l.last);
        f.room.push_back(f.ghosts.back());
        f.ghosts.pop_back();
    }
    f.tired = 0;
    // (which lines end here, and where they went, is known: their memory is asked for a few answers ahead)
    for (uint i = 0; i < n && i < 12; i++) FLOW_SOON(&f.nodes[asks[i].id]);
    for (uint i = 0; i < n; i++) {
        if (i + 12 < n) {
            FLOW_SOON(&f.nodes[asks[i + 12].id]);
            FLOW_SOON(&got[i + 12]);
        }
        if (i + 8 < n) {
            const GNode& d = f.nodes[asks[i + 8].id];
            if (d.place != 0) {
                FLOW_SOON(&f.lines[d.place - 1]);
                FLOW_SOON(&f.lines[d.place - 1].on[4]);
            }
            // (its lists: the next line that comes here reads them)
            FLOW_SOON(f.acts + got[i + 8].acts[0]);
            FLOW_SOON(f.acts + got[i + 8].acts[1]);
        }
        if (i + 5 < n && f.nodes[asks[i + 5].id].place != 0) {
            const FlowLine& l = f.lines[f.nodes[asks[i + 5].id].place - 1];
            for (uint k = 1; k < l.len; k++) FLOW_SOON(&f.nodes[l.on[k].at]);
        }
        if (i + 2 < n && f.nodes[asks[i + 2].id].place != 0) {
            const FlowLine& l = f.lines[f.nodes[asks[i + 2].id].place - 1];
            for (uint k = 1; k < l.len; k++) {
                const GNode& d = f.nodes[l.on[k].at];
                FLOW_SOON(f.acts + d.acts[0] + (l.on[k].pair >> 16));
                FLOW_SOON(f.acts + d.acts[1] + (l.on[k].pair & 0xffff));
            }
        }
        uint id = asks[i].id;
        GNode& d = f.nodes[id];
        const GGot& g = got[i];
        if (g.result & 256) f.told.bad++;
        d.result = g.result & 255;
        d.v = d.result != 0 ? outcome_of(d.result) : g.v;
        d.acts[0] = g.acts[0];
        d.acts[1] = g.acts[1];
        d.len = g.len[0] | g.len[1] << 16;
        d.q = N_READY;
        if (d.place == 0) continue;
        uint slot = d.place - 1;
        FlowLine& l = f.lines[slot];
        d.place = 0;
        d.q = N_SEEN;
        for (uint k = 0; k < l.len; k++) {
            const FlowStep& o = l.on[k];
            flow_add(f, o.at, o.pair, 0, d.v - o.guess, (k + 1 < l.len ? o.guess : -l.last) - d.v);
            f.nodes[o.at].weave--;
        }
        f.told.lines++;
        if (l.len > f.told.deep) f.told.deep = l.len;
        f.waiting--;
        f.room.push_back(slot);
        if (d.result == 0) {
            f.kids.push_back({id, 0});
            FLOW_SOON(&f.hash[key_of(id, 0) & f.hash_mask]);
        }
    }
}

// the next batch, at most `most`: what lines wait for, then what they will likely want next. Returns how many
static uint flow_batch(Flow& f, GAsk* out, uint most) {
    static const uint order[6] = {0, 1, 1u << 16, 1u << 16 | 1, 2, 2u << 16};
    if (f.H.kids > 0) {
        for (auto& k : f.kids) {
            const GNode& d = f.nodes[k.first];
            for (uint r = 0; r < f.H.kids && r < 6 && f.asks.size() < most && f.n_nodes < f.H.max_nodes; r++) {
                uint pair = order[r];
                if ((pair >> 16) >= (d.len & 0xffff) || (pair & 0xffff) >= (d.len >> 16) || flow_child(f, k.first, pair) != NONE) continue;
                flow_new(f, k.first, pair);
                f.told.ahead++;
            }
        }
    }
    f.kids.clear();
    uint n = (uint)f.asks.size() < most ? (uint)f.asks.size() : most;
    for (uint i = 0; i < n; i++) out[i] = f.asks[i];
    f.asks.erase(f.asks.begin(), f.asks.begin() + n);
    return n;
}
#endif
