// The kernels' functions on the processor, one item after another: what the graphics chip should give, on any machine.
#ifdef __APPLE__
typedef unsigned long ulong;  // (macOS has uint and ushort but not this one)
#endif
// (all of the library's headers before gs.h, which gives `thread` and `constant` a meaning of their own)
#include <algorithm>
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
extern "C" { int gs_h1 = 512, gs_h2 = 256; }
#define H1 gs_h1
#define H2 gs_h2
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
    const unsigned z[6] = {sizeof(GPos), sizeof(GF), sizeof(GShot), sizeof(GArea), sizeof(GRules), sizeof(GAims)};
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

struct Trees {
    const GCfg* C;
    GCount* N;
    uint* args;
    GNode* nodes;
    GPos* pos;
    GAct* acts;
    uint* hash;
    uint* claims;
    GLine* lines;
    uint* path;
    uint* lists;
    uint* picks;
};
static Tree tree(const Trees* t) { return Tree{t->C, t->N, t->args, t->nodes, t->pos, t->acts, t->hash, t->claims, t->lines, t->path, t->lists, t->picks}; }
unsigned gs_tree_sizes(int k) {
    const unsigned z[5] = {sizeof(GAct), sizeof(GNode), sizeof(GLine), sizeof(GCfg), sizeof(GCount)};
    return z[k];
}
static void read_all(const Tree& t, const World& c, ushort* idx, float* val, ushort* cnt) {
    for (uint v = 0; v < 32 * t.args[A_READ]; v++) wave_read(t, c, v, idx, val, cnt);
}
void gs_plant(const Tables* w, const Trees* p, ushort* idx, float* val, ushort* cnt) {
    plant(tree(p));
    read_all(tree(p), world(w), idx, val, cnt);
}
// a wave as far as the network's batch, each step's items one after another
void gs_down(const Tables* w, const Trees* p, ushort* idx, float* val, ushort* cnt) {
    Tree t = tree(p);
    World c = world(w);
    wave_start(t, t.C->depth);
    for (uint l = 0; l < t.C->depth; l++) {
        uint* a = t.args + l * A_LEVEL;
        for (uint i = 0; i < 32 * a[0]; i++) wave_fill(t, l, i);
        for (uint i = 0; i < 32 * a[4]; i++) wave_go(t, l, i);
    }
    for (uint i = 0; i < 32 * t.args[A_MAKE]; i++) wave_make(t, c, i);
    read_all(t, c, idx, val, cnt);
}
// and from the network's numbers on
void gs_up(const Tables* w, const Trees* p, const GAims* aim, const float* out) {
    Tree t = tree(p);
    World c = world(w);
    for (uint v = 0; v < t.args[A_LEARN]; v++) wave_learn(t, c, *aim, out, v);
    for (uint i = 0; i < 32 * t.args[A_BACK]; i++) wave_back(t, i);
}

// the steady flow (`flow.h`)
Flow* gs_flow(const FlowHow* how, GNode* nodes, GPos* pos, GAct* acts, FlowKid* table, uint places) {
    Flow* f = new Flow();
    f->H = *how;
    f->nodes = nodes; f->pos = pos; f->acts = acts; f->table = table; f->buckets = places / BUCKET;
    f->lines.resize(how->most + 256 + 64 + how->walkers);
    return f;
}
void gs_flow_close(Flow* f) { delete f; }
// a new tree: the first position is in `pos[0]`, its answer is the first thing asked for
void gs_flow_plant(Flow* f) {
    memset((void*)f->table, 0, (size_t)f->buckets * BUCKET * sizeof(FlowKid));
    f->n_nodes = f->waiting = f->tired = f->walking = f->settled = f->top = 0;
    f->walk.clear();
    f->room.clear(); f->ghosts.clear(); f->asks.clear(); f->kids.clear();
    for (uint i = 0; i < f->lines.size(); i++) f->room.push_back(i);
    f->told = FlowTold{};
    flow_new(*f, NONE, 0);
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
