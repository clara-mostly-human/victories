#ifdef WAVE
// What all shots of the other side that have no cells of their own come to against a side's mix (`wave_aims`): the
// least this side has for sure against any of them (from its own side), and those that are worst.
#define WTELL 32
struct WvAims {
    float least;           // (before that: what the side's guess is to hold)
    uint n;
    ushort turn[WTELL];       // (places in the other side's list)
    uint bites, close;        // how many are under what is to be held, and by less than 0.5 hp
};

// ---- where a side's plan can be found
//
// For each position and side: how likely at most, whatever the other does, the plan behind its floor (their ceiling) stands on a
// tile when the shots of the tick 1, 2 .. from there fly. In 255ths, rounded up, FW x FW tiles around where it stands
// before, as its picture shows them. One more shot of the other side in the air costs that plan its damage times the sum along its
// path at most: against all that the other can do, so the floor less that much is a floor of the position with the shot.
#define FW 15
#define FT 228   // (FW * FW, and up to a whole number of words)
inline device uchar* fl_side(device uchar* fields, device const WvHead& h, uint n, int z) {
    if (n < h.nmid) return fields + (ulong)(2 * n + z) * h.fs;
    return fields + (ulong)2 * h.nmid * h.fs + (ulong)(2 * (h.nmax - 1 - n) + z) * FT;
}
inline int fl_tile(int2 v) { return any(abs(v) > FW / 2) ? -1 : (v.y + FW / 2) * FW + v.x + FW / 2; }
inline int2 wv_come(uint where, int z) {
    uint v = where >> (8 * z);
    return int2((int)(v & 15) - 8, (int)((v >> 4) & 15) - 8);
}
// of the position a cell leads to, with `d` ticks to go there: `v` from where side `z` stands
inline int wv_chance(WvCell o, int z, int k, int d, int2 v, device uchar* fields, device const WvHead& h) {
    if (k > d) return 0;
    if (o.child == NONE) {
        if ((o.where >> 25) & 1) return all(v == 0) ? 255 : 0;            // (nothing can happen: it stays)
        if ((o.where >> 24) & 1) return all(abs(v) <= 1) ? 255 : 0;       // (a last tick without a game: on one of these)
        return 0;
    }
    if (o.child >= WAITS) return 255;
    int t = fl_tile(turned((int)(o.where >> 16) & 7, v.x, v.y));
    if (t < 0) return 255;
    return fl_side(fields, h, o.child, z)[(k - 1) * FT + t];
}
// (what is known holds whatever is done there: for standing still, say, unless the other can push)
inline void fl_first(device uchar* fields, device const WvHead& h, uint n, int z, int d, bool pushes) {
    device uint* to = (device uint*)fl_side(fields, h, n, z);
    for (uint i = 0; i < h.fs / 4; i++) to[i] = pushes ? 0xFFFFFFFF : 0;
    if (!pushes) for (int i = 0; i < d; i++) ((device uchar*)to)[i * FT + (FW * FW) / 2] = 255;
}
// A side's floor has got better: the chances of the plan behind it, from the mix `p` (`whole` in all) over its guessed turns.
// 32 lanes together, `r` ticks to go here.
inline void fl_plan(device uchar* fields, device const WvHead& h, uint id, int z, int pic, int r, thread const float* p, float whole, thread const uint* strip, uint many,
                    device const WvCell* cells, uint lane) {
    device uchar* to = fl_side(fields, h, id, z);
    for (int k = 1; k <= r; k++) {
        for (uint t = lane; t < FW * FW; t += 32) {
            int2 v = int2((int)(t % FW) - FW / 2, (int)(t / FW) - FW / 2);
            v = turned_back(pic, v.x, v.y);
            float most = 0;
            for (uint j = 0; j < many; j++) {
                float w = 0;
                for (int i = 0; i < WG; i++) {
                    if (p[i] == 0) continue;
                    WvCell o = cells[strip[i] + j];
                    int2 come = wv_come(o.where, z);
                    if (k == 1) {
                        w += all(come == v) && !((o.where >> (20 + z)) & 1) ? p[i] * 255 : 0;
                    } else {
                        w += p[i] * wv_chance(o, z, k - 1, r - 1, v - come, fields, h);
                    }
                }
                most = max(most, w);
            }
            to[(k - 1) * FT + t] = (uchar)min(ceil(most / whole + 0.01f), 255.0f);
        }
    }
}

