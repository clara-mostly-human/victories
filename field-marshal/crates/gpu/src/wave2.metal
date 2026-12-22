#ifdef WAVE
kernel void wave_born(WV_WORLD, device WvState* states [[buffer(4)]], device WvNode* nodes [[buffer(6)]],
                      device float2* bounds [[buffer(7)]], device WvAsk* asks [[buffer(8)]], device ulong2* keys [[buffer(9)]],
                      device uint* table [[buffer(10)]], device const WvStrip* strips [[buffer(11)]], device const WvMiss* misses [[buffer(14)]],
                      device const WvCell* cells [[buffer(12)]], device const uint* turns [[buffer(13)]], device float2* ests [[buffer(18)]], device const uint* born [[buffer(15)]], device Chance* fields [[buffer(28)]], uint tid [[thread_position_in_grid]]) {
    device WvLayer& l = h.l[r];
    if (tid >= wv_n(l.born, h.mmax)) return;
    device const WvMiss& m = misses[born[tid]];
    uint n = m.node;
    WvStrip of = strips[cells[m.cell].child];
    uint2 two = wv_pair(nodes[of.node], turns, of.turn, cells[m.cell].turn);
    device const WvState& s = states[of.node];
    uint world = s.world, x = s.x;
    WV_CTX(c, W, world)
    int gain;
    wv_tick(c, W, s, two.x, two.y, gain);
    wv_save(c, states[n], world, x);
    states[n].pic = (cells[m.cell].where >> 16) & 7;
    keys[n] = ulong2(m.k[0], m.k[1]);
    float2 v = float2(-1000, 1000);
    if (r > 2) {
        WLook k;
        look(c, W, (int)r - 1, k);
        win_key(c, W, x, k);
        float loss[2], more[2];
        for (int z = 0; z < 2; z++) {
            int hp = c.s.f[z == 0 ? x : 1 - x].hp;
            int most = c.loss[z] + (k.s[0].can_burst || k.s[1].can_burst ? 2 * powered(c, c.R->fighter_collision_damage) : 0);
            loss[z] = most >= hp ? hp + c.R->kill : most;
            more[z] = c.heal[z] * W.w->heal;
        }
        v = float2(-loss[0] - more[1], loss[1] + more[0]);
        nodes[n].made = 0;
        for (int z = 0; z < 2; z++) fl_first(c, k, fields, h, n, z, z == 0 ? x : 1 - x, (int)r - 1, states[n].pic);
    }
    bounds[n] = v;
    // (nobody has tried it; as if both had done well so far: what the position before was asked for, less what came of it already)
    ests[n] = float2(-UNTRIED, UNTRIED);
    if (r > 2) asks[n].aim = 0.5f * (nodes[of.node].a + nodes[of.node].b) - (float)gain;
    table[m.slot] = n + 1;
}

kernel void wave_link(constant uint& r [[buffer(25)]], device WvHead& h [[buffer(26)]], device WvCell* cells [[buffer(12)]],
                      device const WvMiss* misses [[buffer(14)]], uint tid [[thread_position_in_grid]]) {
    if (tid >= wv_n(h.l[r].miss, h.mmax)) return;
    cells[misses[tid].cell].child = misses[misses[tid].rep].node;
}

inline float2 wv_cell(device const WvCell* cells, device const float2* bounds, uint strip, uint t) {
    WvCell o = cells[strip + t];
    float g = o.gain;
    if (o.child == NONE) return float2(g, g);
    if (o.child >= LATER) return float2(-1000, 1000);
    return bounds[o.child] + g;
}
// (and what it is likely to be: `ests`, what our guess there comes to as far as is known, and theirs. Ours can hope for as much as
// theirs lets it have, and theirs for as little as ours has. Where nobody has tried yet a side hopes for as much as it needs, `goal`
// (theirs, ours), and no more: so no turn is given up that nobody has tried, and none is taken for what is not known of it.)
inline float2 wv_likely(device const WvCell* cells, device const float2* bounds, device const float2* ests, float2 goal, uint at) {
    WvCell o = cells[at];
    if (o.child == LATER) o = cells[at - o.where];
    float g = o.gain;
    if (o.child == NONE) return g;
    if (o.child >= LATER) return g;
    float2 e = ests[o.child];
    if (untried(e.x)) e.x = goal.x - g;
    if (untried(e.y)) e.y = goal.y - g;
    return clamp(e, bounds[o.child].x, bounds[o.child].y) + g;
}
inline void wv_ask(device WvAsk* asks, device WvHead& h, device uint* asked, device const WvCell* cells, uint r, uint strip, uint t, float a, float b) {
    WvCell o = cells[strip + t];
    if (o.child >= LATER) return;
    a = clamp(a - o.gain, -FULL, FULL);
    b = clamp(b - o.gain, -FULL, FULL);
    device WvAsk& q = asks[o.child];
    atomic_fetch_min_explicit(&q.a, (int)floor(a * 65536), memory_order_relaxed);
    atomic_fetch_max_explicit(&q.b, (int)ceil(b * 65536), memory_order_relaxed);
    if (atomic_exchange_explicit(&q.wave, h.turn, memory_order_relaxed) == h.turn) return;
    uint i = wv_add(h.l[r - 1].asked, 1);
    if (i < h.lmax) {
        asked[(r - 1) * h.lmax + i] = o.child;
    } else {
        atomic_fetch_or_explicit(&h.full, 16, memory_order_relaxed);
    }
}

