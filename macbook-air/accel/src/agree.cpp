// agree OLD NEW: two solved games written out by the waves; every position that is in both (turned over or not) must have floors and ceilings that meet.
// Names the ones with the fewest ticks to go that do not: the fault is there or in what they rest on.
#include "chance.h"
#include <unordered_map>
#include <string>
#include <algorithm>
#include <cmath>
#pragma pack(push, 1)
struct WvF { int16_t hp, state_end, outside, power; int8_t px, py, state, alive; uint8_t step, dash, cd[4]; };
struct WvP { int16_t dx, dy; int8_t ox, oy, px, py; uint8_t k, bounces, owner, attack; };
struct WvA { int16_t launched, explodes; int8_t px, py, ox, oy; uint8_t owner, attack; };
struct St { int16_t tick, zone; uint8_t n_proj, n_areas, world, x, pads, over; WvF f[2]; WvP p[8]; WvA a[4]; int16_t respawn[8]; };
#pragma pack(pop)
struct F2 { float a, b; };
static const int SY[8][4] = {{1, 0, 0, 1}, {-1, 0, 0, 1}, {1, 0, 0, -1}, {-1, 0, 0, -1}, {0, 1, 1, 0}, {0, -1, 1, 0}, {0, 1, -1, 0}, {0, -1, -1, 0}};
int main(int c, char** v) {
    string A = v[1], B = v[2]; auto R = load<int>(A + "/b00.bin"); auto W = load<uint8_t>(A + "/b01.bin"); const int w = R[69], h = R[70], cx = R[71], cy = R[72], np = R[73];
    // the ways the map (walls and pads) looks the same
    int pad_to[8][8]; vector<int> ways;
    for (int g = 0; g < 8; g++) { bool ok = true; auto to = [&](int x, int y) { x -= cx; y -= cy; int X = SY[g][0] * x + SY[g][1] * y + cx, Y = SY[g][2] * x + SY[g][3] * y + cy; return X < 0 || Y < 0 || X >= w || Y >= h ? -1 : Y * w + X; };
        for (int t = 0; t < w * h; t++) { int q = to(t % w, t / w); if (q < 0 || W[q] != W[t]) ok = false; }
        for (int k = 0; k < np; k++) { int q = to(R[74 + k], R[82 + k]); pad_to[g][k] = -1; for (int l = 0; l < np; l++) if (R[82 + l] * w + R[74 + l] == q && R[90 + l] == R[90 + k]) pad_to[g][k] = l; if (pad_to[g][k] < 0) ok = false; } if (ok) ways.push_back(g); }
    auto name = [&](const St& s) { string best; for (int g : ways) { string o; auto put = [&](int x) { o.append((const char*)&x, 2); }; auto spot = [&](int x, int y) { x -= cx; y -= cy; put(SY[g][0] * x + SY[g][1] * y); put(SY[g][2] * x + SY[g][3] * y); };
            put(s.tick); put(s.zone); put(s.x == 0 ? 0 : 1); for (int z = 0; z < 2; z++) { const WvF& f = s.f[z == 0 ? s.x : 1 - s.x]; put(f.hp); put(f.state ? f.state_end : 0); put(f.outside); put(f.power); spot(f.px, f.py); put(f.state); put(f.alive); put(f.step); put(f.dash); for (int k = 0; k < 4; k++) put(f.cd[k]); }
            vector<string> many; for (int j = 0; j < s.n_proj; j++) { const WvP& p = s.p[j]; string keep; std::swap(keep, o); put(SY[g][0] * p.dx + SY[g][1] * p.dy); put(SY[g][2] * p.dx + SY[g][3] * p.dy); spot(p.ox, p.oy); spot(p.px, p.py); put(p.k); put(p.bounces); put(p.owner == s.x); put(p.attack); std::swap(keep, o); many.push_back(keep); }
            for (int j = 0; j < s.n_areas; j++) { const WvA& a = s.a[j]; string keep; std::swap(keep, o); put(a.explodes); put(a.launched); spot(a.px, a.py); put(a.owner == s.x); put(a.attack); std::swap(keep, o); many.push_back("a" + keep); }
            std::sort(many.begin(), many.end()); for (auto& m : many) o += m; int pads = 0; int16_t back[8] = {}; for (int k = 0; k < np; k++) { if (s.pads >> k & 1) pads |= 1 << pad_to[g][k]; back[pad_to[g][k]] = s.pads >> k & 1 ? 0 : s.respawn[k]; } put(pads); for (int k = 0; k < np; k++) put(back[k]); if (best.empty() || o < best) best = o; } return best; };
    auto lead = [](const St&) { return 0; }; (void)lead; double root = 0;
    for (int last = 0; last < 2; last++) {
        string p = last ? "/lasts_" : "/"; auto S1 = load<St>(A + p + "states.bin"), S2 = load<St>(B + p + "states.bin"); auto B1 = load<F2>(A + p + "bounds.bin"), B2 = load<F2>(B + p + "bounds.bin");
        std::unordered_map<string, unsigned> at; for (unsigned i = 0; i < S1.size(); i++) at[name(S1[i])] = i; if (!last) root = S1[0].tick;
        struct Bad { int tick; double by; unsigned i, j; }; vector<Bad> bad; size_t met = 0, exact = 0; std::unordered_map<int, size_t> by_tick;
        for (unsigned j = 0; j < S2.size(); j++) { auto f = at.find(name(S2[j])); if (f == at.end()) continue; met++; const F2 a = B1[f->second], b = B2[j]; exact += a.b - a.a < 0.002 && b.b - b.a < 0.002; by_tick[S2[j].tick]++; double by = std::max(a.a - b.b, b.a - a.b); if (by > 0.003) bad.push_back({S2[j].tick, by, f->second, j}); }
        std::sort(bad.begin(), bad.end(), [](const Bad& x, const Bad& y) { return x.tick != y.tick ? x.tick > y.tick : x.by > y.by; });
        printf("%s: %zu there, %zu here, %zu in both (%zu exact in both), %zu do not meet\n", last ? "last ticks" : "positions", S1.size(), S2.size(), met, exact, bad.size());
        for (size_t k = 0; k < bad.size() && k < 6; k++) printf("   tick %d: %u there %.3f..%.3f, %u here %.3f..%.3f\n", bad[k].tick, bad[k].i, B1[bad[k].i].a, B1[bad[k].i].b, bad[k].j, B2[bad[k].j].a, B2[bad[k].j].b);
    }
    (void)root;
}
