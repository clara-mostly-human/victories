// The work at the end of a line, by itself: for the check against the engine and the timings.
#define EVEN 0.05f
kernel void sizes(device uint* out [[buffer(12)]], uint v [[thread_position_in_grid]]) {
    out[0] = sizeof(GPos); out[1] = sizeof(GF); out[2] = sizeof(GShot); out[3] = sizeof(GArea); out[4] = sizeof(GRules); out[5] = sizeof(GAims); out[6] = sizeof(GSweep);
}
kernel void leaf_step(TABLES, device const GPos* in [[buffer(11)]], device const uint* codes [[buffer(12)]], device GPos* out [[buffer(13)]], constant uint& n [[buffer(10)]], uint i [[thread_position_in_grid]]) {
    if (i >= n) return;
    WORLD;
    GPos s = in[i];
    step(c, s, codes[2 * i], codes[2 * i + 1]);
    out[i] = s;
}
// (`sums`, the step's value: list what hangs on tiles alone as its three groups)
kernel void leaf_encode(TABLES, device const GPos* in [[buffer(11)]], device ushort* idx [[buffer(22)]], device float* val [[buffer(23)]], device ushort* cnt [[buffer(24)]], constant uint& n [[buffer(10)]], constant uint& sums [[buffer(30)]], uint v [[thread_position_in_grid]]) {
    if (v >= 2 * n) return;
    WORLD;
    c.sums = sums != 0;
    GPos s = in[v / 2];
    cnt[v] = (ushort)encode(c, s, v & 1, idx + v * CAPIN, val + v * CAPIN);
}
// a SIMD group a view
kernel void leaf_lists(TABLES, constant GAims& aim [[buffer(9)]], device const GPos* in [[buffer(11)]], device uint* codes [[buffer(14)]], device float* priors [[buffer(15)]], device ushort* len [[buffer(16)]], device const float* out [[buffer(29)]],
                       constant uint& n [[buffer(10)]], uint v [[threadgroup_position_in_grid]], uint m [[thread_index_in_simdgroup]]) {
    if (v >= 2 * n) return;
    threadgroup float pool[TURNS_MAX];
    WORLD;
    int x = v & 1;
    GF f = in[v / 2].f[x], o = in[v / 2].f[1 - x];
    Listed l;
    listed(c, f, o, x, aim, out + v * OUT + 1, EVEN, m, pool, l);
    for (uint i = 0; i < l.n; i++) {
        codes[v * TURNS_MAX + l.place[i]] = l.code[i];
        priors[v * TURNS_MAX + l.place[i]] = l.prior[i];
    }
    if (m == 0) len[v] = (ushort)l.total;
}
