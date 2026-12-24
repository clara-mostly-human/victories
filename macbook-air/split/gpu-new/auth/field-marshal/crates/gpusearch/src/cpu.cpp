#include <stdio.h>
#include <time.h>
#include <stdint.h>
extern "C" int thread_selfcounts(uint32_t, void*, size_t);
// The kernels' functions on the processor, one item after another: what the graphics chip should give, on any machine.
#ifdef __APPLE__
typedef unsigned long ulong;  // (macOS has uint and ushort but not this one)
#endif
// (all of the library's headers before gs.h, which gives `thread` and `constant` a meaning of their own)
#include <algorithm>
#include <array>
#include <chrono>
#include <cmath>
#include <cstdint>
#include <cstring>
#include <utility>
#include <vector>
#ifdef __ARM_NEON
#include <arm_neon.h>
#endif
#include "gs.h"
#define OUT 72
#include "tree.h"
#include "flow.h"
extern "C" {
struct Tables {
    const GRules* R;
    const uchar* walls;
    const uchar* blocked;
    const uchar* los;
    const ulong* near7;
    const GSweep* sweeps;
    const GDir* dirs;
    const schar* reach;
    const schar* bounce;
    int sums;
};
static World world(const Tables* t) { return World{t->R, t->walls, t->blocked, t->los, t->near7, t->sweeps, t->dirs, t->reach, t->bounce, t->sums != 0}; }
unsigned gs_sizes(int k) {
    const unsigned z[10] = {sizeof(GPos), sizeof(GF), sizeof(GShot), sizeof(GArea), sizeof(GRules), sizeof(GAims), sizeof(GAct), sizeof(GNode), sizeof(FlowKid), sizeof(FlowHow)};
    return z[k];
}
void gs_step(const Tables* t, const GPos* in, const uint* codes, GPos* out, int n) {
    World c = world(t);
    for (int i = 0; i < n; i++) {
        GPos s = in[i];
        step(c, s, codes[2 * i], codes[2 * i + 1]);
        out[i] = s;
    }
}
void gs_encode(const Tables* t, const GPos* in, ushort* idx, float* val, ushort* cnt, int n) {
    World c = world(t);
    for (int v = 0; v < 2 * n; v++) {
        GPos s = in[v / 2];
        cnt[v] = (ushort)encode(c, s, v & 1, idx + (size_t)v * CAPIN, val + (size_t)v * CAPIN);
    }
}
// `out`: 72 numbers a view, the score first; lists of `TURNS_MAX` a view
void gs_lists(const Tables* t, const GPos* in, const GAims* aim, const float* out, float even, uint* codes, float* priors, ushort* cnt, int n) {
    World c = world(t);
    for (int v = 0; v < 2 * n; v++) {
        GPos s = in[v / 2];
        uint code[TURNS_MAX];
        float prior[TURNS_MAX];
        int k = turns(c, s, v & 1, *aim, code);
        shares(out + (size_t)v * 72 + 1, even, k, code, prior);
        for (int i = 0; i < k; i++) {
            codes[(size_t)v * TURNS_MAX + i] = code[i];
            priors[(size_t)v * TURNS_MAX + i] = prior[i];
        }
        cnt[v] = (ushort)k;
    }
}

// the steady flow (`flow.h`)
Flow* gs_flow(const FlowHow* how, GNode* nodes, GPos* pos, GAct* acts, FlowKid* table, uint places) {
    Flow* f = new Flow();
    f->H = *how;
    f->nodes = nodes; f->pos = pos; f->acts = acts; f->table = table; f->buckets = places / BUCKET;
    f->lines.resize(how->most + 256 + 64 + how->walkers);
    f->round = 0;
    f->joins = how->join;
    f->goal = ~0u;
    f->part = PART_LEN(how->max_acts);
    f->left = f->least = 0.0f;
    return f;
}
void gs_flow_close(Flow* f) { delete f; }
// a new tree: the first position is in `pos[0]`, its answer is the first thing asked for
void gs_flow_plant(Flow* f) {
    f->H.join = f->joins;
    flow_forget(*f);
    f->first = -1;
    f->cuts.clear();
    f->root = 0;
    for (uint p = 0; p < PARTS; p++) f->tops[p] = flow_part(*f, p);
    f->n_nodes = f->waiting = f->tired = f->walking = f->settled = 0;
    f->walk.clear();
    f->room.clear(); f->ghosts.clear(); f->back.clear(); f->backs = 0; f->asks.clear(); f->kids.clear();
    for (uint i = 0; i < f->lines.size(); i++) f->room.push_back(i);
    f->told = FlowTold{};
    flow_new(*f, NONE, 0, NULL);
}
// lines until `lines` have gone down or there is nothing to do before the next answers; returns how many went down
int gs_flow_walk(Flow* f, int lines) { return flow_walk(*f, lines); }
// the lines on their way go to their end, no new ones start
void gs_flow_finish(Flow* f) {
    uint most = f->H.most;
    f->H.most = 0;
    while (!f->walk.empty()) flow_walk(*f, 1);
    f->H.most = most;
}
// no more than `lines` lines, counted from the planting
void gs_flow_goal(Flow* f, unsigned lines) { f->goal = lines; }
// lines waiting at once, no more than the flow was made for
void gs_flow_most(Flow* f, unsigned lines) { f->H.most = lines; }
// how fast the weight of the shares grows with the lines
void gs_flow_grow(Flow* f, float grow) { f->H.grow = grow; }
// lines on their way down at once, no more than the flow was made for
void gs_flow_walkers(Flow* f, unsigned lines) { f->H.walkers = lines; }
// lines that go down together, and how often one that was stopped goes on (`FlowHow`)
void gs_flow_down(Flow* f, unsigned together, unsigned again) { f->H.together = together; f->H.again = again; }
// how the ways to a position share it (`FlowHow::join`), from the next planting on
void gs_flow_join(Flow* f, unsigned join) { f->joins = join; }
// pairs of turns worked out ahead, a position that a line waited for
void gs_flow_kids(Flow* f, unsigned kids) { f->H.kids = kids; }
// how many lines are still to come for each that went through the root, and how many of them a position must expect for what
// comes after it to be worked out ahead (0: all of them are)
void gs_flow_left(Flow* f, float left, float least) { f->left = left; f->least = least; }
// no line that was stopped is counted any more
void gs_flow_unstop(Flow* f) { flow_unstop(*f); }
// the root
unsigned gs_flow_at(const Flow* f) { return f->root; }
// the position a pair of the root's turns leads to, when its answer is there and the game goes on from it; NONE otherwise
unsigned gs_flow_child(const Flow* f, unsigned i, unsigned j) {
    FlowKid* k = flow_kid(*f, f->root, i << 16 | j, false);
    if (k == NULL || f->nodes[k->id - 1].q == N_AWAY || f->nodes[k->id - 1].result != 0) return NONE;
    return k->id - 1;
}
void gs_flow_root(Flow* f, unsigned id) { flow_root(*f, id); }
// (see `flow_keep`) `ends`: where the lists of each part end now; false when nothing could be done
bool gs_flow_keep(Flow* f, int x, unsigned turn, unsigned most, unsigned* ends) {
    uint64_t c0[2], c1[2]; uint was = f->n_nodes;
    thread_selfcounts(1, c0, 16); double t0 = clock_gettime_nsec_np(CLOCK_THREAD_CPUTIME_ID) * 1e-6, w0 = clock_gettime_nsec_np(CLOCK_UPTIME_RAW) * 1e-6;
    bool good = flow_keep(*f, x, turn, most);
    double t1 = clock_gettime_nsec_np(CLOCK_THREAD_CPUTIME_ID) * 1e-6, w1 = clock_gettime_nsec_np(CLOCK_UPTIME_RAW) * 1e-6; thread_selfcounts(1, c1, 16);
    fprintf(stderr, "KEEP join %u of %u stay %u: %.2f Mcycles, %.2f ms of the core, %.2f ms in all, %.2f GHz\n", f->H.join, was, f->n_nodes, (c1[1] - c0[1]) * 1e-6, t1 - t0, w1 - w0, (c1[1] - c0[1]) * 1e-6 / (t1 - t0));
    if (!good) return false;
    for (uint p = 0; p < PARTS; p++) ends[p] = f->tops[p];
    return true;
}
// lines from now on begin with turn `turn` of fighter `x`, the other's turns in the shares they have at the root now; x < 0: no longer
void gs_flow_first(Flow* f, int x, unsigned turn) {
    f->first = x;
    if (x < 0) return;
    const GNode& d = f->nodes[f->root];
    f->first_turn = turn;
    f->started = 0;
    uint len = d.len >> (16 * (1 - x)) & 0xffff;
    f->odds.assign(len, 0.0);
    f->given.assign(len, 0);
    for (uint i = 0; i < len; i++) f->odds[i] = (double)f->acts[d.acts[1 - x] + i].n / (double)(d.n > 0 ? d.n : 1);
}
// positions in the store, and the room their lists take, going by the fullest part
void gs_flow_room(const Flow* f, unsigned* nodes, unsigned* acts) {
    uint most = 0;
    for (uint p = 0; p < PARTS; p++) most = std::max(most, f->tops[p] - p * f->part);
    *nodes = f->n_nodes;
    *acts = PARTS * most;
}
unsigned gs_flow_batch(Flow* f, GAsk* out, unsigned most) { return flow_batch(*f, out, most); }
bool gs_flow_full(const Flow* f) { return flow_full(*f); }
unsigned gs_flow_wants(const Flow* f) { return (uint)(f->asks.size() + f->kids.size()); }
void gs_flow_settle(Flow* f, const GAsk* asks, const GGot* got, unsigned n) { flow_settle(*f, asks, got, n); }
void gs_flow_told(const Flow* f, FlowTold* out, unsigned* nodes, unsigned* waiting) { *out = f->told; *nodes = f->n_nodes; *waiting = f->waiting; }
// the graphics chip's part, one position after another: turns played and inputs, then (the network's numbers in `out`) the lists
void gs_flow_step(const Tables* w, GPos* pos, const GAsk* asks, GGot* got, unsigned n, ushort* idx, float* val, ushort* cnt) {
    World c = world(w);
    for (uint i = 0; i < n; i++) {
        if (asks[i].from != NONE) {
            GPos s = pos[asks[i].from];
            step(c, s, asks[i].code[0], asks[i].code[1]);
            pos[asks[i].id] = s;
        }
        const GPos s = pos[asks[i].id];
        got[i].name = name_of(s);
        got[i].result = (uint)s.result | (s.flags != 0 ? 256u : 0u);
        for (uint f = 0; f < 2; f++) cnt[2 * i + f] = (ushort)encode(c, s, (int)f, idx + (2 * i + f) * CAPIN, val + (2 * i + f) * CAPIN);
    }
}
void gs_flow_learn(const Tables* w, const GPos* pos, const GAims* aim, const GAsk* asks, GGot* got, unsigned n, const float* out, float even, GAct* acts, unsigned* n_acts) {
    World c = world(w);
    for (uint v = 0; v < 2 * n; v++) {
        GPos s = pos[asks[v / 2].id];
        uint code[TURNS_MAX];
        float prior[TURNS_MAX];
        uint k = (uint)turns(c, s, (int)(v & 1), *aim, code);
        shares(out + (size_t)v * OUT + 1, even, (int)k, code, prior);
        uint at = *n_acts;
        *n_acts += (k + LIST_STEP - 1) / LIST_STEP * LIST_STEP;
        for (uint i = 0; i < k; i++) new_act(acts[at + i], code[i], prior[i]);
        got[v / 2].acts[v & 1] = at;
        got[v / 2].len[v & 1] = k;
        if (v & 1) got[v / 2].v = tanh((out[(size_t)(v - 1) * OUT] - out[(size_t)v * OUT]) * 0.5f);
    }
}
}