// ---- a side's best mix of its guess against every turn of the other
//
// A group for a position. All cells there are of the guess are used: the linear program has a row for each guessed turn and
// a column for each turn of the other side, but only those columns that a mix fails against are put in, a lane each (the
// simplex, column by column; a column comes in with the solution so far). What a mix holds is then taken over all turns.
#define WCOLS 30
struct WvMix {
    float p[WG];        // the mix, all of it 1
    float holds;        // the least it gets
    uint reply[WG];     // the turns of the other side it is held down by, and more that hold it down as much
    float weight[WG];   // and how much of each of the first `duals` the other side needs to hold it there
    int replies, duals;
};
inline float wv_est(device const WvCell* cells, device const float2* bounds, device const float2* ests, float2 goal, uint at, int z) {
    const float2 v = wv_likely(cells, bounds, ests, goal, at);
    return z == 0 ? v.y : v.x;
}
inline float wv_side(device const WvCell* cells, device const float2* bounds, device const float2* ests, float2 goal, uint at, float sign) {
    const float2 v = wv_likely(cells, bounds, ests, goal, at);
    return sign > 0 ? v.y : -v.x;
}
inline void wv_best(thread WvMix& out, thread const uint* strip, int n, uint many, float sign, float tol, device const WvCell* cells, device const float2* bounds,
                    device const float2* ests, float2 goal, threadgroup float* shared, uint lane, thread int& steps) {
    // the least of every row alone, and where it is
    float least[WG], low = INFINITY, top = -INFINITY;
    uint where[WG];
    for (int i = 0; i < n; i++) {
        float v = INFINITY, w = -INFINITY;
        uint at = 0;
        for (uint k = lane; k < many; k += 32) {
            float e = wv_side(cells, bounds, ests, goal, strip[i] + k, sign);
            if (e < v) {
                v = e;
                at = k;
            }
            w = max(w, e);
        }
        least[i] = simd_min(v);
        where[i] = simd_min(v == least[i] ? at : 0xFFFFFFFFu);
        low = min(low, least[i]);
        top = max(top, simd_max(w));
    }
    int best = 0;
    for (int i = 1; i < n; i++) best = least[i] > least[best] ? i : best;
    for (int i = 0; i < WG; i++) out.p[i] = 0;
    out.p[best] = 1;
    out.holds = least[best];
    out.reply[0] = where[best];
    out.replies = out.duals = 1;
    out.weight[0] = 1;
    steps = 0;
    if (n == 1 || top - low < 1e-6f) return;
    // (every number of the table 1 to 2)
    const float scale = 1.0f / (top - low);
    // each lane a column: whose (below SLACK a turn of the other side, else a row's own), and its numbers, the goal's last
    constexpr uint SLACK = 0x10000, FREE = 0xFFFFFFFF;
    float c[WG + 1];
    uint who = FREE, row[WG];
    int cols = 0;
    for (int i = 0; i < n; i++) {
        row[i] = SLACK + i;
        bool had = false;
        for (int j = 0; j < i; j++) had = had || where[j] == where[i];
        if (had) continue;
        if ((int)lane == cols) who = where[i];
        cols++;
    }
    if (who != FREE) {
        for (int i = 0; i < n; i++) c[i] = (wv_side(cells, bounds, ests, goal, strip[i] + who, sign) - low) * scale + 1.0f;
        c[n] = -1.0f;
    } else {
        for (int i = 0; i <= n; i++) c[i] = 0;
    }
    // (two for the right side: one nudged so that no two rows give way at once, and the true one)
    if (lane == 30) for (int i = 0; i < n; i++) c[i] = 1.0f + 1e-5f * fract(i * 0.6180340f + 0.1f);
    if (lane == 31) for (int i = 0; i < n; i++) c[i] = 1.0f;
    for (int round = 0; round < 24; round++) {
        for (int go = 0; go < 48; go++) {
            float mine = who != FREE && lane < 30 ? c[n] : 0.0f, m = simd_min(mine);
            if (m >= -1e-6f) break;
            uint b = simd_min(mine == m ? lane : 99u);
            if (lane == b) for (int i = 0; i <= n; i++) shared[i] = c[i];
            simdgroup_barrier(mem_flags::mem_threadgroup);
            int a = -1;
            if (lane == 30) {
                float ratio = INFINITY;
                for (int i = 0; i < n; i++) {
                    if (shared[i] <= 1e-5f) continue;
                    float k = max(c[i], 0.0f) / shared[i];
                    if (k < ratio) {
                        ratio = k;
                        a = i;
                    }
                }
            }
            a = simd_broadcast(a, 30);
            if (a < 0) break;
            steps++;
            const float inv = 1.0f / shared[a];
            uint left = row[a];
            row[a] = simd_broadcast_first(simd_max(lane == b ? who : 0u));
            if (lane == b) {
                who = left;
                for (int i = 0; i <= n; i++) c[i] = -shared[i] * inv;
                c[a] = inv;
            } else {
                const float x = c[a] * inv;
                for (int i = 0; i <= n; i++) c[i] = fma(-shared[i], x, c[i]);
                c[a] = x;
            }
            simdgroup_barrier(mem_flags::mem_threadgroup);
        }
        // the mix: what the goal's row has under the rows' own
        float p[WG], sum = 0;
        for (int i = 0; i < n; i++) {
            float v = simd_max(who == SLACK + (uint)i && lane < 30 ? c[n] : 0.0f);
            p[i] = v > 1e-6f ? v : 0.0f;
            sum += p[i];
        }
        if (!(sum > 0)) return;
        for (int i = 0; i < n; i++) p[i] /= sum;
        float worst = INFINITY;
        uint at = 0;
        for (uint k = lane; k < many; k += 32) {
            float v = 0;
            for (int i = 0; i < n; i++) {
                if (p[i] != 0) v += p[i] * wv_side(cells, bounds, ests, goal, strip[i] + k, sign);
            }
            if (v < worst) {
                worst = v;
                at = k;
            }
        }
        const float w = simd_min(worst);
        const uint add = simd_min(worst == w ? at : 0xFFFFFFFFu);
        if (w >= out.holds) {
            for (int i = 0; i < n; i++) out.p[i] = p[i];
            out.holds = w;
        }
        // (and who holds it down: of the last round, whatever the mix is taken from; with these the other side can hold as much)
        int l = 0;
        for (int i = 0; i < n; i++) {
            float q = simd_broadcast(c[i], 31);
            if (row[i] >= SLACK || q <= 1e-5f) continue;
            out.weight[l] = q;
            out.reply[l++] = row[i];
        }
        out.replies = out.duals = l;
        const float value = low + (1.0f / sum - 1.0f) / scale;
        if (w >= value - tol) return;
        // one more column
        float x[WG];
        for (int i = 0; i < n; i++) x[i] = (wv_side(cells, bounds, ests, goal, strip[i] + add, sign) - low) * scale + 1.0f;
        uint to = cols;
        if (cols < WCOLS) {
            cols++;
        } else {
            // (in place of the one that is farthest from any use)
            float use = who < SLACK && lane < 30 ? c[n] : -1.0f, most = simd_max(use);
            if (most < 0) return;
            to = simd_min(use == most ? lane : 99u);
        }
        float fresh[WG + 1];
        const bool own = who != FREE && who >= SLACK && lane < 30;
        const float f = own ? x[who - SLACK] : 0.0f;
        for (int i = 0; i <= n; i++) {
            fresh[i] = simd_sum(f * c[i]);
            if (i < n && row[i] >= SLACK) fresh[i] += x[row[i] - SLACK];
        }
        fresh[n] -= 1.0f;
        if (lane == to) {
            who = add;
            for (int i = 0; i <= n; i++) c[i] = fresh[i];
        }
    }
}

