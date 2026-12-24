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
kernel void leaf_encode(TABLES, device const GPos* in [[buffer(11)]], device ushort* idx [[buffer(22)]], device float* val [[buffer(23)]], device ushort* cnt [[buffer(24)]], constant uint& n [[buffer(10)]], uint v [[thread_position_in_grid]]) {
    if (v >= 2 * n) return;
    WORLD;
    GPos s = in[v / 2];
    cnt[v] = (ushort)encode(c, s, v & 1, idx + v * CAPIN, val + v * CAPIN);
}
kernel void leaf_lists(TABLES, constant GAims& aim [[buffer(9)]], device const GPos* in [[buffer(11)]], device uint* codes [[buffer(14)]], device float* priors [[buffer(15)]], device ushort* len [[buffer(16)]], device const float* out [[buffer(29)]],
                       constant uint& n [[buffer(10)]], uint v [[thread_position_in_grid]]) {
    if (v >= 2 * n) return;
    WORLD;
    GPos s = in[v / 2];
    uint code[TURNS_MAX];
    float prior[TURNS_MAX];
    int k = turns(c, s, v & 1, aim, code);
    shares(out + v * OUT + 1, EVEN, k, code, prior);
    for (int i = 0; i < k; i++) {
        codes[v * TURNS_MAX + i] = code[i];
        priors[v * TURNS_MAX + i] = prior[i];
    }
    len[v] = (ushort)k;
}
