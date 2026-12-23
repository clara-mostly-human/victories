// The network on one processor core, many boards at once, for boards that wait for the Neural Engine (nine.m): a board is the whole
// row of inputs, zeros too, in half floats, and the numbers come out in the same. On a Mac Accelerate does the sums, which has
// the core use its matrix unit: about a third of what the Neural Engine does in the same time, by a core that only waits otherwise.
#include <math.h>
#include <stddef.h>
#ifdef __APPLE__
#include <Accelerate/Accelerate.h>
#endif
typedef struct {
    int in, h1, h2, out;
    const float *w1, *w2, *w3;  // a layer's weights, a row for each number that goes in
    const float *b1, *b2, *b3;
} CoreNet;

// z (n x out) = a (n x in) * w (in x out)
static void times(int n, int in, int out, const float* a, const float* w, float* z) {
#ifdef __APPLE__
    cblas_sgemm(CblasRowMajor, CblasNoTrans, CblasNoTrans, n, out, in, 1.0f, a, in, w, out, 0.0f, z, out);
#else
    for (int k = 0; k < n; k++) {
        float* r = z + (size_t)k * out;
        for (int j = 0; j < out; j++) r[j] = 0.0f;
        for (int i = 0; i < in; i++) {
            float v = a[(size_t)k * in + i];
            if (v != 0.0f) for (int j = 0; j < out; j++) r[j] += v * w[(size_t)i * out + j];
        }
    }
#endif
}
// (as `act` in pvnet.rs)
static void act(float* z, const float* b, int n, int h) {
    for (int k = 0; k < n; k++, z += h)
        for (int j = 0; j < h; j++) {
            float v = z[j] + b[j];
            z[j] = v / (1.0f + fabsf(v));
        }
}
// `n` boards; `x_row`, `y_row`: numbers from one board to the next. `room`: n * (in + h1 + h2 + out) floats of its own.
void gs_core_net(const CoreNet* c, const _Float16* x, size_t x_row, int n, _Float16* y, size_t y_row, float* room) {
#ifdef __APPLE__
    // (one core is the search's, the others are not)
    static _Thread_local int alone = 0;
    if (!alone) BLASSetThreading(BLAS_THREADING_SINGLE_THREADED);
    alone = 1;
#endif
    float *a = room, *z1 = a + (size_t)n * c->in, *z2 = z1 + (size_t)n * c->h1, *z3 = z2 + (size_t)n * c->h2;
    for (int k = 0; k < n; k++)
        for (int i = 0; i < c->in; i++) a[(size_t)k * c->in + i] = (float)x[(size_t)k * x_row + i];
    times(n, c->in, c->h1, a, c->w1, z1);
    act(z1, c->b1, n, c->h1);
    times(n, c->h1, c->h2, z1, c->w2, z2);
    act(z2, c->b2, n, c->h2);
    times(n, c->h2, c->out, z2, c->w3, z3);
    for (int k = 0; k < n; k++)
        for (int i = 0; i < c->out; i++) y[(size_t)k * y_row + i] = (_Float16)(z3[(size_t)k * c->out + i] + c->b3[i]);
}
