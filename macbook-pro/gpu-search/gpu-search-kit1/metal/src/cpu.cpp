// The kernels' functions on the processor, one item after another: what the graphics chip should give, on any machine.
#ifdef __APPLE__
typedef unsigned long ulong; // (Linux has it in sys/types.h; macOS does not)
#endif
#include "gs.h"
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
}
