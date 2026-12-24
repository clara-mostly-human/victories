import re
p='field.metal'; s=open(p).read()
# ---- fl_plan -> one kernel, a thread a tile
a=s.index("// A side's floor has got better: the chances of the plan behind it"); b=s.index("// What a cell is worth to side `z`: for sure, and likely.")
plan='''// A side's floor has got better (`wave_worth`): the chances of the plan behind it, from the mix over its guessed turns. A group for each
// tick and 32 tiles, a thread a tile; the last one of a tick, with a single tile, works out how far off the plan can be too.
kernel void wave_plan(constant uint& r [[buffer(25)]], device WvHead& h [[buffer(26)]], device const WvNode* nodes [[buffer(6)]], device const WvJob* jobs [[buffer(8)]],
                      device const WvCell* cells [[buffer(12)]], device const uint* turns [[buffer(13)]], device const uint* act [[buffer(17)]],
                      device const float* mixes [[buffer(19)]], device const WvStrip* strips [[buffer(11)]], device const WvAims* aims [[buffer(27)]], device Chance* fields [[buffer(28)]],
                      device const WvState* states [[buffer(4)]], device const uint* extras [[buffer(29)]], uint tid [[threadgroup_position_in_grid]], uint lane [[thread_index_in_simdgroup]]) {
    threadgroup ushort rest[WX];           // the shots whose plans the floor rests on
    threadgroup short next[WX], head[32];  // and those by body
    if (tid >= h.plans[0] || tid >= h.jmax) return;
    const uint at = jobs[tid].place, place = at / 2, z = at & 1, id = act[place], k = jobs[tid].first >> 8, part = jobs[tid].first & 255;
    device const WvNode& q = nodes[id];
    const int pic = states[id].pic;
    float p[WG], whole = 0;
    uint strip[WG];
    for (int i = 0; i < WG; i++) {
        p[i] = mixes[place * 2 * WG + z * WG + i];
        whole += p[i];
        strip[i] = p[i] == 0 ? 0 : strips[q.strip[z][i]].at;
    }
    const uint few = q.few[1 - z], n = aims[at].n;
    device const uint* list = turns + q.list[1 - z];
    device const uint* ex = extras + q.xat[1 - z];
    uint many = 0;
    if (k > 1) {
        for (uint j = 0; j < n; j += 32) {
            const uint c = j + lane;
            const uint is = c < n && (ex[c] & XREST) != 0 ? 1 : 0;
            const uint to = many + simd_prefix_exclusive_sum(is);
            if (is) rest[to] = c;
            many += simd_sum(is);
        }
        simdgroup_barrier(mem_flags::mem_threadgroup);
        if (lane == 0) {
            for (int j = 0; j < 32; j++) head[j] = -1;
            for (int j = (int)many - 1; j >= 0; j--) {
                const uint body = list[ex[rest[j]] & XSHOT] & 31;
                next[j] = head[body];
                head[body] = j;
            }
        }
        simdgroup_barrier(mem_flags::mem_threadgroup);
    }
    device Chance* to = fl_side(fields, h, id, z) + (k - 1) * FT;
    if (part == FW * FW / 32) {
        int far = 0;
        for (uint j = lane; j < few + many; j += 32) {
            for (int i = 0; i < WG; i++) {
                if (p[i] == 0) continue;
                const WvCell o = cells[strip[i] + (j < few ? j : few + rest[j - few])];
                if (j >= few && o.child != NONE && o.child >= LATER) continue;
                const int2 come = abs(wv_come(o.where, z));
                far = max(far, max(come.x, come.y) + (k == 1 ? 0 : wv_far(o, z, k - 1, r - 1, fields, h)));
            }
        }
        far = simd_max(far);
        if (lane == 0) to[FFAR] = far;
    }
    const uint t = part * 32 + lane;
    if (t >= FW * FW) return;
    int2 v = int2((int)(t % FW) - FW / 2, (int)(t / FW) - FW / 2);
    v = turned_back(pic, v.x, v.y);
    float most = 0;
    for (uint j = 0; j < few; j++) {
        // (after a shot of a body: any plan there is for the shots of that body, for each guessed turn another maybe)
        const int first = k > 1 && ((list[j] >> 5) & 7) == 4 ? head[list[j] & 31] : -1;
        float w = 0;
        for (int i = 0; i < WG; i++) {
            if (p[i] == 0) continue;
            const WvCell o = cells[strip[i] + j];
            const int2 come = wv_come(o.where, z);
            if (k == 1) {
                w += all(come == v) && !((o.where >> (20 + z)) & 1) ? p[i] * ((o.where >> (23 - z)) & 1 ? TWICE : ONCE) : 0;
                continue;
            }
            int c = wv_chance(o, z, k - 1, r - 1, v - come, fields, h);
            for (int x = first; x >= 0 && c < TWICE; x = next[x]) {
                const WvCell a = cells[strip[i] + few + rest[x]];
                if (a.child != NONE && a.child >= LATER) continue;
                c = max(c, wv_chance(a, z, k - 1, r - 1, v - wv_come(a.where, z), fields, h));
            }
            w += p[i] * c;
        }
        most = max(most, w);
    }
    to[t] = (Chance)min(ceil(most / whole + 0.3f), (float)TWICE);
}

'''
s=s[:a]+plan+s[b:]
# ---- wave_aims -> wave_zero, wave_row, wave_shots, wave_tell
a=s.index("// ---- all shots at once: what those of the other side"); b=s.index("// ---- shots that hit in the tick they are fired")
old=s[a:b]
tail=old[old.index("        simdgroup_barrier(mem_flags::mem_device);\n        for (int k = lane; k < nx; k += 32) {\n            const uint v = atomic_load"):]
new='''// ---- all shots at once: what those of the other side that have no cells of their own can do to a side's mix
//
// All shots a body can fire lead to the same position but for the shot itself: that position is there (kind 4), with
// its floor and its chances. A thread a shot, 32 to a group, as many groups as a position has shots for (`wave_row` puts them on the
// list); `wave_tell` has the position's result from what the groups found.
kernel void wave_zero(device WvHead& h [[buffer(26)]], uint gid [[thread_position_in_grid]]) {
    if (gid != 0) return;
    h.jobs[0] = h.plans[0] = 0;
    h.jobs[1] = h.jobs[2] = h.plans[1] = h.plans[2] = 1;
}
kernel void wave_row(constant GWin* wins [[buffer(21)]], constant uint& r [[buffer(25)]], device WvHead& h [[buffer(26)]], device const WvState* states [[buffer(4)]],
                     device WvNode* nodes [[buffer(6)]], device WvJob* jobs [[buffer(8)]], device const uint* act [[buffer(17)]], device WvAims* aims [[buffer(27)]],
                     device atomic_uint* extras [[buffer(29)]], uint tid [[threadgroup_position_in_grid]], uint lane [[thread_index_in_simdgroup]]) {
    if (tid >= h.l[r].each[0]) return;
    const uint place = h.l[r].act_from + tid, id = act[place];
    device WvNode& q = nodes[id];
    const int gun = wins[states[id].world].gun_at;
    for (int z = 0; z < 2; z++) {
        if (!((q.made >> (1 + z)) & 1)) continue;
        device atomic_uint* ex = extras + q.xat[1 - z];
        for (uint k = lane; k < q.nx[1 - z]; k += 32) atomic_fetch_and_explicit(ex + k, ~(XNEED | XFULL | XREST | XUSED), memory_order_relaxed);
        if (lane != 0) continue;
        const uint few = q.few[1 - z], nt = q.nt[1 - z], n = gun >= 0 && nt > few ? (nt - few + 31) / 32 : 0;
        const uint at = n == 0 ? 0 : atomic_fetch_add_explicit((device atomic_uint*)&h.jobs[0], n, memory_order_relaxed);
        if (at + n > h.jmax) atomic_fetch_or_explicit(&h.full, 256, memory_order_relaxed);
        for (uint k = 0; k < n && at + k < h.jmax; k++) jobs[at + k] = WvJob{at + n > h.jmax ? 0xFFFFFFFF : place * 2 + z, k, INFINITY, INFINITY, 0, 0, 0, 0};
        aims[place * 2 + z].told = at;
        aims[place * 2 + z].n = n;
        q.full[1 - z] = 0;
    }
}
// The way of a shot in the ticks to come: the open tiles it crosses in each; how many ticks it is in the air, and the one whose way is not
// known (it counts as a hit).
struct Way {
    uchar n[8];
    uchar ticks, lost, none[6];
    char2 on[7][7];
};
inline void fl_way(thread const Ctx& c, thread const Win& W, Fl f, int r, thread Way& w) {
    w.ticks = w.lost = 0;
    for (int j = 0; j < r && w.ticks == j; j++) {
        int2 on[7];
        int n = 0;
        const int end = fl_tick(c, W, f, on, n);
        if (end == 2) {
            w.lost = j + 1;
            n = 0;
        }
        w.n[j] = n;
        for (int y = 0; y < n; y++) w.on[j][y] = char2(on[y]);
        w.ticks += end == 0 ? 1 : 100;
    }
    w.ticks = w.ticks >= 100 ? w.ticks - 99 : w.ticks;
}
#define WK 64   // other shots whose plans a group looks at
kernel void wave_shots(WV_WORLD, device const WvState* states [[buffer(4)]], device const WvNode* nodes [[buffer(6)]], device const float2* bounds [[buffer(7)]], device WvJob* jobs [[buffer(8)]],
                       device float* bites [[buffer(9)]], device const WvStrip* strips [[buffer(11)]], device const WvCell* cells [[buffer(12)]], device const uint* turns [[buffer(13)]],
                       device const uint* act [[buffer(17)]], device const float* mixes [[buffer(19)]], device const float* ests [[buffer(18)]], device const WvAims* aims [[buffer(27)]],
                       device Chance* fields [[buffer(28)]], device atomic_uint* extras [[buffer(29)]], uint tid [[threadgroup_position_in_grid]], uint lane [[thread_index_in_simdgroup]]) {
    threadgroup ushort mates[WK];   // the shots with cells of their own, of the bodies here
    threadgroup Way ways[WK];
    threadgroup short own[32];
    if (tid >= h.jobs[0] || tid >= h.jmax || jobs[tid].place == 0xFFFFFFFF) return;
    const uint at = jobs[tid].place, place = at / 2, z = at & 1;
    device const WvNode& q = nodes[act[place]];
    device const WvState& s = states[act[place]];
    WV_CTX(c, W, s.world)
    const int gun = W.w->gun_at, x = s.x, nx = q.nx[1 - z];
    const float goal = aims[at].least;
    const uint few = q.few[1 - z], nt = q.nt[1 - z], t = few + jobs[tid].first * 32 + lane;
    device atomic_uint* ex = extras + q.xat[1 - z];
    device const uint* list = turns + q.list[1 - z];
    const bool is_one = t < nt;
    const uint u = is_one ? list[t] : 0, body = u & 31;
    // the shots with cells of their own: this one maybe (then against some of the guessed turns), and those of the same bodies
    const uint bodies_here = simd_or(is_one ? 1u << body : 0u);
    own[lane] = -1;
    simdgroup_barrier(mem_flags::mem_threadgroup);
    int nm = 0;
    for (int k = lane; k - (int)lane < nx; k += 32) {
        uint take = 0;
        if (k < nx) {
            const uint o = atomic_load_explicit(ex + k, memory_order_relaxed) & XSHOT;
            if (o - few >= jobs[tid].first * 32 && o - few < jobs[tid].first * 32 + 32) own[(o - few) & 31] = k;
            take = (bodies_here >> (list[o] & 31)) & 1;
        }
        const int to = nm + simd_prefix_exclusive_sum(take);
        if (take && to < WK) mates[to] = k;
        nm = min(nm + (int)simd_sum(take), WK);
    }
    simdgroup_barrier(mem_flags::mem_threadgroup);
    const int self = is_one ? own[lane] : -1;
    float p[WG], sum = 0;
    uint strip[WG], left = 0;
    for (int i = 0; i < WG; i++) {
        p[i] = mixes[place * 2 * WG + z * WG + i];
        sum += p[i];
        strip[i] = p[i] == 0 ? 0 : strips[q.strip[z][i]].at;
        left |= p[i] == 0 ? 0 : 1u << i;
    }
    device const WvF& you = s.f[z == 0 ? 1 - x : x];
    const int plain = hit_damage(c.R->atk_damage[gun], c.R->armor), bounces = c.R->atk_bounces[gun];
    const int2 here = int2(s.f[z == 0 ? x : 1 - x].px, s.f[z == 0 ? x : 1 - x].py), there_at = int2(you.px, you.py);
    uint col = is_one ? few : 0;
    while (col > 0 && list[col - 1] != (body | 4 << 5)) col--;
    const bool fine_col = col > 0;
    col = fine_col ? col - 1 : 0;
    // (of the shots of others here: the column of their body)
    uint mate_col[WK / 32];
    for (int k = 0; k < WK / 32; k++) {
        mate_col[k] = 0;
        if (k * 32 + (int)lane >= nm) continue;
        const uint b = list[atomic_load_explicit(ex + mates[k * 32 + lane], memory_order_relaxed) & XSHOT] & 31;
        uint m = few;
        while (m > 0 && list[m - 1] != (b | 4 << 5)) m--;
        mate_col[k] = m > 0 ? m - 1 : 0;
    }
    // What there is to spare: a plan that takes no more is good enough, and the first such one is taken, so that few serve all.
    float spare = 0;
    for (int i = 0; i < WG && fine_col; i++) {
        if (p[i] != 0) spare += p[i] * fl_worth(cells[strip[i] + col], z, bounds, ests).y;
    }
    spare = max(spare / sum - goal, 0.0f);
    // `v`: what it comes to for sure, and likely: when all is proven that seems to be so
    float2 v = 0;
    short by[WG];
    bool there = true, plain_one = false;
    for (int i = 0; i < WG; i++) by[i] = -1;
    while (left != 0) {
        // Those guessed turns after which the shots are fired from the same tiles: their ways are the same.
        const int one = ctz(left);
        uint same = 0;
        const WvCell o1 = cells[strip[one] + col];
        for (uint l = left; l != 0; l &= l - 1) {
            const int i = ctz(l);
            const WvCell o = cells[strip[i] + col];
            const bool is = !fine_col || (((o.where ^ o1.where) >> (8 * (1 - z)) & 255) == 0 && ((o.moved ^ o1.moved) >> (8 * (1 - z)) & 255) == 0);
            same |= simd_all(is) ? 1u << i : 0;
        }
        left &= ~same;
        // (aimed from where its step took it, fired from where it was pushed to)
        Way mine;
        mine.ticks = mine.lost = 0;
        if (fine_col) {
            const int2 from = there_at + wv_come(o1.where, 1 - z), aim = int2((int)((u >> 8) & 255), (int)((u >> 16) & 255)) - 64 - there_at - wv_come(o1.moved, 1 - z);
            fl_way(c, W, Fl{from.x, from.y, aim.x, aim.y, 0, bounces}, (int)r, mine);
        }
        simdgroup_barrier(mem_flags::mem_threadgroup);
        for (int k = lane; k < nm; k += 32) {
            const uint w = list[atomic_load_explicit(ex + mates[k], memory_order_relaxed) & XSHOT];
            const WvCell m = cells[strip[one] + mate_col[k / 32]];
            const int2 from = there_at + wv_come(m.where, 1 - z), aim = int2((int)((w >> 8) & 255), (int)((w >> 16) & 255)) - 64 - there_at - wv_come(m.moved, 1 - z);
            Way of;
            fl_way(c, W, Fl{from.x, from.y, aim.x, aim.y, 0, bounces}, (int)r, of);
            ways[k] = of;
        }
        simdgroup_barrier(mem_flags::mem_threadgroup);
        if (!fine_col) continue;
        for (; same != 0; same &= same - 1) {
            const int i = ctz(same);
            const WvCell o = cells[strip[i] + col];
            const int2 me = here + wv_come(o.where, z);
            const bool dies = (o.where >> (26 + z)) & 1;
            float2 top = -INFINITY;
            int who = -1, tried = 0;
            float enough = INFINITY;
            // The shot is seen before the next tick: so any plan there is may answer it, the one for no shot (k = -1) or one made
            // for another shot of that body. Where that other one is too, it has been paid for.
            for (int k = -1; k < nm && tried < (r > 2 ? 32 : 8); k++) {
                WvCell a = o;
                const int e = k < 0 ? -1 : mates[k];
                if (e >= 0) {
                    if (e == self || (list[atomic_load_explicit(ex + e, memory_order_relaxed) & XSHOT] & 31) != body) continue;
                    a = cells[strip[i] + few + e];
                    if (a.gain != o.gain || (a.child != NONE && a.child >= LATER)) continue;
                }
                const float2 w = fl_worth(a, z, bounds, ests);
                // (another shot's plan only once it is one: before that nobody knows where it leads)
                if (w.y <= top.y || (e >= 0 && w.y - w.x > wv_eps(h, r))) continue;
                tried++;
                int hurt = 0;
                for (int j = 0; j < mine.ticks && hurt < TWICE; j++) {
                    if (mine.lost == j + 1) hurt = TWICE;
                    const int m = e >= 0 && j < ways[k].ticks ? ways[k].n[j] : 0;
                    for (int y = 0; y < mine.n[j]; y++) {
                        const char2 on = mine.on[j][y];
                        if (j == 0) {
                            if (all(int2(on) == me) && !((o.where >> (20 + z)) & 1)) hurt = (o.where >> (23 - z)) & 1 ? TWICE : ONCE;
                            continue;
                        }
                        bool paid = false;
                        for (int y2 = 0; y2 < m; y2++) paid = paid || all(on == ways[k].on[j][y2]);
                        if (!paid) hurt += wv_chance(a, z, j, (int)r - 1, int2(on) - me, fields, h);
                    }
                    if (j == 0 && hurt > 0) break;
                }
                const float is = min(hurt, TWICE) * (1.0f / ONCE);
                const float2 g = w - plain * is - (dies ? c.R->kill * min(is, 1.0f) : 0.0f);
                if (g.y > top.y || (g.y == top.y && g.x > top.x)) {
                    who = e;
                    top = g;
                }
                if (k < 0) enough = w.y - spare;
                if (top.y >= enough) break;
            }
            // (its own cell, if the plans there are do not do)
            if (self >= 0) {
                const WvCell a = cells[strip[i] + few + self];
                if (a.child == LATER) {
                    there = false;
                } else if (a.child == NONE || a.child < LATER) {
                    const float2 w = fl_worth(a, z, bounds, ests);
                    if (w.y > top.y || (w.y == top.y && w.x > top.x)) {
                        who = self;
                        top = w;
                    }
                }
            }
            v += p[i] * top;
            by[i] = who;
            plain_one = plain_one || who < 0;
        }
    }
    v = fine_col ? v / sum - 1e-4f : float2(-1000, INFINITY);
    const bool sure = v.x >= goal, fine = v.y >= goal;
    for (int i = 0; i < WG && fine_col; i++) {
        if (by[i] >= 0) atomic_fetch_or_explicit(ex + by[i], XREST | (fine ? XUSED : 0) | (fine && !sure ? XFULL : 0), memory_order_relaxed);
    }
    if (!fine && self >= 0) atomic_fetch_or_explicit(ex + self, XUSED | (there ? 0 : XNEED), memory_order_relaxed);
    if (is_one) bites[tid * 32 + lane] = !fine && self < 0 ? v.y : INFINITY;
    const float least = simd_min(is_one ? v.x : INFINITY), likely = simd_min(is_one && (fine || self >= 0) ? v.y : INFINITY);
    const uint bad = simd_sum(is_one && !fine ? 1u : 0u), near = simd_sum(is_one && !sure ? 1u : 0u), bodies = simd_or(is_one && fine && !sure && plain_one ? 1u << body : 0u);
    if (lane == 0) {
        device WvJob& j = jobs[tid];
        j.least = least;
        j.likely = likely;
        j.bites = bad;
        j.near = near;
        j.bodies = bodies;
    }
}
kernel void wave_tell(WV_WORLD, device const WvState* states [[buffer(4)]], device WvNode* nodes [[buffer(6)]], device const WvJob* jobs [[buffer(8)]], device const float* found [[buffer(9)]],
                      device const WvStrip* strips [[buffer(11)]], device const WvCell* cells [[buffer(12)]], device const uint* turns [[buffer(13)]],
                      device const uint* act [[buffer(17)]], device const float* mixes [[buffer(19)]], device WvAims* aims [[buffer(27)]],
                      device Chance* fields [[buffer(28)]], device atomic_uint* extras [[buffer(29)]], uint tid [[threadgroup_position_in_grid]], uint lane [[thread_index_in_simdgroup]]) {
    if (tid >= h.l[r].each[0]) return;
    uint place = h.l[r].act_from + tid;
    device WvNode& q = nodes[act[place]];
    device const WvState& s = states[act[place]];
    WV_CTX(c, W, s.world)
    const int gun = W.w->gun_at, x = s.x;
    for (int z = 0; z < 2; z++) {
        if (!((q.made >> (1 + z)) & 1)) continue;
        const float goal = aims[place * 2 + z].least;
        const uint few = q.few[1 - z], from_job = aims[place * 2 + z].told, n_jobs = aims[place * 2 + z].n;
        if (from_job + n_jobs > h.jmax) return;
        float least = INFINITY, bad = INFINITY, likely = INFINITY;
        uint worst = 0, bites = 0, near = 0, bodies = 0;
        const int nx = q.nx[1 - z];
        device atomic_uint* ex = extras + q.xat[1 - z];
        uint4 bite = 0;       // (this lane's shots that need cells of their own, by the round they come up in)
        for (uint k = lane; k < n_jobs; k += 32) {
            const WvJob j = jobs[from_job + k];
            least = min(least, j.least);
            likely = min(likely, j.likely);
            bites += j.bites;
            near += j.near;
            bodies |= j.bodies;
        }
        for (uint k = 0; k < n_jobs && few + 32 * k + lane < q.nt[1 - z]; k++) {
            const float v = found[(from_job + k) * 32 + lane];
            if (v == INFINITY || k >= 128) continue;
            if (r == 2) bite[k / 32] |= 1u << (k & 31);
            if (v < bad) {
                bad = v;
                worst = few + 32 * k + lane;
            }
        }
'''
new+=tail
s=s[:a]+new+s[b:]
s=s.replace('''struct WvAims {
    float least; ''','''struct WvJob {
    uint place, first;        // the place in `act` times 2, and the side; which 32 shots (in `wave_plan`: the tick, and which 32 tiles)
    float least, likely;
    uint bites, near, bodies, none;
};
struct WvAims {
    float least; ''')
