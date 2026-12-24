// The kernels' functions on the processor, one item after another: what the graphics chip should give, on any machine.
#include "cpu.h"
extern "C" {
unsigned gs_sizes(int k) {
    const unsigned z[9] = {sizeof(GPos), sizeof(GF), sizeof(GShot), sizeof(GArea), sizeof(GRules), sizeof(GAims), sizeof(GAct), sizeof(GAsk), sizeof(GGot)};
    return z[k];
}
void gs_step(const Tables* t, const GPos* in, const uint* codes, GPos* out, int n) {
    World c = world(t);
    for (int i = 0; i < n; i++) step(c, in[i], out[i], codes[2 * i], codes[2 * i + 1]);
}
void gs_encode(const Tables* t, const GPos* in, ushort* idx, float* val, ushort* cnt, int n) {
    World c = world(t);
    for (int v = 0; v < 2 * n; v++) {
        Out o = inputs_at(idx + (size_t)v * CAPIN, val + (size_t)v * CAPIN, false);
        cnt[v] = (ushort)encode(c, in[v / 2], v & 1, o);
    }
}
// `out`: 72 numbers a view, the score first; lists of `TURNS_MAX` a view
void gs_lists(const Tables* t, const GPos* in, const GAims* aim, const float* out, float even, uint* codes, float* priors, ushort* cnt, int n) {
    World c = world(t);
    for (int v = 0; v < 2 * n; v++) {
        const GPos& s = in[v / 2];
        uint code[TURNS_MAX];
        float prior[TURNS_MAX];
        int k = turns(c, s, v & 1, *aim, code);
        shares(out + (size_t)v * 72 + 1, even, ways_out(c, s, v & 1, *aim), k, code, prior);
        for (int i = 0; i < k; i++) {
            codes[(size_t)v * TURNS_MAX + i] = code[i];
            priors[(size_t)v * TURNS_MAX + i] = prior[i];
        }
        cnt[v] = (ushort)k;
    }
}

// a batch, one position after another: turns played and inputs, then (the network's numbers in `out`) the lists
void gs_batch_step(const Tables* w, GPos* pos, const GAsk* asks, GGot* got, unsigned n, ushort* idx, float* val, ushort* cnt) {
    World c = world(w);
    for (uint i = 0; i < n; i++) {
        if (asks[i].from != NONE) step(c, pos[asks[i].from], pos[asks[i].id], asks[i].code[0], asks[i].code[1]);
        const GPos& s = pos[asks[i].id];
        got[i].result = (uint)s.result | (s.flags != 0 ? 256u : 0u);
        for (uint f = 0; f < 2; f++) {
            Out o = inputs_at(idx + (2 * i + f) * CAPIN, val + (2 * i + f) * CAPIN, false);
            cnt[2 * i + f] = (ushort)encode(c, s, (int)f, o);
        }
    }
}
void gs_batch_lists(const Tables* w, const GPos* pos, const GAims* aim, const GAsk* asks, GGot* got, unsigned n, const float* out, float even, GAct* acts, unsigned* n_acts) {
    World c = world(w);
    for (uint v = 0; v < 2 * n; v++) {
        const GPos& s = pos[asks[v / 2].id];
        uint code[TURNS_MAX];
        float prior[TURNS_MAX];
        uint k = (uint)turns(c, s, (int)(v & 1), *aim, code);
        shares(out + (size_t)v * OUT + 1, even, ways_out(c, s, (int)(v & 1), *aim), (int)k, code, prior);
        uint at = *n_acts;
        *n_acts += (k + LIST_STEP - 1) / LIST_STEP * LIST_STEP;
        for (uint i = 0; i < k; i++) new_act(acts[at + i], code[i], prior[i]);
        got[v / 2].acts[v & 1] = at;
        got[v / 2].len[v & 1] = k;
        first_of(acts + at, k, got[v / 2].first[v & 1]);
        if (v & 1) got[v / 2].v = tanh((out[(size_t)(v - 1) * OUT] - out[(size_t)v * OUT]) * 0.5f);
    }
}
}
