// The kernels' functions on the processor, one item after another: what the graphics chip should give, on any machine.
#ifdef __APPLE__
typedef unsigned long ulong;  // (macOS has uint and ushort but not this one)
#endif
#include "gs.h"
extern "C" { int gs_h1 = 512, gs_h2 = 256; }
#define H1 gs_h1
#define H2 gs_h2
#define OUT 72
#include "tree.h"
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
};
static World world(const Tables* t) { return World{t->R, t->walls, t->blocked, t->los, t->near7, t->sweeps, t->dirs, t->reach, t->bounce}; }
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
void gs_plant(const Tables* w, const Trees* p, ushort* idx, float* val, ushort* cnt) { plant(tree(p), world(w), idx, val, cnt); }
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
    for (uint i = 0; i < 32 * t.args[A_MAKE]; i++) wave_make(t, c, i, idx, val, cnt);
}
// and from the network's numbers on
void gs_up(const Tables* w, const Trees* p, const GAims* aim, const float* out) {
    Tree t = tree(p);
    World c = world(w);
    for (uint v = 0; v < 32 * t.args[A_LEARN]; v++) wave_learn(t, c, *aim, out, v);
    for (uint i = 0; i < 32 * t.args[A_BACK]; i++) wave_back(t, i);
}
}