open(p,'w').write(s)
def edit(p,subs):
    s=open(p).read()
    for a,b,*n in subs:
        n=n[0] if n else 1
        assert s.count(a)==n,(p,s.count(a),a[:90]); s=s.replace(a,b)
    open(p,'w').write(s)
s=open('wave2.metal').read()
a=s.index("            // (the shots whose plans it rests on)\n"); b=s.index("        if (z == 0) {\n            out.x = max(out.x, sure);")
s=s[:a]+'''            const uint n = r * (FW * FW / 32 + 1);
            const uint at = lane == 0 ? atomic_fetch_add_explicit((device atomic_uint*)&h.plans[0], n, memory_order_relaxed) : 0;
            if (lane == 0) {
                if (at + n > h.jmax) atomic_fetch_or_explicit(&h.full, 512, memory_order_relaxed);
                for (uint k = 0; k < n && at + n <= h.jmax; k++) jobs[at + k] = WvJob{place * 2 + z, (1 + k / (FW * FW / 32 + 1)) << 8 | k % (FW * FW / 32 + 1), 0, 0, 0, 0, 0, 0};
            }
        }
'''+s[b:]
s=s.replace("    threadgroup ushort rest[WX];\n    if (tid >= h.l[r].each[0]) return;\n    uint place = h.l[r].act_from + tid, id = act[place];\n    device WvNode& q = nodes[id];\n    float2 out","    if (tid >= h.l[r].each[0]) return;\n    uint place = h.l[r].act_from + tid, id = act[place];\n    device WvNode& q = nodes[id];\n    float2 out")
x="device const WvAims* aims [[buffer(27)]], device Chance* fields [[buffer(28)]], device const WvState* states [[buffer(4)]], device const uint* turns [[buffer(13)]], device const uint* extras [[buffer(29)]], uint tid"
assert s.count(x)==1; s=s.replace(x,"device const WvAims* aims [[buffer(27)]], device WvJob* jobs [[buffer(8)]], uint tid")
open('wave2.metal','w').write(s)
edit('wave.metal',[("    uint rosy, tell;        // (for trying out)\n","    uint rosy, tell;        // (for trying out)\n    uint jobs[3], plans[3], jmax;   // groups on the list, of `wave_shots` and `wave_plan`, and the room\n")])
edit('wave.rs',[("    rosy: u32,\n    tell: u32,\n}","    rosy: u32,\n    tell: u32,\n    jobs: [u32; 3],\n    plans: [u32; 3],\n    jmax: u32,\n}"),
("            rosy: std::env","            jmax: room.asked as u32 * JOBS as u32,\n            rosy: std::env"),
("        self.buf_of::<[u32; 8]>(0, V_AIMS, room.asked * 2);\n","        self.buf_of::<[u32; 8]>(0, V_AIMS, room.asked * 2);\n        self.buf_of::<[u32; 8]>(0, V_JOBS, room.asked * JOBS);\n        self.buf_of::<[f32; 32]>(0, V_FOUND, room.asked * JOBS);\n"),
("const V_EXTRAS: i32 = 84;\n","const V_EXTRAS: i32 = 84;\n/// groups for the shots of the positions worked on, and what was found for each shot; and room for them, for each position asked for\nconst V_JOBS: i32 = 85;\nconst V_FOUND: i32 = 86;\nconst JOBS: usize = 4;\n"),
("""        l.extend([kernel("wave_aims%"), as_told(112 * r + 96), kernel("wave_worth%"), as_told(112 * r + 96)]);""",
"""        l.extend([at_place(8), V_JOBS as u32, at_place(9), V_FOUND as u32]);
        let each = as_told(112 * r + 96);
        let told = |at: usize| as_told(at as u32);
        l.extend([kernel("wave_zero%"), 1, kernel("wave_row%"), each, kernel("wave_shots%"), told(std::mem::offset_of!(Head, jobs)), kernel("wave_tell%"), each, kernel("wave_worth%"), each]);
        l.extend([kernel("wave_plan%"), told(std::mem::offset_of!(Head, plans))]);"""),
("self.asked * (18 * 4 + 8 * GUESS + 32)","self.asked * (18 * 4 + 8 * GUESS + 64 + 160 * JOBS)"),
])
edit('last.rs',[('const KERNELS: [&str; 86]','const KERNELS: [&str; 90]'),('"wave_aims%", "wave_hits%",','"wave_hits%", "wave_zero%", "wave_row%", "wave_shots%", "wave_tell%", "wave_plan%",')])