// ---- what a game asks of those after it, and the turns that hold each side's guess down
kernel void wave_ask(constant uint& r [[buffer(25)]], device WvHead& h [[buffer(26)]], device WvNode* nodes [[buffer(6)]],
                     device const float2* bounds [[buffer(7)]], device WvAsk* asks [[buffer(8)]], device WvCell* cells [[buffer(12)]],
                     device uint* asked [[buffer(16)]], device const uint* act [[buffer(17)]], device float2* ests [[buffer(18)]],
                     device float* mixes [[buffer(19)]], device const uint* turns [[buffer(13)]], device const WvStrip* strips [[buffer(11)]], device WvAims* aims [[buffer(27)]], device uint* extras [[buffer(29)]], uint tid [[threadgroup_position_in_grid]], uint lane [[thread_index_in_simdgroup]]) {
    threadgroup float shared[WG + 1];
    if (tid >= h.l[r].each[0]) return;
    uint place = h.l[r].act_from + tid, id = act[place];
    device WvNode& q = nodes[id];
    const float eps = wv_eps(h, r), less = wv_eps(h, r - 1);
    const uint work = q.made;
    const float2 aims2 = float2(q.a, q.b);
    uint firm[2] = {q.firm[0], q.firm[1]};
    // Where both sides' guesses have the same pair of turns, what one has played the other knows.
    for (int z = 0; z < 2; z++) {
        const int y = 1 - z;
        const uint few = q.few[y];
        uint col[WG];          // (where our guessed turns are in their strips)
        for (int i = 0; i < q.n[z]; i++) {
            const uint t = q.on[z][i];
            uint at = t < q.few[z] ? t : 0xFFFFFFFF;
            for (uint k = lane; k < q.xdone[z] && t >= q.few[z] && at == 0xFFFFFFFF; k += 32) at = (extras[q.xat[z] + k] & XSHOT) == t ? q.few[z] + k : at;
            col[i] = (q.fresh[z] >> i) & 1 ? 0xFFFFFFFF : simd_min(at);
        }
        for (uint k = few + lane; k < few + q.xdone[y]; k += 32) {
            const uint t = extras[q.xat[y] + k - few] & XSHOT;
            int j = q.n[y] - 1;
            while (j >= 0 && (q.on[y][j] != t || ((q.fresh[y] >> j) & 1) != 0)) j--;
            for (int i = 0; i < q.n[z] && j >= 0; i++) {
                if (col[i] == 0xFFFFFFFF) continue;
                device WvCell& to = cells[strips[q.strip[z][i]].at + k];
                if (to.child != LATER) continue;
                WvCell o = cells[strips[q.strip[y][j]].at + col[i]];
                if (o.child != NONE && o.child >= LATER) continue;
                o.turn = t;
                to = o;
            }
        }
        simdgroup_barrier(mem_flags::mem_device);
    }
    // A shot in the air does its side no harm: so where the gun was used without one it is worth no more to that side than after any
    // of its shots that is known, whatever was guessed when it was met.
    for (int z = 0; z < 2; z++) {
        const uint few = q.few[1 - z];
        device const uint* list = turns + q.list[1 - z];
        for (uint k = few + lane; k < few + q.xdone[1 - z]; k += 32) {
            const uint body = list[extras[q.xat[1 - z] + k - few] & XSHOT] & 31;
            uint col = few;
            while (col > 0 && list[col - 1] != (body | 4 << 5)) col--;
            for (int i = 0; i < q.n[z] && col > 0; i++) {
                if ((q.fresh[z] >> i) & 1) continue;
                const uint at = strips[q.strip[z][i]].at;
                const WvCell g = cells[at + col - 1], o = cells[at + k];
                if (g.child >= LATER || (o.child != NONE && o.child >= LATER)) continue;     // (NONE: exactly its gain)
                const float2 v = bounds[g.child], e = ests[g.child];
                const float2 raw = o.child == NONE ? float2(0) : ests[o.child], is = wv_likely(cells, bounds, ests, aims2, at + k) - g.gain;
                float2 to = e;
                if (!untried(raw.x)) to.x = z == 0 ? max(e.x, is.x) : min(e.x, is.x);
                if (!untried(raw.y)) to.y = z == 0 ? max(e.y, is.y) : min(e.y, is.y);
                if (z == 1 && untried(e.x)) to.x = e.x;
                if (z == 0 && untried(e.y)) to.y = e.y;
                // (ours has no more than theirs lets it have)
                if (!untried(to.x) && !untried(to.y) && to.x > to.y) to = z == 0 ? to.x : to.y;
                if (!untried(to.x)) to.x = clamp(to.x, v.x, v.y);
                if (!untried(to.y)) to.y = clamp(to.y, v.x, v.y);
                if (any(to != e)) ests[g.child] = to;
            }
        }
    }
    simdgroup_barrier(mem_flags::mem_device);
    WvMix mix[2];
    for (int z = 0; z < 2; z++) {
        for (int i = 0; i < WG; i++) mix[z].p[i] = 0;
        mix[z].replies = 0;
        if (!((work >> (1 + z)) & 1)) continue;
        const float sign = z == 0 ? 1.0f : -1.0f;
        const int n = q.n[z];
        const uint few = q.few[1 - z], many = few + q.nx[1 - z];
        device uint* ex = extras + q.xat[1 - z];
        uint strip[WG];
        for (int i = 0; i < n; i++) strip[i] = strips[q.strip[z][i]].at;
        int steps = 0;
        // The mix there was stays as long as it does for what is asked, or this one does not seem better: what was proven for it is
        // not lost.
        const float cap = z == 0 ? q.b : -q.a;
        float was = INFINITY, sum = 0;
        for (int i = 0; i < n; i++) sum += q.mix[z][i];
        if (sum > 0) {
            for (uint k = lane; k < many; k += 32) {
                float v = 0;
                for (int i = 0; i < n; i++) {
                    if (q.mix[z][i] != 0) v += q.mix[z][i] * wv_side(cells, bounds, ests, aims2, strip[i] + k, sign);
                }
                was = min(was, v / sum);
            }
            was = simd_min(was);
        }
        mix[z].duals = 0;
        if (sum == 0 || was < cap - 0.125f * eps) wv_best(mix[z], strip, n, many, sign, 0.1f * h.eps, cells, bounds, ests, aims2, shared, lane, steps);
        if (sum > 0 && (was >= cap - 0.125f * eps || was >= mix[z].holds - 0.25f * eps)) {
            for (int i = 0; i < WG; i++) mix[z].p[i] = q.mix[z][i];
            mix[z].holds = was;
            firm[z] = min(firm[z] + 1, 12u);
        } else {
            firm[z] = 0;
        }
        if (lane == 0) {
            atomic_fetch_add_explicit(&h.games, 1, memory_order_relaxed);
            atomic_fetch_add_explicit(&h.steps, steps, memory_order_relaxed);
        }
        // Of the other side's turns many can be as good as each other against the mix; which is good against all else only shows
        // when it is tried. So more than one is, those first that are good against the other guessed turns too.
        if (h.tries > 0 && mix[z].holds < (z == 0 ? q.b : -q.a) - eps) {
            float score = INFINITY;
            uint at = 0;
            for (uint k = lane; k < many; k += 32) {
                float is = 0, sum = 0;
                for (int i = 0; i < n; i++) {
                    float e = wv_side(cells, bounds, ests, aims2, strip[i] + k, sign);
                    is += mix[z].p[i] * e;
                    sum += e;
                }
                if (is > mix[z].holds + eps) continue;
                float mine = sum / n + 1e-3f * fract((k + 1) * 0.6180340f + q.now * 0.7548777f);
                if (mine < score) {
                    score = mine;
                    at = k;
                }
            }
            for (uint t = 0; t < h.tries && mix[z].replies < WG; t++) {
                float m = simd_min(score);
                if (m == INFINITY) break;
                uint l = simd_min(score == m ? lane : 99u);
                mix[z].reply[mix[z].replies++] = simd_broadcast_first(simd_max(lane == l ? at : 0u));
                if (lane == l) score = INFINITY;
            }
        }
        // (from here on places in the list)
        for (int i = 0; i < mix[z].replies; i++) {
            uint k = mix[z].reply[i];
            if (k >= few) {
                mix[z].reply[i] = ex[k - few] & XSHOT;
            }
        }
        const float goal = min(mix[z].holds, z == 0 ? q.b : -q.a);
        // (a mix that is new and does not do for what is asked: there are better turns to come, nothing is done for this one)
        const bool idle = firm[z] == 0 && mix[z].holds < (z == 0 ? q.b : -q.a) - eps && h.lazy != 0;
        if (lane == 0) aims[place * 2 + z].least = idle ? -INFINITY : goal - 0.7f * h.eps;
        if (r <= 2 || idle) continue;
        // what it seems to hold is to be proven, as far as it matters: each to be worth what it is likely to be,
        // less what there is to spare
        // The turns it has least to spare against come first, of those the ones the other side thinks of, and only a few at once: a
        // mix that fails does so against one of those, and what the others lead to need not be known then. Twice as many each time
        // it still stands.
        device const uint* list = turns + q.list[1 - z];
        float slack[(WX + 64) / 32 + 1], after[(WX + 64) / 32 + 1];
        for (uint k = lane; k < many; k += 32) {
            after[k / 32] = INFINITY;
            float lo = 0, is = 0;
            // (what is said about other shots takes more: `wave_aims`; and of the shots only those there is a use for)
            const bool full = k >= few ? (ex[k - few] & XFULL) != 0 : ((list[k] >> 5) & 7) == 4 && ((q.full[1 - z] >> (list[k] & 31)) & 1) != 0;
            if (k >= few && !full && ((q.now - (ex[k - few] >> XWAVE)) & 255) > 1) continue;
            bool there = true;
            for (int i = 0; i < n; i++) there = there && (mix[z].p[i] == 0 || cells[strip[i] + k].child != LATER);
            if (!there && !full) continue;
            for (int i = 0; i < n; i++) {
                float p = mix[z].p[i];
                if (p == 0 || cells[strip[i] + k].child == LATER) continue;
                float2 v = wv_cell(cells, bounds, strip[i], k);
                lo += p * (z == 0 ? v.x : -v.y);
                is += p * wv_side(cells, bounds, ests, aims2, strip[i] + k, sign);
            }
            if (lo >= (full ? is : goal) - eps) continue;
            slack[k / 32] = max(is - goal, 0.0f);
            const uint t = k < few ? k : ex[k - few] & XSHOT;
            const bool gun = k < few && ((list[k] >> 5) & 7) == 4;
            float off = 2;
            for (int j = 0; j < q.n[1 - z]; j++) {
                const uint o = q.on[1 - z][j];
                if (o == t || (gun && (list[o] & 255) == ((list[t] & 31) | 1 << 5))) off = min(off, q.mix[1 - z][j] > 0 ? 0.0f : 1.0f);
            }
            after[k / 32] = slack[k / 32] + off * eps;
        }
        const uint most = min(h.cols << firm[z], many);
        for (uint c = 0; c < most; c++) {
            float low = INFINITY;
            uint k = 0;
            for (uint j = lane; j < many; j += 32) {
                if (after[j / 32] >= low) continue;
                low = after[j / 32];
                k = j;
            }
            const float m = simd_min(low);
            if (m == INFINITY) break;
            if (lane != simd_min(low == m ? lane : 99u)) continue;
            after[k / 32] = INFINITY;
            const bool full = k >= few ? (ex[k - few] & XFULL) != 0 : ((list[k] >> 5) & 7) == 4 && ((q.full[1 - z] >> (list[k] & 31)) & 1) != 0;
            const float spare = full ? 0.0f : slack[k / 32];
            for (int i = 0; i < n; i++) {
                if (mix[z].p[i] == 0 || cells[strip[i] + k].child == LATER) continue;
                float2 v = wv_cell(cells, bounds, strip[i], k);
                if (v.y - v.x <= less) continue;
                float e = wv_est(cells, bounds, ests, aims2, strip[i] + k, z);
                if (z == 0) {
                    float need = max(e - spare, v.x);
                    if (v.x < need - less) wv_ask(asks, h, asked, cells, r, strip[i], k, need - 2 * less, need);
                } else {
                    float need = min(e + spare, v.y);
                    if (v.y > need + less) wv_ask(asks, h, asked, cells, r, strip[i], k, need, need + 2 * less);
                }
            }
        }
    }
    // What answers those that hold a side down: of its own turns the best against that mix of the other side's (whose own guess may
    // be content with less). All of them have to be guessed turns of the other side with their cells there.
    int answers[2] = {0, 0};
    bool rated[2] = {false, false};
    uint answer[2][3];
    for (int z = 0; z < 2; z++) {
        const int y = 1 - z;
        if (!((work >> (1 + z)) & 1) || mix[z].duals == 0 || mix[z].holds >= (z == 0 ? q.b : -q.a) - eps) continue;
        uint at[WG];
        float held[WG];       // (how much of each of the other's guessed turns holds it down)
        for (int i = 0; i < WG; i++) held[i] = 0;
        bool all_there = true;
        for (int i = 0; i < mix[z].duals && all_there; i++) {
            device const uint* list = turns + q.list[y];
            const uint t = mix[z].reply[i];
            const bool any = ((list[t] >> 5) & 7) == 4;
            int k = q.n[y] - 1;
            while (k >= 0 && (((q.fresh[y] >> k) & 1) != 0 || !(any ? (list[q.on[y][k]] & 255) == ((list[t] & 31) | 1 << 5) : q.on[y][k] == t))) k--;
            all_there = k >= 0;
            if (k >= 0) {
                at[i] = strips[q.strip[y][k]].at;
                held[k] += mix[z].weight[i];
            }
        }
        if (!all_there) continue;
        device const uint* list = turns + q.list[z];
        const uint few = q.few[z];
        // (all its shots are rated against those: `wave_shots`)
        rated[z] = q.nt[z] > few;
        for (int i = 0; i < WG && lane == 0; i++) mixes[(h.lmax + place) * 2 * WG + z * WG + i] = held[i];
        float sum = 0, best = -INFINITY;
        for (int i = 0; i < mix[z].duals; i++) sum += mix[z].weight[i];
        uint who = 0;
        for (uint k = lane; k < few + q.xdone[z]; k += 32) {
            float v = 0;
            for (int i = 0; i < mix[z].duals; i++) v += mix[z].weight[i] * wv_side(cells, bounds, ests, aims2, at[i] + k, z == 0 ? 1.0f : -1.0f);
            v /= sum;
            const uint t = k < few ? k : extras[q.xat[z] + k - few] & XSHOT;
            bool has = false;
            for (int i = 0; i < q.n[z]; i++) has = has || q.on[z][i] == t;
            if (has || v <= mix[z].holds + 0.1f * eps || v <= best) continue;
            best = v;
            who = t;
        }
        while (answers[z] < 3) {
            const float m = simd_max(best);
            if (m == -INFINITY) break;
            const uint l = simd_min(best == m ? lane : 99u);
            uint t = simd_max(lane == l ? who : 0u);
            if (lane == l) best = -INFINITY;
            if (((list[t] >> 5) & 7) == 4) {
                // (what all shots of that body do at least; is it so much?)
                for (int i = 0; i < mix[z].duals && r > 2 && lane == 0; i++) {
                    const float2 v = wv_cell(cells, bounds, at[i], t);
                    const float e = wv_est(cells, bounds, ests, aims2, at[i] + t, z);
                    if (v.y - v.x <= less) continue;
                    if (z == 0 && v.x < e - less) wv_ask(asks, h, asked, cells, r, at[i], t, e - 2 * less, e);
                    if (z == 1 && v.y > e + less) wv_ask(asks, h, asked, cells, r, at[i], t, e, e + 2 * less);
                }
                continue;
            }
            answer[z][answers[z]++] = t;
        }
        if (lane == 0) aims[place * 2 + z].answers = answers[z];
    }
    // (what all shots of a body have in common is no turn of its own: a shot of that body in its place)
    for (int z = 0; z < 2; z++) {
        for (int i = 0; i < mix[z].replies; i++) {
            device const uint* list = turns + q.list[1 - z];
            uint t = list[mix[z].reply[i]];
            if (((t >> 5) & 7) != 4) continue;
            uint at = 0xFFFFFFFF;
            for (uint k = lane; k < q.nt[1 - z] && at == 0xFFFFFFFF; k += 32) {
                if ((list[k] & 255) == ((t & 31) | 1 << 5)) at = k;
            }
            mix[z].reply[i] = simd_min(at);
        }
    }
    if (lane != 0) return;
    for (int z = 0; z < 2; z++) {
        aims[place * 2 + z].rated = rated[z] ? 1 : 0;
        if ((work >> (1 + z)) & 1) q.hope[z] = z == 0 ? mix[z].holds : -mix[z].holds;
        q.firm[z] = firm[z];
        for (int i = 0; i < WG; i++) {
            mixes[place * 2 * WG + z * WG + i] = mix[z].p[i];
            if ((work >> (1 + z)) & 1) q.mix[z][i] = mix[z].p[i];
            if (mix[z].p[i] > 0) q.used[z][i] = q.now & 255;
        }
    }
    for (int z = 0; z < 2; z++) {
        for (int i = 0; i < mix[z].replies; i++) wv_new(q, 1 - z, mix[z].reply[i], mix[1 - z].p, q.now);
        for (int i = 0; i < answers[z]; i++) wv_new(q, z, answer[z][i], mix[z].p, q.now);
    }
}

