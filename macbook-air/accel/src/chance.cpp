// chance FOLDER (a solved game as the waves left it, see race/wavetree.txt) [PLANS]: how many aims are settled by the tiles a plan uses, and by the chances
//   chance lasts FOLDER OUT: writes the last ticks as OUT/states.bin and world_x.bin (GState) for out/wave2
#include "chance.h"
#include <thread>
#include <functional>
#include <atomic>
#pragma pack(push, 1)
struct WvF { int16_t hp, state_end, outside, power; int8_t px, py, state, alive; uint8_t step, dash, cd[4]; };
struct WvP { int16_t dx, dy; int8_t ox, oy, px, py; uint8_t k, bounces, owner, attack; };
struct WvA { int16_t launched, explodes; int8_t px, py, ox, oy; uint8_t owner, attack; };
template <int WP> struct WvState { int16_t tick, zone; uint8_t n_proj, n_areas, world, x, pads, over; WvF f[2]; WvP p[WP]; WvA a[4]; int16_t respawn[8]; };
#pragma pack(pop)
static_assert(sizeof(WvF) == 18 && sizeof(WvP) == 12 && sizeof(WvA) == 10 && sizeof(WvState<8>) == 102 + 12 * 8);
struct Node { float a, b; uint32_t strip[2][24], list[2]; uint16_t nt[2], n[2]; uint32_t fresh[2]; uint16_t on[2][24]; uint8_t used[2][24]; uint32_t made; };
struct Cell { uint32_t child; int16_t gain; uint16_t turn; };
struct Plan { uint8_t n[2], body[2][7], odds[2][7]; };
// the row player's best mix against all columns (A >= 1): value, and the mix
static double lp(int m, int n, const vector<double>& A, double* mix) {
    vector<double> T((size_t)(m + 1) * (n + m + 1), 0); int W = n + m + 1; vector<int> base(m);
    for (int i = 0; i < m; i++) { for (int j = 0; j < n; j++) T[i * W + j] = A[i * n + j]; T[i * W + n + i] = 1; T[i * W + W - 1] = 1 + 1e-9 * (i + 1); base[i] = n + i; }
    double* z = &T[m * W]; for (int j = 0; j < n; j++) z[j] = -1;
    for (int step = 0; step < 2000; step++) {
        int q = -1; double best = -1e-9; for (int j = 0; j < W - 1; j++) if (z[j] < best) { best = z[j]; q = j; }
        if (q < 0) break; int p = -1; double r = 1e300; for (int i = 0; i < m; i++) if (T[i * W + q] > 1e-9) { double v = T[i * W + W - 1] / T[i * W + q]; if (v < r) { r = v; p = i; } }
        if (p < 0) break; double f = 1 / T[p * W + q]; for (int j = 0; j < W; j++) T[p * W + j] *= f;
        for (int i = 0; i <= m; i++) if (i != p) { double g = T[i * W + q]; if (g != 0) for (int j = 0; j < W; j++) T[i * W + j] -= g * T[p * W + j]; } base[p] = q;
    }
    double s = 0; for (int i = 0; i < m; i++) { mix[i] = std::max(0.0, z[n + i]); s += mix[i]; } for (int i = 0; i < m; i++) mix[i] /= s; double v = 1e300;
    for (int j = 0; j < n; j++) { double c = 0; for (int i = 0; i < m; i++) c += mix[i] * A[i * n + j]; v = std::min(v, c); } return v;
}
typedef WvState<TP_IN> St;
int main(int c, char** v) {
    if (c == 4 && !strcmp(v[1], "reqs")) {
        auto S = load<St>(string(v[2]) + "/states.bin"); FILE* f = fopen((string(v[3]) + "/states.bin").c_str(), "wb"), * g = fopen((string(v[3]) + "/world_x.bin").c_str(), "wb");
        auto R = load<int>(string(v[2]) + "/b00.bin");
        for (auto& s : S) {
            int o[368] = {0}; o[4] = s.tick; o[5] = s.n_proj; o[6] = s.n_areas; o[7] = 1; o[8] = s.zone; o[9] = s.over;
            for (int i = 0; i < 2; i++) { int* q = o + 14 + 17 * i; const WvF& a = s.f[i]; q[0] = a.px; q[1] = a.py; q[2] = a.hp; q[3] = a.state; q[4] = a.state_end; q[5] = a.step; q[6] = a.dash; q[7] = 0; for (int k = 0; k < 4; k++) q[8 + k] = a.cd[k]; q[12] = a.outside; q[13] = 0; q[14] = a.alive; q[15] = 0; q[16] = a.power == -32768 ? INT32_MIN : a.power; }
            for (int j = 0; j < s.n_proj; j++) { int* q = o + 48 + 16 * j; const WvP& a = s.p[j]; int w[16] = {0, a.owner, a.attack, a.ox, a.oy, a.ox + a.dx, a.oy + a.dy, a.k * R[22 + a.attack] * 1000, 1000000000, a.px, a.py, 0, 0, R[22 + a.attack], R[10 + a.attack], a.bounces}; memcpy(q, w, 64); }
            for (int j = 0; j < s.n_areas; j++) { int* q = o + 304 + 12 * j; const WvA& a = s.a[j]; int w[12] = {0, a.owner, a.attack, a.px, a.py, a.ox, a.oy, a.launched, a.explodes, R[34 + a.attack], R[10 + a.attack], R[38 + a.attack]}; memcpy(q, w, 48); }
            for (int k = 0; k < 8; k++) { o[352 + k] = s.pads >> k & 1; o[360 + k] = s.respawn[k]; }
            fwrite(o, 4, 368, f); uint32_t w = s.world | (uint32_t)s.x << 8; fwrite(&w, 4, 1, g);
        }
        fclose(f); fclose(g); auto N = load<Node>(string(v[2]) + "/nodes.bin"); auto C = load<Cell>(string(v[2]) + "/cells.bin"); auto T = load<uint32_t>(string(v[2]) + "/turns.bin");
        vector<uint32_t> q(4 * C.size(), 0); size_t used = 0;
        auto raw = [&](uint32_t t) { uint32_t b = t & 31, k = t >> 5 & 7, r = b >= 1 && b <= 8 ? 1 + b : b >= 9 ? (b - 9 + 2) << 4 : 0; if (k == 1 || k == 3) r |= (4 | (k == 1 ? 1u : 0u) << 3 | (t >> 8 & 255) << 6 | (t >> 16 & 255) << 14) << 8; if (k == 2) r |= (2u | 2u << 3) << 8; return r; };
        for (unsigned i = 0; i < S.size(); i++) if (N[i].made) for (int z = 0; z < 2; z++) for (int g = 0; g < N[i].n[z]; g++) if (!(N[i].fresh[z] >> g & 1)) for (int j = 0; j < N[i].nt[1 - z]; j++) { size_t at = N[i].strip[z][g] + j; uint32_t mine = raw(T[N[i].list[z] + N[i].on[z][g]]), other = raw(T[N[i].list[1 - z] + j]); int x = S[i].x, seat = z == 0 ? x : 1 - x; q[4 * at] = i; q[4 * at + 1 + seat] = mine; q[4 * at + 2 - seat] = other; q[4 * at + 3] = x << 8 | (uint32_t)S[i].world << 9; used++; }
        f = fopen((string(v[3]) + "/reqs.bin").c_str(), "wb"); fwrite(q.data(), 4, q.size(), f); fclose(f); for (size_t i = 0; i < q.size(); i += 4) for (int k = 1; k < 3; k++) if ((q[i + k] >> 8 & 7) == 2) q[i + k] &= 0xFF; f = fopen((string(v[3]) + "/reqs2.bin").c_str(), "wb"); fwrite(q.data(), 4, q.size(), f); fclose(f); printf("%zu states, %zu cells, %zu of them of a guess\n", S.size(), C.size(), used); return 0;
    }
    // ---- the measurement
    string d = v[1], raw = v[2]; int every = c > 3 ? atoi(v[3]) : 1;       // (raw: what out/wave2 left of the last ticks)
    auto R = load<int>(d + "/b00.bin"); auto W = load<uint8_t>(d + "/b01.bin"); auto N = load<Node>(d + "/nodes.bin"); auto C = load<Cell>(d + "/cells.bin");
    struct FC { float a, b; }; auto B = load<FC>(d + "/bounds.bin"), LB = load<FC>(d + "/lasts_bounds.bin"); auto T = load<uint32_t>(d + "/turns.bin"); auto S = load<St>(d + "/states.bin"), LS = load<St>(d + "/lasts_states.bin");
    unsigned nmax = atoi(getenv("NMAX")), nl = LS.size(); int depth = atoi(getenv("DEPTH")); size_t nn = S.size();
    // the last ticks' plans
    auto WT = load<uint32_t>(raw + "/waits.raw"); auto PL = load<Plan>(raw + "/plans.raw"); auto SD = load<uint64_t>(raw + "/stands.raw"); auto E = load<uint32_t>(raw + "/stand_ends.raw"); auto BO = load<uint32_t>(raw + "/bodies.raw"); auto LW = load<FC>(raw + "/worth.raw");
    Map m; m.legs = load<int8_t>(d + "/b24.bin"); m.wall = W.data(); m.w = R[69]; m.h = R[70]; const int A = m.w * m.h;
    for (auto& s : S) if (s.world != S[0].world) { printf("more than one world\n"); break; }
    auto EN = load<int8_t>(raw + "/ends.bin"), EB = load<int8_t>(raw + "/ends2.bin"), EP = load<int8_t>(raw + "/ends.bin.pow"); const bool BLUNT = getenv("BLUNT"); size_t late = 0; std::atomic<size_t> odd{0}, moved{0}; const int SY[8][4] = {{1, 0, 0, 1}, {-1, 0, 0, 1}, {1, 0, 0, -1}, {-1, 0, 0, -1}, {0, 1, 1, 0}, {0, -1, 1, 0}, {0, 1, -1, 0}, {0, -1, -1, 0}}; const int cx = R[71], cy = R[72];
    int8_t turned[8][1024]; bool okay[8]; for (int g = 0; g < 8; g++) { okay[g] = true; for (int t = 0; t < A; t++) { int x = t % m.w - cx, y = t / m.w - cy, X = SY[g][0] * x + SY[g][1] * y + cx, Y = SY[g][2] * x + SY[g][3] * y + cy; (void)turned; if (X < 0 || Y < 0 || X >= m.w || Y >= m.h || W[Y * m.w + X] != W[t]) okay[g] = false; } }
    printf("the map looks the same %d ways\n", (int)std::count(okay, okay + 8, true));
    size_t noplan = 0, given = 0; double off = 0;
    auto cell_state = [&](uint32_t ch) -> const St* { return ch == 0xFFFFFFFF ? nullptr : ch >= nmax - nl ? &LS[nmax - 1 - ch] : &S[ch]; };
    for (int z = 0; z < 2; z++) {
        // chances of standing on a tile at a tick, for the plan of side z's floor (its ceiling when z = 1), 255ths rounded up
        vector<uint8_t> LF((size_t)nl * A, 0);
        for (unsigned i = 0; i < nl; i++) {
            uint8_t* f = &LF[(size_t)i * A]; uint32_t at = WT[4 * i], slot = WT[4 * i + 3]; const Plan& p = PL[at]; const uint64_t* st = &SD[4 * slot]; const St& s = LS[i];
            if (z == 0) { double had = s.f[s.x].hp - s.f[1 - s.x].hp; off = std::max(off, (double)std::max(LB[i].a - (LW[i].b - had), (LW[i].a - had) - LB[i].b)); }
            if (p.n[z] == 255 || p.n[z] == 0) { noplan++; memset(f, 255, A); continue; } given++;
            int nb0 = st[1] >> 32 & 255, nb1 = st[1] >> 40 & 255; const uint32_t* e = &E[2 * (size_t)((uint32_t)st[1] - 1)]; const uint32_t* ob = &BO[4 * (size_t)((z == 0 ? st[3] : st[2]) & 0xFFFFFF)];
            const WvF& me = s.f[z == 0 ? s.x : 1 - s.x], & you = s.f[z == 0 ? 1 - s.x : s.x];
            for (int k = 0; k < p.n[z]; k++) {
                int b = p.body[z][k]; int on[1024] = {};
                for (int o = 0; o < (z == 0 ? nb1 : nb0); o++) {
                    uint32_t code = ob[4 * o]; if (you.state != 0 && ((code & 15) >= 2 || (code >> 4 & 15) >= 2 || code > 255)) continue; if ((code & 15) >= 2 && you.step) continue; if ((code >> 4 & 15) >= 2 && you.dash) continue; if (code > 255 && you.cd[2]) continue;
                    uint32_t w = e[2 * (z == 0 ? b * nb1 + o : o * nb1 + b) + z]; if (w >> 28 & 1) continue; int x = me.px + (int)(w >> 12 & 31) - 16, y = me.py + (int)(w >> 17 & 31) - 16; uint32_t v = e[2 * (z == 0 ? b * nb1 + o : o * nb1 + b) + 1 - z]; int pow = you.power != -32768 || (v >> 10 & 1) ? 3 : 2; late += pow == 3 && you.power == -32768; if (x >= 0 && y >= 0 && x < m.w && y < m.h) on[y * m.w + x] = std::max(on[y * m.w + x], pow);
                }
                for (int t = 0; t < A; t++) if (on[t]) f[t] = std::min(255, f[t] + (p.odds[z][k] * on[t] + 2) / 3);
            }
        }
        { FILE* rf = fopen((raw + "/rest.raw").c_str(), "rb"); if (rf) { fclose(rf); auto RS = load<uint8_t>(raw + "/rest.raw"); size_t same = 0, differ = 0, more = 0, none = 0; int worst = 0; for (unsigned i = 0; i < nl; i++) { const St& s = LS[i]; const WvF& me = s.f[z == 0 ? s.x : 1 - s.x]; const Plan& p = PL[WT[4 * i]]; if (p.n[z] == 0 || p.n[z] == 255) { none++; continue; } const uint8_t* g = &RS[456 * (size_t)i + 228 * z]; int d = 0; uint8_t back[1024] = {}; for (int y = -7; y <= 7; y++) for (int x = -7; x <= 7; x++) { int X = me.px + x, Y = me.py + y; int have = g[(y + 7) * 15 + x + 7], want = X >= 0 && Y >= 0 && X < m.w && Y < m.h ? LF[(size_t)i * A + Y * m.w + X] : 0; if (X >= 0 && Y >= 0 && X < m.w && Y < m.h) back[Y * m.w + X] = 1; d = std::max(d, abs(have - want)); } for (int t = 0; t < A; t++) if (LF[(size_t)i * A + t] && !back[t]) more++; if (d && getenv("DIFF") && differ < 6) { const WvF& you = s.f[z == 0 ? 1 - s.x : s.x]; printf("last %u: me %d,%d hp %d state %d step %d dash %d burst %d; you %d,%d state %d step %d dash %d burst %d power %d; plan %d bodies", i, me.px, me.py, me.hp, me.state, me.step, me.dash, me.cd[2], you.px, you.py, you.state, you.step, you.dash, you.cd[2], you.power, p.n[z]); for (int k = 0; k < p.n[z]; k++) printf(" %d:%d", p.body[z][k], p.odds[z][k]); printf("; GPU"); for (int t = 0; t < 225; t++) if (g[t]) printf(" %d,%d:%d", me.px + t % 15 - 7, me.py + t / 15 - 7, g[t]); printf("; count"); for (int t = 0; t < A; t++) if (LF[(size_t)i * A + t]) printf(" %d,%d:%d", t % m.w, t / m.w, LF[(size_t)i * A + t]); puts(""); }
                if (d) { differ++; worst = std::max(worst, d); } else same++; } printf("side %d: the GPU's chances of last ticks: %zu the same, %zu differ (by up to %d), %zu without a plan, %zu tiles outside\n", z, same, differ, worst, none, more); } }
        // a child is kept as it was met first, maybe turned over: from its tiles to those here (all ways that fit)
        struct Way { int g, x, y, X, Y; };      // our tile there and here
        auto to_here = [&](const Way& w, int t) { int x = t % m.w - w.x, y = t / m.w - w.y, X = SY[w.g][0] * x + SY[w.g][1] * y + w.X, Y = SY[w.g][2] * x + SY[w.g][3] * y + w.Y; return X < 0 || Y < 0 || X >= m.w || Y >= m.h ? -1 : Y * m.w + X; };
        auto to_there = [&](const Way& w, int t) { int x = t % m.w - w.X, y = t / m.w - w.Y, X = SY[w.g][0] * x + SY[w.g][2] * y + w.x, Y = SY[w.g][1] * x + SY[w.g][3] * y + w.y; return X < 0 || Y < 0 || X >= m.w || Y >= m.h ? -1 : Y * m.w + X; };
        auto lay = [&](const St* t, int me, size_t at, Way* ways) { const int8_t* e = &EN[4 * at]; const WvF& f = t->f[me], & o = t->f[1 - me]; int k = 0; for (int pass = 0; pass < 2 && k == 0; pass++) for (int g = 0; g < 8; g++) { Way w{g, f.px, f.py, e[2 * me], e[2 * me + 1]}; int dx = o.px - f.px, dy = o.py - f.py; if (SY[g][0] * dx + SY[g][1] * dy != e[2 * (1 - me)] - e[2 * me] || SY[g][2] * dx + SY[g][3] * dy != e[2 * (1 - me) + 1] - e[2 * me + 1]) continue; if (pass == 0 && !(okay[g] && SY[g][0] * (f.px - cx) + SY[g][1] * (f.py - cy) + cx == w.X && SY[g][2] * (f.px - cx) + SY[g][3] * (f.py - cy) + cy == w.Y)) continue; ways[k++] = w; } if (!k) odd++; else if (ways[0].g || ways[0].x != ways[0].X || ways[0].y != ways[0].Y) moved++; return k; };
        auto add = [&](const uint8_t* p, int ticks, const Way* ways, int k, float by, float* to) { for (int t = 0; t < ticks; t++) for (int q = 0; q < A; q++) if (p[t * A + q]) { int done = 0, seen[8]; for (int i = 0; i < k; i++) { int T = to_here(ways[i], q); if (T < 0) continue; bool had = false; for (int l = 0; l < done; l++) had |= seen[l] == T; if (had) continue; seen[done++] = T; to[t * A + T] += by * p[t * A + q] / 170; } } };
        // where nothing more can happen the plan is to stand still
        static vector<uint8_t> STAND; if (STAND.empty()) { STAND.assign((size_t)A * A * 16, 0); for (int q = 0; q < A; q++) for (int t = 0; t < 8; t++) { STAND[(size_t)q * A * 16 + t * A + q] = 170; STAND[(size_t)(q * 16 + 8) * A + t * A + q] = 255; } }
        // the shooter has power on the tick of this cell
        auto strong = [&](size_t at, int me, int) { return EP[2 * at + 1 - me] != 0; };
        auto stand = [&](size_t at, int me) { int q = EN[4 * at + 2 * me + 1] * m.w + EN[4 * at + 2 * me]; return &STAND[(size_t)(q * 16 + 8 * strong(at, me, z)) * A]; };
        auto here = [&](size_t at, int me, const uint8_t* p, const St* t, Way* ways) { if (!t) { ways[0] = Way{0, 0, 0, 0, 0}; return 1; } return p == (const uint8_t*)1 ? 0 : lay(t, me, at, ways); };
        vector<vector<uint8_t>> F(nn); vector<vector<float>> mixes(nn);
        struct Sum { size_t fires = 0, need_all = 0, need_top = 0, hist[12] = {}, stuck = 0, at_most = 0, all_n = 0, rounds = 0, plan[3] = {}, nodes = 0, aims = 0, off = 0, left[3] = {}, worst = 0, full = 0, really[3] = {}, mask[3] = {}, chance[3] = {}, wrong = 0, bodies = 0, alone[3] = {}; double slack = 0, xslack = 0; size_t xwrong = 0; vector<float> need; }; Sum sum[17];
        // not worked on: its floor holds whatever we do, so we stand still; the other side may push us once, 3 tiles or as far as it goes
        size_t born = 0; if (!getenv("NOBORN")) for (unsigned i = 0; i < nn; i++) if (!N[i].made) { const St& s = S[i]; const int me = z == 0 ? s.x : 1 - s.x, r = depth - (s.tick - S[0].tick); if (r < 1) continue; born++; const WvF& my = s.f[me], & you = s.f[1 - me]; F[i].assign((size_t)r * A, 0);
            for (int t = 0; t < r; t++) {
                bool pow = you.power != -32768; for (int k = 0; k < R[73]; k++) if (R[90 + k] == 1 && std::max(abs(R[74 + k] - you.px), abs(R[82 + k] - you.py)) <= t + 1 + (you.dash <= t ? 3 : 0) + (my.cd[2] <= t ? 3 : 0) && ((s.pads >> k & 1) || s.respawn[k] - s.tick <= t + 1)) pow = true;
                const uint8_t u = pow ? 255 : 170; uint8_t* f = &F[i][(size_t)t * A]; f[my.py * m.w + my.px] = u;
                if (you.cd[2] <= t) for (int dy = -1; dy <= 1; dy++) for (int dx = -1; dx <= 1; dx++) if (dx || dy) { int x = my.px, y = my.py; for (int q = 0; q < 3; q++) { if (x + dx < 0 || y + dy < 0 || x + dx >= m.w || y + dy >= m.h || m.is_wall(x + dx, y + dy)) break; x += dx; y += dy; f[y * m.w + x] = u; } }
            } }
        printf("not worked on: %zu\n", born);
        static const bool EXACT = getenv("EXACT");
        // what the plan holds from the cell `at` on (a tick with r - 1 after it) with a shot on `way`, whose tick now is `t`; ours as it is
        std::function<double(size_t, int, int, int, vector<int>*, int, double, uint32_t)> after = [&](size_t at, int me, int z, int r, vector<int>* way, int t, double dmg, uint32_t mine) -> double {
            const Cell& x = C[at]; int own = EN[4 * at + 2 * me + 1] * m.w + EN[4 * at + 2 * me]; bool hit = false; if ((mine & 31) < 9) for (int k : way[t]) hit |= k == own; const double gain = z == 0 ? x.gain : -x.gain;
            if (x.child == 0xFFFFFFFF) { bool more = false; for (int q = t + 1; q < t + r; q++) more |= !way[q].empty(); for (int q = t + 1; q < t + r; q++) for (int k : way[q]) hit |= k == own; (void)more; return gain - (hit ? dmg : 0); }
            bool la = x.child >= nmax - nl; const FC& b = la ? LB[nmax - 1 - x.child] : B[x.child]; const double base = z == 0 ? b.a : -b.b; if (hit) return gain + base - dmg; bool more = false; for (int q = t + 1; q < t + r; q++) more |= !way[q].empty(); if (!more) return gain + base;
            const St* s = cell_state(x.child); Way ways[8]; int k = lay(s, me, at, ways); if (!k) return gain + base - dmg;
            // the way as the child has it
            vector<int> on[24]; for (int q = t + 1; q < t + r; q++) for (int a : way[q]) { int b = to_there(ways[0], a); if (b >= 0) on[q].push_back(b); }
            if (la) { double p = 0; for (int a : on[t + 1]) p += LF[(size_t)(nmax - 1 - x.child) * A + a] / 255.0; return gain + base - dmg * std::min(p, 1.0); }
            const Node& n = N[x.child]; const auto& mix = mixes[x.child]; if (mix.empty()) return gain + base - dmg; double low = 1e9;
            for (int j = 0; j < n.nt[1 - z]; j++) { if ((T[n.list[1 - z] + j] >> 5 & 7) == 1) continue; double v = 0; for (int i = 0; i < n.n[z]; i++) if (mix[i] > 1e-9) v += mix[i] * after(n.strip[z][i] + j, me, z, r - 1, on, t + 1, dmg, T[n.list[z] + n.on[z][i]]); low = std::min(low, v); }
            return gain + std::min(low, base);
        };
        for (int r = 2; r <= depth; r++) {
            vector<unsigned> todo; for (unsigned i = 0; i < nn; i++) if (depth - (S[i].tick - S[0].tick) == r && N[i].made && N[i].n[z]) todo.push_back(i);
            std::atomic<size_t> next{0}; vector<std::thread> th; vector<Sum> part(8);
            for (int h = 0; h < 8; h++) th.emplace_back([&, h] {
                Sum& u = part[h]; vector<int> on[24];
                while (true) {
                    size_t q = next++; if (q >= todo.size()) break; unsigned id = todo[q]; const Node& n = N[id]; const St& s = S[id]; int K = n.nt[1 - z], me = z == 0 ? s.x : 1 - s.x;
                    vector<int> g; for (int i = 0; i < n.n[z]; i++) if (!(n.fresh[z] >> i & 1)) g.push_back(i);
                    if (g.empty() || !K) continue; int M = g.size(); double least = 1e9; vector<double> a((size_t)M * K);
                    auto worth = [&](const Cell& x, bool other) { double w = x.gain; if (x.child != 0xFFFFFFFF) { const FC& b = x.child >= nmax - nl ? LB[nmax - 1 - x.child] : B[x.child]; w += (z == 0) != other ? b.a : b.b; } return z == 0 ? w : -w; };
                    for (int i = 0; i < M; i++) for (int j = 0; j < K; j++) { double w = worth(C[n.strip[z][g[i]] + j], false); a[i * K + j] = w; least = std::min(least, w); }
                    for (auto& w : a) w += 1 - least; vector<double> mix(M); double val = lp(M, K, a, mix.data()) - 1 + least; for (auto& w : a) w -= 1 - least;
                    mixes[id].assign(n.n[z], 0); for (int i = 0; i < M; i++) mixes[id][g[i]] = mix[i];
                    const WvF& you = s.f[1 - me], & my = s.f[me];
                    const double dmg = S[0].f[z == 0 ? S[0].x : 1 - S[0].x].hp <= 60 ? 142 : 12; (void)my;
                    // the field: their turns one after the other, the ones that cost them least first; what a turn costs them pays for hits
                    vector<std::pair<double, int>> order; const double hold = z == 0 ? B[id].a : -B[id].b; static const int SLACK = getenv("SLACK") ? atoi(getenv("SLACK")) : 1;
                    auto& f = F[id]; f.assign((size_t)r * A, 0); vector<float> now((size_t)r * A); vector<float> top((size_t)r * A, 0);
                    auto field_of = [&](uint32_t ch) -> const uint8_t* { return ch == 0xFFFFFFFF ? nullptr : ch >= nmax - nl ? &LF[(size_t)(nmax - 1 - ch) * A] : F[ch].empty() ? (const uint8_t*)1 : F[ch].data(); };
                    static const bool ALL = getenv("ALL");
                    for (int j = 0; j < K; j++) { if (!ALL && (T[n.list[1 - z] + j] >> 5 & 7) == 1) continue; double v = 0; for (int i = 0; i < M; i++) v += mix[i] * a[i * K + j]; order.push_back({std::max(0.0, v - hold) / dmg, j}); } std::sort(order.begin(), order.end());
                    for (auto [spare_, j] : order) { double spare = spare_;
                        std::fill(now.begin(), now.end(), 0);
                        for (int i = 0; i < M; i++) if (mix[i] > 0) { const Cell& x = C[n.strip[z][g[i]] + j]; const St* t = cell_state(x.child); const size_t at = n.strip[z][g[i]] + j; uint32_t my = T[n.list[z] + n.on[z][g[i]]]; if ((my & 31) < 9) now[EN[4 * at + 2 * me + 1] * m.w + EN[4 * at + 2 * me]] += mix[i] * (strong(at, me, z) || you.power != -32768 ? 1.5f : 1.f); const uint8_t* p = t ? field_of(x.child) : stand(at, me); Way ways[8]; int k = here(at, me, p, t, ways); if (k == 0) for (int k = A; k < r * A; k++) now[k] += 1.5 * mix[i]; else add(p, r - 1, ways, k, mix[i], &now[A]); }
                        double over[24], all = 0; for (int t = 0; t < r; t++) { over[t] = 0; for (int q = 0; q < A; q++) over[t] = std::max(over[t], (double)now[t * A + q] - top[t * A + q]); all += over[t]; }
                        if (SLACK == 0) spare = 0; if (all <= spare) continue; for (int c = 0; c < r; c++) { int t = SLACK == 1 ? r - 1 - c : c; double off_ = std::min(over[t], spare); spare -= off_; for (int q = 0; q < A; q++) top[t * A + q] = std::max(top[t * A + q], now[t * A + q] - (float)off_); }
                    }
                    for (int k = 0; k < r * A; k++) f[k] = (uint8_t)std::min(255.0, ceil(top[k] * 170 - 1e-4));
                    // the aims
                    double floor_ = z == 0 ? B[id].a : -B[id].b; if (val < floor_ - 0.02) u.wrong += 1u << 20; double target = std::min(val, floor_); if (q % every) continue; u.nodes++;
                    std::map<int, vector<int>> by; std::map<int, int> none; for (int j = 0; j < K; j++) { uint32_t t = T[n.list[1 - z] + j]; if ((t >> 5 & 7) == 1) by[t & 31].push_back(j); if ((t >> 5 & 7) == 4) none[t & 31] = j; }
                     bool pad = false; for (int k = 0; k < R[73]; k++) if (R[90 + k] == 1 && std::max(abs(R[74 + k] - you.px), abs(R[82 + k] - you.py)) <= 2 * r + 3) pad = true;
                    (void)pad; 
                    size_t stay[3] = {}, here_n = 0, here_r = 0;
                    for (auto& [b, js] : by) {
                        u.bodies++;
                        // where each of our turns leaves them and us; the aim nearest to no shot at all
                        if (!none.count(b)) { u.wrong += 1u << 24; continue; } const int zero = none[b];
                        double base = 0; struct One { double by; int from, bx, by_; vector<float> f; size_t at; }; vector<One> ones;
                        for (int i = 0; i < M; i++) if (mix[i] > 1e-9) {
                            const size_t at = n.strip[z][g[i]] + zero; const Cell& x = C[at]; base += mix[i] * a[i * K + zero]; const St* t = cell_state(x.child); One o; o.by = mix[i]; o.at = at; o.from = EN[4 * at + 2 * (1 - me) + 1] * m.w + EN[4 * at + 2 * (1 - me)]; o.bx = EB[4 * at + 2 * (1 - me)]; o.by_ = EB[4 * at + 2 * (1 - me) + 1]; o.f.assign((size_t)r * A, 0);
                            uint32_t mt = T[n.list[z] + n.on[z][g[i]]]; if ((mt & 31) < 9) o.f[EN[4 * at + 2 * me + 1] * m.w + EN[4 * at + 2 * me]] += strong(at, me, z) || you.power != -32768 ? 1.5f : 1.f; const uint8_t* p = t ? field_of(x.child) : stand(at, me); Way ways[8]; int k = here(at, me, p, t, ways); if (k == 0) for (int k = A; k < r * A; k++) o.f[k] += 1.5; else add(p, r - 1, ways, k, 1, &o.f[A]); ones.push_back(o);
                        }
                        static const double under[3] = {1e-3, 0.05, 0.2};
                        for (int e = 0; e < 3; e++) u.alone[e] += base >= target - under[e];
                        js.erase(std::remove_if(js.begin(), js.end(), [&](int j) { uint32_t tt = T[n.list[1 - z] + j]; int tx = (int)(tt >> 8 & 255) - 64, ty = (int)(tt >> 16 & 255) - 64; for (auto& o : ones) if (o.bx == tx && o.by_ == ty) return true; return false; }), js.end()); if (js.empty()) continue;
                        for (size_t l = 0; l < js.size(); l++) {
                            uint32_t tt = T[n.list[1 - z] + js[l]]; int tx = (int)(tt >> 8 & 255) - 64, ty = (int)(tt >> 16 & 255) - 64; double hit = 0, exact = 0; bool can = true;
                            for (auto& o : ones) { int fx = o.from % m.w, fy = o.from / m.w;  if (!m.path(fx, fy, tx - o.bx, ty - o.by_, R[27], r, on)) { can = false; break; } double h1 = 0; for (int t = 0; t < r; t++) for (int k : on[t]) h1 += o.f[t * A + k]; hit += o.by * std::min(h1, 1.5); }
                            if (!can) { u.off++; continue; } u.aims++;
                            if (r >= 3 && EXACT) { exact = 0; int i = 0; for (int q = 0; q < M; q++) if (mix[q] > 1e-9) { auto& o = ones[i++]; int fx = o.from % m.w, fy = o.from / m.w; vector<int> way[24]; m.path(fx, fy, tx - o.bx, ty - o.by_, R[27], r, way); exact += o.by * after(o.at, me, z, r, way, 0, dmg, T[n.list[z] + n.on[z][g[q]]]); } }
                            double low = base - dmg * hit, is = 0, up = 0; for (int i = 0; i < M; i++) if (mix[i] > 0) { is += mix[i] * a[i * K + js[l]]; up += mix[i] * worth(C[n.strip[z][g[i]] + js[l]], true); }
                            if (r >= 3 && EXACT) { if (exact > up + 0.01) u.wrong += 1000000; for (int e = 0; e < 3; e++) u.plan[e] += exact >= target - (e == 0 ? 1e-3 : e == 1 ? 0.05 : 0.2); if (r == depth && getenv("SAY") && low < target - 1e-3 && l % 7 == 0) printf("   body %d aim %d,%d: floor %.3f, no shot %.3f, hit at most %.3f so %.3f; plan as it is really %.3f; solved %.3f\n", b, tx, ty, target, base, hit, low, exact, is); }
                            if (r == depth && getenv("LEFT") && low < target - 0.01) { printf("LEFT body %d aim %d,%d floor %.2f base %.2f hit %.3f low %.2f is %.2f:", b, tx, ty, target, base, hit, low, is); for (auto& o : ones) { m.path(o.from % m.w, o.from / m.w, tx - o.bx, ty - o.by_, R[27], r, on); printf(" [%.3f", o.by); for (int t = 0; t < r; t++) { double h = 0; for (int k : on[t]) h += o.f[t * A + k]; printf(" %.2f", h); } printf("]"); } puts(""); }
                            if (low > up + 0.01) { if (getenv("WRONG")) { char L[3000]; int c = snprintf(L, sizeof L, "WRONG node %u r %d z %d me %d,%d hp %d you %d,%d hp %d pw %d dmg %.0f; body %d aim %d,%d base %.3f hit %.3f low %.3f up %.3f;", id, r, z, my.px, my.py, my.hp, you.px, you.py, you.hp, you.power, dmg, b, tx, ty, base, hit, low, up); int o = 0; for (int i = 0; i < M; i++) if (mix[i] > 1e-9) { const size_t A0 = n.strip[z][g[i]] + zero, A1 = n.strip[z][g[i]] + js[l]; uint32_t mt = T[n.list[z] + n.on[z][g[i]]]; auto& oo = ones[o++]; double h1 = 0; if (tx != oo.from % m.w || ty != oo.from / m.w) { m.path(oo.from % m.w, oo.from / m.w, tx - oo.from % m.w, ty - oo.from / m.w, R[27], r, on); for (int t = 0; t < r; t++) for (int k : on[t]) h1 += oo.f[t * A + k]; } auto wv = [&](const Cell& x, bool hi) { return worth(x, hi); }; c += snprintf(L + c, sizeof L - c, " [%.3f turn %d/%d ends %d,%d|%d,%d none gain %d..worth %.2f %s; shot gain %d worth %.2f..%.2f %s hit %.2f]", mix[i], mt & 31, mt >> 5 & 7, EN[4 * A0 + 2 * me], EN[4 * A0 + 2 * me + 1], EN[4 * A0 + 2 * (1 - me)], EN[4 * A0 + 2 * (1 - me) + 1], C[A0].gain, wv(C[A0], false), C[A0].child == 0xFFFFFFFF ? "end" : "", C[A1].gain, wv(C[A1], false), wv(C[A1], true), C[A1].child == 0xFFFFFFFF ? "end" : "", h1); } puts(L); }
                              u.wrong++; u.slack = std::max(u.slack, low - up); }
                            for (int e = 0; e < 3; e++) { u.really[e] += is >= target - under[e]; u.mask[e] += hit == 0 && base >= target - under[e]; u.chance[e] += low >= target - under[e]; stay[e] += low < target - under[e]; }
                        }
                        // the plans of the positions with a shot of their own, one after the other for the aim that is worst off, each tried on all aims
                        vector<vector<double>> got(js.size(), vector<double>(ones.size())); vector<vector<vector<int>>> way(js.size(), vector<vector<int>>(ones.size() * r)); vector<double> low(js.size(), 1e9);
                        auto of = [&](size_t l, size_t o, double worth_, const uint8_t* p, const Way* ways, int k, int own_aim) {
                            double h1 = 0; const int own = EN[4 * ones[o].at + 2 * me + 1] * m.w + EN[4 * ones[o].at + 2 * me]; bool now = false; for (int q : way[l][o * r]) now |= q == own && ones[o].f[own] > 0; if (now) return worth_ - dmg * ones[o].f[own];
                            for (int t = 1; t < r; t++) for (int q : way[l][o * r + t]) { if (own_aim >= 0) { const auto& w = way[own_aim][o * r + t]; if (std::find(w.begin(), w.end(), q) != w.end()) continue; } if (k == 0) { h1 = 1.5; break; } double most = 0; for (int w = 0; w < k; w++) { int a = to_there(ways[w], q); if (a >= 0) most = std::max(most, p[(t - 1) * A + a] / 170.0); } h1 += most; }
                            return worth_ - dmg * std::min(h1, 1.5); };
                        for (size_t l = 0; l < js.size(); l++) { uint32_t tt = T[n.list[1 - z] + js[l]]; int tx = (int)(tt >> 8 & 255) - 64, ty = (int)(tt >> 16 & 255) - 64; for (size_t o = 0; o < ones.size(); o++) { int fx = ones[o].from % m.w, fy = ones[o].from / m.w;  m.path(fx, fy, tx - ones[o].bx, ty - ones[o].by_, R[27], r, &way[l][o * r]); } }
                        vector<int> turn; for (int i = 0; i < M; i++) if (mix[i] > 1e-9) turn.push_back(i);
                        auto with = [&](int j, int own_aim) { for (size_t o = 0; o < ones.size(); o++) { size_t at = n.strip[z][g[turn[o]]] + j; const Cell& x = C[at], & y = C[n.strip[z][g[turn[o]]] + zero]; if (x.gain != y.gain) continue; const St* t = cell_state(x.child); const uint8_t* p = t ? field_of(x.child) : stand(at, me); Way ways[8]; int k = here(at, me, p, t, ways); double w = a[turn[o] * K + j]; for (size_t l = 0; l < js.size(); l++) { double v = of(l, o, w, p, ways, k, own_aim); got[l][o] = j == zero ? v : std::max(got[l][o], v); } }
                            for (size_t l = 0; l < js.size(); l++) { double v = 0; for (size_t o = 0; o < ones.size(); o++) v += ones[o].by * got[l][o]; low[l] = v; } };
                        with(zero, -1); size_t tried = 0, rounds_here = 0; vector<bool> had(js.size(), false);
                        for (size_t l = 0; l < js.size(); l++) for (size_t o = 0; o < ones.size(); o++) { const Cell& x = C[n.strip[z][g[turn[o]]] + js[l]], & y = C[n.strip[z][g[turn[o]]] + zero]; if (x.gain == y.gain && x.child != 0xFFFFFFFF && field_of(x.child) == (const uint8_t*)1) had[l] = true; }
                        static const int PICK = getenv("PICK") ? atoi(getenv("PICK")) : 0, BATCH = getenv("BATCH") ? atoi(getenv("BATCH")) : 1;
                        if (PICK) while (true) {
                            // how many of those not settled go over a tile at a tick; the shots over the busiest tiles come first
                            vector<vector<float>> busy(ones.size(), vector<float>((size_t)r * A, 0)); bool some = false;
                            for (size_t l = 0; l < js.size(); l++) if (low[l] < target - 0.01) for (size_t o = 0; o < ones.size(); o++) for (int t = 0; t < r; t++) for (int k : way[l][o * r + t]) busy[o][t * A + k] += PICK == 1 ? 1 : 1;
                            vector<std::pair<double, int>> best; for (size_t l = 0; l < js.size(); l++) if (!had[l] && low[l] < target - 0.01) { double v = 0; for (size_t o = 0; o < ones.size(); o++) for (int t = 0; t < r; t++) for (int k : way[l][o * r + t]) v += ones[o].by * ones[o].f[t * A + k] * busy[o][t * A + k]; if (PICK == 2) { v = 0; for (size_t o = 0; o < ones.size(); o++) for (int t = 0; t < r; t++) { double w = 0; for (int k : way[l][o * r + t]) w = std::max(w, (double)ones[o].f[t * A + k] * busy[o][t * A + k]); v = std::max(v, w * ones[o].by); } } if (PICK >= 3) v = -low[l]; best.push_back({-v, (int)l}); }
                            std::sort(best.begin(), best.end()); int q = 0; vector<vector<char>> taken(ones.size(), vector<char>((size_t)r * A, 0)); static const bool APART = getenv("APART"); for (auto [v, l] : best) { if (q >= BATCH) break;
                                if (APART) { bool meets = false; for (size_t o = 0; o < ones.size(); o++) for (int t = 0; t < r; t++) for (int k : way[l][o * r + t]) meets |= taken[o][t * A + k] && ones[o].f[t * A + k] > 0; if (meets) continue; for (size_t o = 0; o < ones.size(); o++) for (int t = 0; t < r; t++) for (int k : way[l][o * r + t]) taken[o][t * A + k] = 1; }
                                q++; had[l] = true; tried++; with(js[l], l); some = true; }
                            if (!some) break; rounds_here++;
                        }
                        else if (!getenv("COVER")) while (true) { int w = -1; for (size_t l = 0; l < js.size(); l++) if (!had[l] && low[l] < target - 0.01 && (w < 0 || low[l] < low[w])) w = l; if (w < 0) break; had[w] = true; tried++; with(js[w], w); }
                        else {
                            // the plan that settles most of those left, one after the other
                            vector<vector<vector<double>>> all; vector<int> who; auto keep = got;
                            for (size_t l = 0; l < js.size(); l++) if (!had[l] && low[l] < target - 0.01) { got = keep; with(js[l], l); all.push_back(got); who.push_back(l); }
                            got = keep; auto sum_of = [&](const vector<double>& x, const vector<double>& y) { double v = 0; for (size_t o = 0; o < ones.size(); o++) v += ones[o].by * std::max(x[o], y[o]); return v; };
                            while (true) { int best = -1; size_t most = 0; for (size_t k = 0; k < all.size(); k++) { size_t c = 0; for (size_t l = 0; l < js.size(); l++) if (sum_of(got[l], got[l]) < target - 0.01) c += sum_of(got[l], all[k][l]) >= target - 0.01; if (c > most) { most = c; best = k; } } if (best < 0) break; tried++; for (size_t l = 0; l < js.size(); l++) for (size_t o = 0; o < ones.size(); o++) got[l][o] = std::max(got[l][o], all[best][l][o]); if (r == depth && getenv("SAY")) printf(" %zu", most); }
                            for (size_t l = 0; l < js.size(); l++) low[l] = sum_of(got[l], got[l]); if (r == depth && getenv("SAY")) printf(" settled by each plan, body %d, %zu aims\n", b, js.size());
                        }
                        for (size_t l = 0; l < js.size(); l++) { double up = 0; for (int i = 0; i < M; i++) if (mix[i] > 0) up += mix[i] * worth(C[n.strip[z][g[i]] + js[l]], true); if (low[l] > up + 0.01) { u.xwrong++; u.xslack = std::max(u.xslack, low[l] - up); } } for (size_t l = 0; l < js.size(); l++) u.stuck += low[l] < target - 0.01; u.need_all += tried; u.need_top = std::max(u.need_top, tried); here_n += tried; here_r = std::max(here_r, rounds_here); u.all_n += tried;
                    }
                    if (!by.empty()) { int q = 0; while ((1u << q) <= here_n) q++; u.hist[std::min(q, 11)]++; u.at_most = std::max(u.at_most, here_n); u.rounds = std::max(u.rounds, here_r); }
                    for (int e = 0; e < 3; e++) u.left[e] += stay[e] == 0; u.worst = std::max(u.worst, stay[0]);
                }
            });
            for (auto& t : th) t.join(); Sum& u = sum[r]; for (auto& p : part) { u.nodes += p.nodes; u.fires += p.fires; u.need_all += p.need_all; u.need_top = std::max(u.need_top, p.need_top); u.stuck += p.stuck; u.xwrong += p.xwrong; u.xslack = std::max(u.xslack, p.xslack); u.at_most = std::max(u.at_most, p.at_most); u.all_n += p.all_n; u.rounds = std::max(u.rounds, p.rounds); for (int e = 0; e < 12; e++) u.hist[e] += p.hist[e]; for (int e = 0; e < 3; e++) u.plan[e] += p.plan[e]; u.off += p.off; u.worst = std::max(u.worst, p.worst); for (int e = 0; e < 3; e++) u.left[e] += p.left[e]; u.aims += p.aims; u.bodies += p.bodies; u.wrong += p.wrong; u.slack = std::max(u.slack, p.slack); for (int e = 0; e < 3; e++) { u.really[e] += p.really[e]; u.mask[e] += p.mask[e]; u.chance[e] += p.chance[e]; u.alone[e] += p.alone[e]; } }
            if (!u.aims) { printf("%s, %d ticks to go: %zu positions, no aims\n", z ? "ceiling" : "floor", r, u.nodes); continue; }
            printf("[with extras wrong %zu by up to %.3f] %s, %d ticks to go: %zu positions, %zu bodies that fire, %zu aims; wrong %zu (by up to %.3f)\n", u.xwrong, u.xslack, z ? "ceiling" : "floor", r, u.nodes, u.bodies, u.aims, u.wrong, u.slack);
            printf("    positions of their own that a firing body needs when each plan is tried on all aims: %.2f on average, %zu at most; a position needs at most %zu in %zu rounds, %zu in all; positions by 0, 1, 2-3, 4-7, 8-15, 16-31, 32-63, 64-..:", (double)u.need_all / u.bodies, u.need_top, u.at_most, u.rounds, u.all_n); printf(" (%zu aims left, whose own position has no plan here)", u.stuck); for (size_t q : u.hist) printf(" %zu", q); printf("\n");
            for (int e = 0; e < 3; e++) printf("   %5.2f hp under: no shot at all holds for %5.1f%% of the bodies; aims settled by tiles %5.1f%%, by chances %5.1f%%, by following each %5.1f%%, that hold really %5.1f%%; positions with none left %5.1f%%\n", e == 0 ? 0.0 : e == 1 ? 0.05 : 0.2, 100.0 * u.alone[e] / u.bodies, 100.0 * u.mask[e] / u.aims, 100.0 * u.chance[e] / u.aims, 100.0 * u.plan[e] / u.aims, 100.0 * u.really[e] / u.aims, 100.0 * u.left[e] / u.nodes);
        }
    }
    printf("children that fit no way %zu, turned over %zu\n", (size_t)odd, (size_t)moved);
    printf("last ticks: plans for %zu, none for %zu; furthest from the dump's worth %.4f\n", given, noplan, off);
    return 0;
}
