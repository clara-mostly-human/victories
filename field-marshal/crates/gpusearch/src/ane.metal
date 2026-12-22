// The hand-over to the Neural Engine and back (`ane.m`): its memory holds a row of half floats a view, `row`: its length, in and out.
// the positions and the network's own inputs, all of them, zeros too (as `f_read`)
kernel void f_dense(TABLES, ASKS, NETIN, device GPos* pos [[buffer(14)]], device GGot* got [[buffer(19)]], device half* x [[buffer(27)]], constant uint2& row [[buffer(21)]], FRESH, uint v [[thread_position_in_grid]]) {
    device half* r = x + v * row.x;
    for (uint i = 0; i < NET_IN; i++) r[i] = 0.0h;
    if (v / 2 >= value >> 16) return;
    seen[v].row = v;
    WORLD;
    c.sums = false;
    Out o = inputs_at(idx + v * CAPIN, val + v * CAPIN, false);
    uint ask = (value & 0xffff) + v / 2;
    GNow s;
    position(c, asks[ask], pos, got[ask], (v & 1) == 0, s);
    int n = encode(c, s, (int)(v & 1), o);
    for (int k = 0; k < n; k++) r[idx[v * CAPIN + k]] = (half)val[v * CAPIN + k];
}
// the numbers that came out, as `third` leaves them
kernel void widen(device const half* y [[buffer(28)]], device float* out [[buffer(29)]], constant uint2& row [[buffer(21)]], uint2 p [[thread_position_in_grid]]) {
    out[p.y * OUT + p.x] = y[p.y * row.y + p.x];
}