// ---- and back up: what the mixes hold now, for sure and likely
kernel void wave_worth(constant uint& r [[buffer(25)]], device WvHead& h [[buffer(26)]], device WvNode* nodes [[buffer(6)]],
                       device float2* bounds [[buffer(7)]], device const WvCell* cells [[buffer(12)]], device const uint* act [[buffer(17)]],
                       device float2* ests [[buffer(18)]], device const float* mixes [[buffer(19)]], device const WvStrip* strips [[buffer(11)]],
                       device WvAims* aims [[buffer(27)]], device WvJob* jobs [[buffer(8)]], device Chance* fields [[buffer(28)]], device const uint* extras [[buffer(29)]], uint tid [[threadgroup_position_in_grid]], uint lane [[thread_index_in_simdgroup]]) {
    if (tid >= h.l[r].each[0]) return;
    uint place = h.l[r].act_from + tid, id = act[place];
    device WvNode& q = nodes[id];
    float2 out = bounds[id];
    float2 is = ests[id];
    for (int z = 0; z < 2; z++) {
        if (!((q.made >> (1 + z)) & 1)) continue;
        float p[WG], whole = 0;
        for (int i = 0; i < WG; i++) {
            p[i] = mixes[place * 2 * WG + z * WG + i];
            whole += p[i];
        }
        float sure = INFINITY, likely = INFINITY;
        uint strip[WG];
        for (int i = 0; i < WG; i++) strip[i] = p[i] == 0 ? 0 : strips[q.strip[z][i]].at;
        // (the other's shots are all in `aims`)
        const uint few = q.few[1 - z];
        for (uint k = lane; k < few; k += 32) {
            float s = 0, size = 0, e = 0;
            for (int i = 0; i < WG; i++) {
                if (p[i] == 0) continue;
                float2 v = wv_cell(cells, bounds, strip[i], k);
                float a = z == 0 ? v.x : -v.y;
                s += p[i] * a;
                size += p[i] * abs(a);
                // (as far as is known: where nobody has tried nothing is)
                const WvCell o = cells[strip[i] + k];
                const float2 l = wv_likely(cells, bounds, ests, z == 0 ? float2(-1e7f, 0) : float2(0, 1e7f), strip[i] + k);
                const bool open = o.child < LATER && v.y - v.x > wv_eps(h, r - 1) && untried(z == 0 ? ests[o.child].x : ests[o.child].y);
                e += open ? -1e7f : p[i] * (z == 0 ? l.x : -l.y);
            }
            // (all that was rounded, taken against it)
            sure = min(sure, (s - (WG + 6) * 1.2e-7f * size) / whole);
            likely = min(likely, e / whole);
        }
        device const WvAims& all_else = aims[place * 2 + z];
        sure = min(simd_min(sure), all_else.least);
        likely = min(simd_min(likely), all_else.likely);
        // Better than what is known: then the chances are those of this mix.
        if (sure < (z == 0 ? out.x : -out.y) + 0.05f * wv_eps(h, r)) sure = -INFINITY;     // (not worth it)
        if (r < h.depth && sure > (z == 0 ? out.x : -out.y)) {
            // How far off it can be tick by tick, and the groups for the tiles in between.
            device const uint* ex = extras + q.xat[1 - z];
            int far[8], box[8];
            uint n = 0;
            for (int k = 1; k <= (int)r; k++) {
                int f = 0;
                for (uint j = lane; j < few + all_else.n; j += 32) {
                    if (j >= few && (ex[j - few] & XREST) == 0) continue;
                    for (int i = 0; i < WG; i++) {
                        if (p[i] == 0) continue;
                        const WvCell o = cells[strip[i] + j];
                        if (j >= few && o.child != NONE && o.child >= LATER) continue;
                        const int2 come = abs(wv_come(o.where, z));
                        f = max(f, max(come.x, come.y) + (k == 1 ? 0 : wv_far(o, z, k - 1, r - 1, fields, h)));
                    }
                }
                far[k] = simd_max(f);
                box[k] = min(max(far[k], (int)fl_side(fields, h, id, z)[(k - 1) * FT + FFAR]), FW / 2);
                n += ((2 * box[k] + 1) * (2 * box[k] + 1) + 31) / 32;
            }
            if (lane == 0) {
                uint at = atomic_fetch_add_explicit((device atomic_uint*)&h.plans[0], n, memory_order_relaxed);
                if (at + n > h.jmax) {
                    atomic_fetch_or_explicit(&h.full, 512, memory_order_relaxed);
                } else {
                    for (int k = 1; k <= (int)r; k++) for (int t = 0; t < (2 * box[k] + 1) * (2 * box[k] + 1); t += 32) {
                        jobs[at++] = WvJob{place * 2 + z, (uint)k << 8 | t / 32, 0, 0, (uint)box[k], (uint)far[k], 0, 0};
                    }
                }
            }
        }
        if (z == 0) {
            out.x = max(out.x, sure);
        } else {
            out.y = min(out.y, -sure);
        }
        if (z == 0) {
            is.x = likely < -0.5f * UNTRIED ? -UNTRIED : likely;
            if (!untried(is.x)) is.y = max(is.x, is.y);
        } else {
            is.y = likely < -0.5f * UNTRIED ? UNTRIED : -likely;
            if (!untried(is.y)) is.x = min(is.x, is.y);
        }
    }
    if (lane != 0) return;
    bounds[id] = out;
    ests[id] = float2(untried(is.x) ? is.x : clamp(is.x, out.x, out.y), untried(is.y) ? is.y : clamp(is.y, out.x, out.y));
}
#endif
