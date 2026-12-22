// Many small move-against-move games at once: the worth to the row side when neither sees the other's choice.
// Each game: a simplex on the small table (rows + 1 by columns + 1), the same number of steps for all, then what
// both mixes are sure of against every answer: the worth lies between the two, whatever went wrong before.
#include <metal_stdlib>
using namespace metal;
struct Game { uint at; ushort m, n; float low, top; };   // where its cells are, rows, columns, the least and the largest cell
                                                         // (whoever makes the cells knows them)
struct Told { float lo, hi; uint steps; uint pad; };
#ifndef M
#define M 16
#define N 16
#endif
#ifndef NUDGE
#define NUDGE 0.0f
#endif
#ifndef STEPS
#define STEPS 32
#endif
constant float ULP = 5.9604645e-8f;
// What a mix is sure of, with all rounding taken against it. `s`: the sum over the k moves in the mix of its share
// times (cell - low), none below 0; `w`: the sum of the shares. s is off by at most k + 1 parts in 2^24 (one rounding a
// step, one for cell - low), w by k - 1, the division, the factor here and its own rounding by one each.
inline float down(float s, float w, int k, float low) {
    const float v = s / w * (1.0f - (2 * k + 6) * ULP);
    return v + low - 2 * ULP * (abs(v) + abs(low));
}
inline float up_to(float s, float w, int k, float low) {
    const float v = s / w * (1.0f + (2 * k + 6) * ULP);
    return v + low + 2 * ULP * (abs(v) + abs(low));
}

// ---- one game a lane
kernel void by_lane(device const Game* games [[buffer(0)]], device const float* cells [[buffer(1)]],
                    device Told* told [[buffer(2)]], constant uint& reps [[buffer(3)]],
                    uint id [[thread_position_in_grid]]) {
    const Game g = games[id];
    const int m = g.m, n = g.n;
    device const float* a = cells + g.at;
    float t[(M + 1) * (N + 1)];
    uchar row[M], col[N];                       // who is in the mix: 0.. columns, 128.. rows
    const float low = g.low, top = g.top;
    const float scale = 1.0f / (top - low);
    const int w = N + 1;
    for (int i = 0; i < m; i++) {
        for (int j = 0; j < n; j++) t[i * w + j] = fma(a[i * n + j] - low, scale, 1.0f);
        t[i * w + n] = 1.0f + NUDGE * fract(i * 0.6180340f + 0.1f);
        row[i] = 128 + i;
    }
    for (int j = 0; j < n; j++) { t[m * w + j] = -1.0f; col[j] = j; }
    t[m * w + n] = 0.0f;
    uint steps = 0;
    for (; steps < STEPS; steps++) {
        int q = -1, p = -1;
        float best = -1e-6f;
        for (int j = 0; j < n; j++) { const float v = t[m * w + j]; if (v < best) { best = v; q = j; } }
        if (q < 0) break;
        float ratio = INFINITY;
        for (int i = 0; i < m; i++) {
            const float v = t[i * w + q];
            if (v > 1e-5f) {
                const float r = max(t[i * w + n], 0.0f) / v;
                if (r < ratio) { ratio = r; p = i; }
            }
        }
        if (p < 0) break;
        const float inv = 1.0f / t[p * w + q];
        for (int j = 0; j <= n; j++) t[p * w + j] *= inv;
        for (int i = 0; i <= m; i++) {
            if (i == p) continue;
            const float f = t[i * w + q];
            t[i * w + q] = 0.0f;
            for (int j = 0; j <= n; j++) t[i * w + j] = fma(-f, t[p * w + j], t[i * w + j]);
            t[i * w + q] = -f * inv;
        }
        t[p * w + q] = inv;
        const uchar s = row[p]; row[p] = col[q]; col[q] = s;
    }
    // both mixes, and what they are sure of
    float x[M], y[N], sx = 0, sy = 0;
    int kx = 0, ky = 0;
    for (int i = 0; i < m; i++) x[i] = 0;
    for (int j = 0; j < n; j++) y[j] = 0;
    for (int i = 0; i < m; i++) if (row[i] < 128) { const float v = max(t[i * w + n], 0.0f); y[row[i]] = v; sy += v; ky += v > 0; }
    for (int j = 0; j < n; j++) if (col[j] >= 128) { const float v = max(t[m * w + j], 0.0f); x[col[j] - 128] = v; sx += v; kx += v > 0; }
    float lo = INFINITY, hi = -INFINITY;
    float up[N];
    for (int j = 0; j < n; j++) up[j] = 0;
    for (int i = 0; i < m; i++) {
        float s = 0;
        for (int j = 0; j < n; j++) {
            const float v = a[i * n + j] - low;
            s = fma(y[j], v, s);
            up[j] = fma(x[i], v, up[j]);
        }
        hi = max(hi, s);
    }
    for (int j = 0; j < n; j++) lo = min(lo, up[j]);
    device Told& o = told[id];
    o.lo = down(lo, sx, kx, low);
    o.hi = up_to(hi, sy, ky, low);
    o.steps = steps;
}