// ---- all shots at once: what those of the other side that have no cells of their own can do to a side's mix
//
// All shots a body can fire lead to the same position but for the shot itself: that position is there (kind 4), with
// its floor and its chances. A lane a shot.
kernel void wave_aims(WV_WORLD, device const WvState* states [[buffer(4)]], device const WvNode* nodes [[buffer(6)]], device const float2* bounds [[buffer(7)]],
                      device const WvStrip* strips [[buffer(11)]], device const WvCell* cells [[buffer(12)]], device const uint* turns [[buffer(13)]],
                      device const uint* act [[buffer(17)]], device const float* mixes [[buffer(19)]], device WvAims* aims [[buffer(27)]],
                      device uchar* fields [[buffer(28)]], uint tid [[threadgroup_position_in_grid]], uint lane [[thread_index_in_simdgroup]]) {
    if (tid >= h.l[r].each[0]) return;
    uint place = h.l[r].act_from + tid;
    device const WvNode& q = nodes[act[place]];
    device const WvState& s = states[act[place]];
    WV_CTX(c, W, s.world)
    const int gun = W.w->gun_at, x = s.x;
    for (int z = 0; z < 2; z++) {
        if (!((q.made >> (1 + z)) & 1)) continue;
        const float goal = aims[place * 2 + z].least;
        const uint few = q.few[1 - z], nt = q.nt[1 - z];
        float least = INFINITY, bad = INFINITY;
        uint worst = 0, bites = 0, near = 0;
        if (gun >= 0 && nt > few) {
            float p[WG], sum = 0;
            uint strip[WG];
            for (int i = 0; i < WG; i++) {
                p[i] = mixes[place * 2 * WG + z * WG + i];
                sum += p[i];
                strip[i] = p[i] == 0 ? 0 : strips[q.strip[z][i]].at;
            }
            device const WvF& you = s.f[z == 0 ? 1 - x : x];
            device const uint* list = turns + q.list[1 - z];
            // (a hit takes more with power, which it may still get)
            bool gets = false;
            for (int k = 0; k < c.R->n_pads; k++) {
                gets = gets || (c.R->pad_kind[k] != 0 && cheb(c.R->pad_x[k], c.R->pad_y[k], you.px, you.py) <= (int)r + 3 && (((s.pads >> k) & 1) != 0 || s.respawn[k] - s.tick < (int)r));
            }
            const int plain = hit_damage(c.R->atk_damage[gun], c.R->armor), more = powered(c, plain);
            for (uint t = few + lane; t < nt; t += 32) {
                bool own = false;
                for (int k = 0; k < q.nx[1 - z]; k++) own = own || q.x[1 - z][k] == t;
                if (own) continue;
                const uint u = list[t], body = u & 31;
                uint col = few;
                while (col > 0 && list[col - 1] != (body | 4 << 5)) col--;
                if (col == 0) {
                    least = -1000;
                    continue;
                }
                col--;
                float v = 0;
                for (int i = 0; i < WG; i++) {
                    if (p[i] == 0) continue;
                    WvCell o = cells[strip[i] + col];
                    float2 b = o.child == NONE ? float2(0) : o.child >= WAITS ? float2(-1000, 1000) : bounds[o.child];
                    float w = z == 0 ? b.x + o.gain : -(b.y + o.gain);
                    const int2 from = int2(you.px, you.py) + wv_come(o.where, 1 - z), me = int2(s.f[z == 0 ? x : 1 - x].px, s.f[z == 0 ? x : 1 - x].py) + wv_come(o.where, z);
                    const int hit = gets || ((o.where >> (23 - z)) & 1) ? more : plain;
                    const float dmg = ((o.where >> (26 + z)) & 1) ? hit + c.R->kill : hit;
                    // (aimed from where its step took it, fired from where it was pushed to)
                    const int2 aim = int2((int)((u >> 8) & 255), (int)((u >> 16) & 255)) - 64 - int2(you.px, you.py) - wv_come(o.moved, 1 - z);
                    Fl f = Fl{from.x, from.y, aim.x, aim.y, 0, c.R->atk_bounces[gun]};
                    int hurt = 0;
                    for (int k = 1; k <= (int)r && hurt < 255; k++) {
                        int2 on[7];
                        int n = 0, end = fl_tick(c, W, f, on, n);
                        if (end == 2) hurt = 255;
                        for (int j = 0; j < n; j++) {
                            if (k == 1) {
                                if (all(on[j] == me) && !((o.where >> (20 + z)) & 1)) hurt = 255;
                            } else {
                                hurt += wv_chance(o, z, k - 1, (int)r - 1, on[j] - me, fields, h);
                            }
                        }
                        if (end != 0) break;
                    }
                    v += p[i] * (w - dmg * min(hurt, 255) / 255.0f);
                }
                v = v / sum - 1e-4f;
                least = min(least, v);
                bites += v < goal;
                near += v < goal && v > goal - 0.5f;
                if (v < bad) {
                    bad = v;
                    worst = t;
                }
            }
        }
        least = simd_min(least);
        bites = simd_sum(bites);
        near = simd_sum(near);
        // the worst, of different bodies if there are such
        uint n = 0;
        ushort turn[WTELL] = {};
        const uint body = nt > few ? turns[q.list[1 - z] + min(worst, nt - 1u)] & 31 : 0;
        uint had = 0;
        for (int k = 0; k < WTELL; k++) {
            float m = simd_min(bad < goal ? bad + (((had >> body) & 1) ? 2.0f : 0.0f) : INFINITY);
            if (m == INFINITY) break;
            uint l = simd_min(bad < goal && bad + (((had >> body) & 1) ? 2.0f : 0.0f) == m ? lane : 99u);
            turn[n++] = (ushort)simd_max(lane == l ? worst : 0u);
            had |= 1u << simd_max(lane == l ? body : 0u);
            if (lane == l) bad = INFINITY;
        }
        if (lane == 0) {
            aims[place * 2 + z].least = least;
            aims[place * 2 + z].n = n;
            aims[place * 2 + z].bites = bites;
            aims[place * 2 + z].close = near;
            for (int k = 0; k < WTELL; k++) aims[place * 2 + z].turn[k] = turn[k];
        }
        simdgroup_barrier(mem_flags::mem_device);
    }
}

#endif
