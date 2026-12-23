#define NETIN device ushort* idx [[buffer(22)]], device float* val [[buffer(23)]], device ushort* cnt [[buffer(24)]]
// a way of moving's number for one of the attacks
inline float attack_of(float4 z, int attack) { return attack <= 0 ? z.y : (attack == 1 ? z.z : z.w); }
// A list of turns with its shares, by one SIMD group: a thread for every way of moving (`turns_of`).
// `logits`: the network's numbers for the kinds of turn, four for each way of moving: the move alone and with each attack. All
// turns of a kind have the same share, so a thread has four shares to work out, whatever it aims at.
// `codes` and `pool`: room for the turns of the whole list and their shares, which are there for all threads when this returns, in
// the engine's order. Returns how many. As `turns` and `shares`.
inline uint listed(thread const World& c, device const GPos& s, thread const GF& f, thread const GF& o, int x, constant GAims& aim, device const float* logits, float even, uint m, threadgroup uint* codes, threadgroup float* pool) {
    float4 z = float4(((device const packed_float4*)(logits + 4 * min(m, MOVES - 1u)))[0]);
    uint code[MOVE_TURNS];
    uint have = turns_of(c, f, o, x, aim, (int)min(m, MOVES - 1u), code);
    if (m >= MOVES) have = 0;
    uint n = popcount(have), at = simd_prefix_exclusive_sum(n), total = simd_sum(n);
    // (the burst is one turn at most)
    int gun = min(c.R->kind_of[0], 2), ice = min(c.R->kind_of[1], 2), ring = min(c.R->kind_of[2], 2);
    uint guns = popcount(have & BY_GUN), ices = popcount(have & BY_ICE);
    float alone = z.x, shot = attack_of(z, gun) - log((float)max(guns, 1u)), burst = attack_of(z, ring), thrown = attack_of(z, ice) - log((float)max(ices, 1u));
    float top = (have & 1) != 0 ? alone : -1e30f;
    if (guns != 0) top = max(top, shot);
    if ((have & BY_RING) != 0) top = max(top, burst);
    if (ices != 0) top = max(top, thrown);
    top = simd_max(top);
    alone = (have & 1) != 0 ? exp(alone - top) : 0.0f;
    shot = guns != 0 ? exp(shot - top) : 0.0f;
    burst = (have & BY_RING) != 0 ? exp(burst - top) : 0.0f;
    thrown = ices != 0 ? exp(thrown - top) : 0.0f;
    float mine = alone + (float)guns * shot + burst + (float)ices * thrown, sum = simd_sum(mine), flat = even / (float)total;
    if ((aim.corner[x] & 16) != 0) {
        // who sees a shot that would hit it (with bit 32: or that it could step into) has its shares on the ways of moving that get it out (`ways_past`: every thread looks at its own)
        ushort at[ROUNDS];
        bool shot_at = crossed(c, s, f, x, (aim.corner[x] & 32) != 0, at), out = shot_at && m < MOVES && gets_out(c, f, o, at, (int)m);
        float saved = simd_sum(out ? mine : 0.0f);
        if (shot_at && saved > 1e-6f * sum) {
            sum = saved;
            if (!out) alone = shot = burst = thrown = 0.0f;
        }
    }
    float scale = (1.0f - even) / max(sum, 1e-9f);
    EACH for (uint i = 0; i < MOVE_TURNS; i++) {
        if (((have >> i) & 1) == 0) continue;
        uint to = at + popcount(have & ((1u << i) - 1));
        codes[to] = code[i];
        pool[to] = (i == 0 ? alone : (i < 5 ? shot : (i == 5 ? burst : thrown))) * scale + flat;
    }
    threadgroup_barrier(mem_flags::mem_threadgroup);
    return total;
}
// Where turn `i` of a list of `total` stands in it: the largest share first, turns with the same share in the engine's order.
inline uint place_of(threadgroup const float4* pool, uint total, uint i) {
    float p = ((threadgroup const float*)pool)[i];
    uint place = 0;
    uint4 at = {0, 1, 2, 3};
    for (uint k = 0; 4 * k < total; k++, at += 4) {
        float4 q = pool[k];
        uint4 before = select(uint4(0), uint4(1), (q > p || (q == p && at < i)) && at < total);
        place += before.x + before.y + before.z + before.w;
    }
    return place;
}