// ---- one game a group of 32 lanes: W columns a lane, up to 32 * W - 1 columns and M rows
#ifndef W
#define W 1
#endif
#if W == 1
typedef float V;
#else
typedef vec<float, W> V;
#endif
kernel void by_group(device const Game* games [[buffer(0)]], device const float* cells [[buffer(1)]],
                     device Told* told [[buffer(2)]], constant uint& reps [[buffer(3)]],
                     uint id [[threadgroup_position_in_grid]], uint lane [[thread_index_in_simdgroup]]) {
    const Game g = games[id];
    const int m = g.m, n = g.n;
    device const float* a = cells + g.at;
    threadgroup V t[(M + 1) * 32];
    threadgroup uchar row[M + 1];
    // columns lane * W .. lane * W + W - 1; column n is the right-hand side
    vec<uint, 4> which = uint4(0, 1, 2, 3) + lane * W;
    uchar col[W];
    const float low = g.low, top = g.top;
    const float scale = 1.0f / (top - low);
    #define AT(v, k) ((thread float*)&(v))[k]
    for (int i = 0; i <= m; i++) {
        V v = 0;
        for (int k = 0; k < W; k++) {
            const int j = which[k];
            AT(v, k) = i < m ? (j < n ? fma(a[i * n + j] - low, scale, 1.0f) : j == n ? 1.0f : 0.0f) : (j < n ? -1.0f : 0.0f);
        }
        t[i * 32 + lane] = v;
        if (lane == 0) row[i] = 128 + i;
    }
    for (int k = 0; k < W; k++) col[k] = which[k];
    const uint rhs = n / W, rhs_k = n % W;
    simdgroup_barrier(mem_flags::mem_threadgroup);
    uint steps = 0;
    for (; steps < STEPS; steps++) {
        const V z = t[m * 32 + lane];
        float best = -1e-6f; int k_ = -1;
        for (int k = 0; k < W; k++) { const float v = ((thread const float*)&z)[k]; if ((int)which[k] < n && v < best) { best = v; k_ = k; } }
        const float least = simd_min(best);
        if (least >= -1e-6f) break;
        const uint who = simd_min(best == least && k_ >= 0 ? lane * W + k_ : 1u << 20);
        const uint q = who / W, qk = who % W;
        float ratio = INFINITY; int p = -1;
        for (int i = lane; i < m; i += 32) {
            const float v = ((threadgroup const float*)&t[i * 32 + q])[qk];
            if (v > 1e-5f) {
                const float r = max(((threadgroup const float*)&t[i * 32 + rhs])[rhs_k], 0.0f) / v;
                if (r < ratio) { ratio = r; p = i; }
            }
        }
        const float r_ = simd_min(ratio);
        if (r_ == INFINITY) break;
        p = simd_min(ratio == r_ && p >= 0 ? p : 1 << 20);
        const float inv = 1.0f / ((threadgroup const float*)&t[p * 32 + q])[qk];
        const V own = t[p * 32 + lane] * inv;
        for (int i = 0; i <= m; i++) {
            const float f = ((threadgroup const float*)&t[i * 32 + q])[qk];
            // (all lanes have read it before the lane that holds the column writes: they run in step)
            simdgroup_barrier(mem_flags::mem_threadgroup);
            if (i == p) continue;
            V v = fma(V(-f), own, t[i * 32 + lane]);
            if (lane == q) AT(v, qk) = -f * inv;
            t[i * 32 + lane] = v;
        }
        V v = own;
        if (lane == q) AT(v, qk) = inv;
        t[p * 32 + lane] = v;
        const uchar in = simd_broadcast(lane == q ? col[qk] : (uchar)0, q), out = row[p];
        simdgroup_barrier(mem_flags::mem_threadgroup);
        if (lane == q) col[qk] = out;
        if (lane == 0) row[p] = in;
        simdgroup_barrier(mem_flags::mem_threadgroup);
    }
    // the shares: of columns in the rows' last cells, of rows below the columns
    threadgroup float x[M], y[32 * W];
    for (int i = lane; i < M; i += 32) x[i] = 0;
    for (int k = 0; k < W; k++) y[which[k]] = 0;
    simdgroup_barrier(mem_flags::mem_threadgroup);
    float sx = 0, sy = 0; int kx = 0, ky = 0;
    for (int i = lane; i < m; i += 32) if (row[i] < 128) { const float v = max(((threadgroup const float*)&t[i * 32 + rhs])[rhs_k], 0.0f); y[row[i]] = v; sy += v; ky += v > 0; }
    const V z = t[m * 32 + lane];
    for (int k = 0; k < W; k++) if ((int)which[k] < n && col[k] >= 128) { const float v = max(((thread const float*)&z)[k], 0.0f); x[col[k] - 128] = v; sx += v; kx += v > 0; }
    // (added up in another order than one by one: 5 more roundings at most, `k` counts all)
    sx = simd_sum(sx); sy = simd_sum(sy); kx = simd_sum(kx); ky = simd_sum(ky);
    simdgroup_barrier(mem_flags::mem_threadgroup);
    V mine = 0, up = 0;
    for (int k = 0; k < W; k++) AT(mine, k) = y[which[k]];
    float hi = -INFINITY;
    for (int i = 0; i < m; i++) {
        V v = 0;
        for (int k = 0; k < W; k++) if ((int)which[k] < n) AT(v, k) = a[i * n + which[k]] - low;
        up = fma(V(x[i]), v, up);
        const V s = mine * v;
        float s1 = 0;
        for (int k = 0; k < W; k++) s1 += ((thread const float*)&s)[k];
        hi = max(hi, simd_sum(s1));
    }
    float lo = INFINITY;
    for (int k = 0; k < W; k++) if ((int)which[k] < n) lo = min(lo, ((thread const float*)&up)[k]);
    lo = simd_min(lo);
    if (lane == 0) {
        device Told& o = told[id];
        o.lo = down(lo, sx, kx + 5, low);
        o.hi = up_to(hi, sy, ky + 5, low);
        o.steps = steps;
    }
}

