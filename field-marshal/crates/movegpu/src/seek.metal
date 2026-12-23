// ================================================================ one seeker, the other moving by odds
//
// The best move of the seeker (ours) against the other's by how it really moves. odds: by where the seeker is seen after its
// move, what the other may do, the other's tile, its goes together. seen: by our home and go, that place (the one it left if
// the go would end on the other).

#ifdef FINE
kernel void seek(device const float* then [[buffer(0)]], device float* now [[buffer(1)]], constant uint* ours [[buffer(2)]],
                 device const ushort* theirs [[buffer(3)]], constant uchar* next [[buffer(4)]], device const uint* pairs [[buffer(5)]],
                 device const uint2* rows [[buffer(6)]], device const uint* hits [[buffer(7)]], constant uint* lists [[buffer(9)]],
                 device const uint4* starts [[buffer(14)]], device const uint2* hots [[buffer(17)]], device const ushort2* many [[buffer(18)]],
                 constant uint2* feet [[buffer(19)]], device const float* odds [[buffer(20)]], constant uint* seen [[buffer(21)]],
                 device uchar* went [[buffer(22)]], constant Which& which [[buffer(30)]], uint2 id [[thread_position_in_grid]]) {
    const Row r = row_at(lists[which.waits + id.y / which.n_homes], lists[which.homes + id.y % which.n_homes], lists[which.places + id.x], next, pairs);
    if (r.pair == NONE) {
        now[r.at] = 0;
        went[r.at] = 0;
        return;
    }
    float most = 0;
    uchar go = 0;
    for (uint i = 0; i < NA; i++) {
        const uint ga = go_a(i), to = ours[r.h * GOS + ga];
        if (to == NONE) continue;
        const uint at = seen[r.h * GOS + ga];
        device const float* p = odds + (((at == r.b ? seen[r.h * GOS] : at) * 4 + CB) * PLACES + r.b) * GOS;
        const uint wa = r.wa[kind(ga)];
        const uint2 way = r.pair == 0 ? uint2(0) : rows[(r.pair - 1) * GOS + ga];
        const uint first = wa + (to & 0xFFFF) * PLACES, their = ((to >> 16) * PLACES + r.b) * GOS;
        float sum = 0;
#pragma unroll
        for (uint j = 0; j < NB; j++) {
            const uint gb = go_b(j), b2 = theirs[their + gb];
            if (b2 == WALL) continue;
            const uint wb = r.wb[kind(gb)];
            const uint end = way.x >> gb & 1 ? wa + wb + ends_at(ga, gb, r.h, r.b, r.pair, ours, theirs, rows, hits) : first + wb + b2;
            sum = fma(p[gb], then[end], sum);
        }
        if (sum > most) {
            most = sum;
            go = ga;
        }
    }
    const float v = most * FADE, ours_now = marks_of(r, starts, hots, many, feet).x;
    now[r.at] = max(v, ours_now);
    went[r.at] = ours_now > v ? 255 : go;
}
#endif
