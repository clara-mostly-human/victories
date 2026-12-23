#define NETIN device ushort* idx [[buffer(22)]], device float* val [[buffer(23)]], device ushort* cnt [[buffer(24)]]
// a way of moving's number for one of the attacks
inline float attack_of(float4 z, int attack) { return attack <= 0 ? z.y : (attack == 1 ? z.z : z.w); }
inline uint way_of(uint m) { return min(m, MOVES - 1u); }
// `crossed` (gs.h) by one SIMD group: thread `m` flies the shot `m`, and what they leave in `marks`, two tiles a word, is there for all of them when this returns.
#define MARKS ((ROUNDS + 1) / 2)
inline bool crossed_by(thread const World& c, device const GPos& s, thread const GF& f, int x, bool into, uint m, threadgroup atomic_uint* marks) {
    if (f.st != ST_IDLE) return false;
    uint a = 0, b = 0;
    bool on = m < (uint)s.n_shot;
    if (on) {
        a = word(s, W_SHOTS + 2 * (int)m);
        b = word(s, W_SHOTS + 2 * (int)m + 1);
        on = (int)(a & 1) != x && sees(c, f.px, f.py, (int)((a >> 16) & 255), (int)(a >> 24), c.R->sight);
    }
    if (!simd_any(on)) return false;
    for (uint i = m; i < MARKS; i += 32) atomic_store_explicit(marks + i, 0u, memory_order_relaxed);
    threadgroup_barrier(mem_flags::mem_threadgroup);
    bool hit = false;
    int tx[SWT], ty[SWT];
    for (int k = 0; k < DEEP && on; k++) {
        int n = flies(c, a, b, tx, ty, on);
        for (int i = 0; i < n; i++) {
            int dx = tx[i] - f.px, dy = ty[i] - f.py;
            if (iabs_(dx) > ROUND || iabs_(dy) > ROUND) continue;
            uint at = (uint)((dy + ROUND) * (2 * ROUND + 1) + dx + ROUND);
            hit = hit || into || (dx == 0 && dy == 0);
            atomic_fetch_or_explicit(marks + at / 2, 1u << ((uint)k + 16 * (at & 1)), memory_order_relaxed);
        }
    }
    threadgroup_barrier(mem_flags::mem_threadgroup);
    return simd_any(hit);
}
// A list of turns with its shares, by one SIMD group: a thread for every way of moving (`turns_of`). All turns of a kind have the same share and stand one after
// another, so a thread has four shares to work out, and four places, whatever it aims at.
struct Way {
    uint have;      // its turns, as `turns_of` says
    float4 share;   // of one of its turns that only moves, shoots, bursts, throws
    uint4 place;    // where the first of those stands in the list: the largest share first, turns with the same share in the engine's order
};
// `z`: the network's four numbers for the thread's way of moving (`way_of`). Returns how many turns the whole list has. As `turns` and `shares`.
inline uint listed(thread const World& c, device const GPos& s, thread const GF& f, thread const GF& o, int x, constant GAims& aim, float4 z, float even, uint m, threadgroup atomic_uint* marks, thread uint* code, thread Way& way) {
    uint have = turns_of(c, f, o, x, aim, (int)way_of(m), code);
    if (m >= MOVES) have = 0;
    // (the burst is one turn at most)
    int gun = min(c.R->kind_of[0], 2), ice = min(c.R->kind_of[1], 2), ring = min(c.R->kind_of[2], 2);
    uint4 many = uint4(have & 1, popcount(have & BY_GUN), (have & BY_RING) != 0 ? 1u : 0u, popcount(have & BY_ICE));
    uint total = simd_sum(popcount(have));
    float alone = z.x, shot = attack_of(z, gun) - log((float)max(many.y, 1u)), burst = attack_of(z, ring), thrown = attack_of(z, ice) - log((float)max(many.w, 1u));
    float top = many.x != 0 ? alone : -1e30f;
    if (many.y != 0) top = max(top, shot);
    if (many.z != 0) top = max(top, burst);
    if (many.w != 0) top = max(top, thrown);
    top = simd_max(top);
    alone = many.x != 0 ? exp(alone - top) : 0.0f;
    shot = many.y != 0 ? exp(shot - top) : 0.0f;
    burst = many.z != 0 ? exp(burst - top) : 0.0f;
    thrown = many.w != 0 ? exp(thrown - top) : 0.0f;
    float mine = alone + (float)many.y * shot + burst + (float)many.w * thrown, sum = simd_sum(mine), flat = even / (float)total;
    if ((aim.corner[x] & 16) != 0 && crossed_by(c, s, f, x, (aim.corner[x] & 32) != 0, m, marks)) {
        // who sees a shot that would hit it (with bit 32: or that it could step into) has its shares on the ways of moving that get it out (`ways_past`: every thread looks at its own)
        bool out = have != 0 && gets_out(c, f, o, (threadgroup const ushort*)marks, (int)m);
        float saved = simd_sum(out ? mine : 0.0f);
        if (saved > 1e-6f * sum) {
            sum = saved;
            if (!out) alone = shot = burst = thrown = 0.0f;
        }
    }
    float scale = (1.0f - even) / max(sum, 1e-9f);
    float4 share = {alone * scale + flat, shot * scale + flat, burst * scale + flat, thrown * scale + flat};
    uint4 place = uint4(0), me = {4 * m, 4 * m + 1, 4 * m + 2, 4 * m + 3};
    for (uint k = 0; k < MOVES; k++) {
        uint4 there = simd_shuffle(many, (ushort)k);
        if (there.x == 0) continue;     // (a way that can be gone at all can be gone without an attack)
        float4 q = simd_shuffle(share, (ushort)k);
        place += select(uint4(0), uint4(there.x), q.x > share || (q.x == share && uint4(4 * k) < me));
        place += select(uint4(0), uint4(there.y), q.y > share || (q.y == share && uint4(4 * k + 1) < me));
        place += select(uint4(0), uint4(there.z), q.z > share || (q.z == share && uint4(4 * k + 2) < me));
        place += select(uint4(0), uint4(there.w), q.w > share || (q.w == share && uint4(4 * k + 3) < me));
    }
    way.have = have;
    way.share = share;
    way.place = place;
    return total;
}
// The thread's turns that stand from `from` to before `to` in the list go to `acts`.
inline void put_turns(device GAct* acts, thread const Way& way, thread const uint* code, uint from, uint to) {
    EACH for (uint i = 0; i < MOVE_TURNS; i++) {
        if (((way.have >> i) & 1) == 0) continue;
        uint kind = i == 0 ? 0 : (i < 5 ? 1 : (i == 5 ? 2 : 3)), before = way.have & ((1u << i) - 1);
        uint place = way.place[kind] + (kind == 1 ? popcount(before & BY_GUN) : (kind == 3 ? popcount(before & BY_ICE) : 0u));
        if (place >= from && place < to) new_act(acts[place - from], code[i], way.share[kind]);
    }
}