// ---- one game a lane, reading only the rows and columns in use: for wide games
// The table of the simplex is never written out. Kept are the moves in the mix (rows I, columns J, k of each) and the
// inverse of their k by k piece; a step reads k rows and k columns of the game, (m + n) * k cells and not m * n.
// (WIDE: a group of 32 lanes a game, which share the going through rows and columns; all else each does by itself, the same)
#ifndef K
#define K 16
#endif
// (each row's limit is a little over 1 and no two the same, so that no two rows give way at once: games of whole
// numbers are full of ties, and with ties the steps can go round in circles. The mixes are read without it.)
inline float limit_of(int i) { return 1.0f + NUDGE * fract(i * 0.6180340f + 0.1f); }
#ifdef WIDE
#define FROM (int)lane
#define BY 32
#define ID [[threadgroup_position_in_grid]]
#else
#define FROM 0
#define BY 1
#define ID [[thread_position_in_grid]]
#endif
kernel void by_few(device const Game* games [[buffer(0)]], device const float* cells [[buffer(1)]],
                   device Told* told [[buffer(2)]], constant uint& reps [[buffer(3)]],
                   uint id ID, uint lane [[thread_index_in_simdgroup]]) {
    const Game g = games[id];
    const int m = g.m, n = g.n;
    device const float* a = cells + g.at;
    const float low = g.low, top = g.top;
    const float scale = 1.0f / (top - low);
    #define CELL(i, j) fma(a[(i) * n + (j)] - low, scale, 1.0f)
    float inv[K * K];                    // (row: a place in J, column: a place in I)
    ushort I[K], J[K];
    float have[K], pay[K], d[K];         // what the columns in use have, what the rows in use charge
    uint in[(M + 31) / 32];
    for (int i = 0; i < (M + 31) / 32; i++) in[i] = 0;
    int k = 0;
    uint steps = 0;
    bool full = false, fresh = true;
    int since = 0;
    for (; steps < STEPS; steps++) {
        // the move that does best against what the rows in use charge
        float best = -1e-6f; int q = -1, back = -1;
        for (int j = FROM; j < n; j += BY) {
            float v = -1;
            for (int r = 0; r < k; r++) v = fma(pay[r], CELL(I[r], j), v);
            if (v < best) { best = v; q = j; }
        }
#ifdef WIDE
        { const float b = simd_min(best); q = simd_min(best == b && q >= 0 ? q : 1 << 30); if (q == 1 << 30) q = -1; best = b; }
#endif
        for (int r = 0; r < k; r++) if (pay[r] < best) { best = pay[r]; back = r; }
#ifdef REFINE
        // (the inverse is wrong by what the steps have rounded: set right from the cells before it is believed, and every few steps)
        if ((q < 0 && back < 0) ? !fresh : since >= REFINE) {
            for (int again = 0; again < 2; again++) {
                float off[K * K];           // 1 - piece * inverse
                for (int r = 0; r < k; r++) {
                    float b[K];
                    for (int c = 0; c < k; c++) b[c] = CELL(I[r], J[c]);
                    for (int c = 0; c < k; c++) { float v = r == c ? 1 : 0; for (int l = 0; l < k; l++) v = fma(-b[l], inv[l * K + c], v); off[r * K + c] = v; }
                }
                for (int r = 0; r < k; r++) {
                    float b[K];
                    for (int c = 0; c < k; c++) b[c] = inv[r * K + c];
                    for (int c = 0; c < k; c++) { float v = b[c]; for (int l = 0; l < k; l++) v = fma(b[l], off[l * K + c], v); inv[r * K + c] = v; }
                }
            }
            for (int r = 0; r < k; r++) { float v = 0, w = 0; for (int c = 0; c < k; c++) { v = fma(inv[r * K + c], limit_of(I[c]), v); w += inv[c * K + r]; } have[r] = v; pay[r] = w; }
            fresh = true; since = 0;
            continue;
        }
        fresh = false; since++;
#endif
        if (q < 0 && back < 0) break;
        if (back >= 0) q = -1;
        float col[K];
        for (int r = 0; r < k; r++) col[r] = q >= 0 ? CELL(I[r], q) : 0;
        for (int r = 0; r < k; r++) {
            float v = 0;
            if (q >= 0) for (int c = 0; c < k; c++) v = fma(inv[r * K + c], col[c], v);
            else v = inv[r * K + back];
            d[r] = v;
        }
        // who gives way first
        float ratio = INFINITY, ep = 0; int p = -1, r_ = -1;
        for (int r = 0; r < k; r++) if (d[r] > 1e-5f) { const float v = max(have[r], 0.0f) / d[r]; if (v < ratio) { ratio = v; r_ = r; } }
        const float among = ratio;
        for (int i = FROM; i < m; i += BY) {
            if ((in[i >> 5] >> (i & 31)) & 1) continue;
            // how fast the new move eats what is left of the row's limit, and that
            float v = q >= 0 ? CELL(i, q) : 0, w = limit_of(i);
            for (int r = 0; r < k; r++) { const float c = CELL(i, J[r]); v = fma(-c, d[r], v); w = fma(-c, have[r], w); }
            if (v > 1e-5f) { w = max(w, 0.0f) / v; if (w < ratio) { ratio = w; p = i; ep = v; } }
        }
#ifdef WIDE
        {
            const float b = simd_min(ratio);
            const int w = simd_min(ratio == b && p >= 0 ? p : 1 << 30);
            ep = simd_sum(p == w ? ep : 0.0f);
            p = b < among && w < 1 << 30 ? w : -1; ratio = b;
        }
#endif
        if (p < 0 && r_ < 0) break;
        if (p >= 0) {
            float b[K], h[K];
            for (int r = 0; r < k; r++) b[r] = CELL(p, J[r]);
            for (int c = 0; c < k; c++) { float v = 0; for (int r = 0; r < k; r++) v = fma(b[r], inv[r * K + c], v); h[c] = v; }
            if (q >= 0) {
                // a row and a column more
                if (k == K) { full = true; break; }
                const float f = 1.0f / ep;
                for (int r = 0; r < k; r++) for (int c = 0; c < k; c++) inv[r * K + c] = fma(d[r] * f, h[c], inv[r * K + c]);
                for (int r = 0; r < k; r++) { inv[r * K + k] = -d[r] * f; inv[k * K + r] = -h[r] * f; }
                inv[k * K + k] = f;
                I[k] = p; J[k] = q; k++;
            } else {
                // another row for row `back`
                const float f = 1.0f / h[back];
                for (int r = 0; r < k; r++) {
                    const float v = inv[r * K + back] * f;
                    for (int c = 0; c < k; c++) if (c != back) inv[r * K + c] = fma(-h[c], v, inv[r * K + c]);
                    inv[r * K + back] = v;
                }
                in[I[back] >> 5] &= ~(1u << (I[back] & 31));
                I[back] = p;
            }
            in[p >> 5] |= 1u << (p & 31);
        } else if (q >= 0) {
            // another column for column r_
            const float f = 1.0f / d[r_];
            for (int c = 0; c < k; c++) {
                const float v = inv[r_ * K + c] * f;
                for (int r = 0; r < k; r++) if (r != r_) inv[r * K + c] = fma(-d[r], v, inv[r * K + c]);
                inv[r_ * K + c] = v;
            }
            J[r_] = q;
        } else {
            // a row and a column less
            const float f = 1.0f / inv[r_ * K + back];
            for (int r = 0; r < k; r++) if (r != r_) {
                const float v = inv[r * K + back] * f;
                for (int c = 0; c < k; c++) if (c != back) inv[r * K + c] = fma(-v, inv[r_ * K + c], inv[r * K + c]);
            }
            in[I[back] >> 5] &= ~(1u << (I[back] & 31));
            k--;
            for (int c = 0; c <= k; c++) inv[r_ * K + c] = inv[k * K + c];
            for (int r = 0; r < k; r++) inv[r * K + back] = inv[r * K + k];
            I[back] = I[k]; J[r_] = J[k];
        }
        for (int r = 0; r < k; r++) { float v = 0, w = 0; for (int c = 0; c < k; c++) { v = fma(inv[r * K + c], limit_of(I[c]), v); w += inv[c * K + r]; } have[r] = v; pay[r] = w; }
    }
    for (int r = 0; r < k; r++) { float v = 0; for (int c = 0; c < k; c++) v += inv[r * K + c]; have[r] = v; }
    float sx = 0, sy = 0; int kx = 0, ky = 0;
    for (int r = 0; r < k; r++) { have[r] = max(have[r], 0.0f); pay[r] = max(pay[r], 0.0f); sx += pay[r]; sy += have[r]; kx += pay[r] > 0; ky += have[r] > 0; }
    float lo = INFINITY, hi = -INFINITY;
    for (int j = FROM; j < n; j += BY) { float v = 0; for (int r = 0; r < k; r++) v = fma(pay[r], a[I[r] * n + j] - low, v); lo = min(lo, v); }
    for (int i = FROM; i < m; i += BY) { float v = 0; for (int r = 0; r < k; r++) v = fma(have[r], a[i * n + J[r]] - low, v); hi = max(hi, v); }
#ifdef WIDE
    lo = simd_min(lo); hi = simd_max(hi);
    if (lane != 0) return;
#endif
    device Told& o = told[id];
    o.lo = down(lo, sx, kx, low);
    o.hi = up_to(hi, sy, ky, low);
    o.steps = steps;
    o.pad = k | full << 8;
}
