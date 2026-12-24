// peek FOLDER NODE MYBODY THEIRBODY AIMX AIMY: the children of a node, with a shot and with none
#include "chance.h"
#pragma pack(push, 1)
struct WvF { int16_t hp, state_end, outside, power; int8_t px, py, state, alive; uint8_t step, dash, cd[4]; };
struct WvP { int16_t dx, dy; int8_t ox, oy, px, py; uint8_t k, bounces, owner, attack; };
struct WvA { int16_t launched, explodes; int8_t px, py, ox, oy; uint8_t owner, attack; };
struct St { int16_t tick, zone; uint8_t n_proj, n_areas, world, x, pads, over; WvF f[2]; WvP p[8]; WvA a[4]; int16_t respawn[8]; };
#pragma pack(pop)
struct Node { float a, b; uint32_t strip[2][24], list[2]; uint16_t nt[2], n[2]; uint32_t fresh[2]; uint16_t on[2][24]; uint8_t used[2][24]; uint32_t made; };
struct Cell { uint32_t child; int16_t gain; uint16_t turn; };
void say(const St& s) { printf("tick %d zone %d shots %d areas %d x %d pads %x over %d\n", s.tick, s.zone, s.n_proj, s.n_areas, s.x, s.pads, s.over); for (auto& f : s.f) printf("     %d,%d hp %d state %d until %d outside %d power %d step %d dash %d cd %d %d %d alive %d\n", f.px, f.py, f.hp, f.state, f.state_end, f.outside, f.power, f.step, f.dash, f.cd[0], f.cd[1], f.cd[2], f.alive); for (int j = 0; j < s.n_proj; j++) { auto& p = s.p[j]; printf("     shot of %d from %d,%d along %d,%d at %d,%d k %d bounces %d\n", p.owner, p.ox, p.oy, p.dx, p.dy, p.px, p.py, p.k, p.bounces); } for (int j = 0; j < s.n_areas; j++) printf("     frost of %d at %d,%d until %d\n", s.a[j].owner, s.a[j].px, s.a[j].py, s.a[j].explodes); }
int main(int c, char** v) {
    string d = v[1]; unsigned nmax = 3500000; auto N = load<Node>(d + "/nodes.bin"); auto C = load<Cell>(d + "/cells.bin"); auto T = load<uint32_t>(d + "/turns.bin"); auto S = load<St>(d + "/states.bin"), L = load<St>(d + "/lasts_states.bin"); struct F { float a, b; }; auto B = load<F>(d + "/bounds.bin"), LB = load<F>(d + "/lasts_bounds.bin");
    unsigned id = atoi(v[2]); int z = atoi(v[3]), mb = atoi(v[4]), tb = atoi(v[5]), ax = atoi(v[6]), ay = atoi(v[7]); const Node& n = N[id]; printf("node %u floor %.3f ceiling %.3f; ", id, n.a, n.b); printf("bounds %.3f %.3f\n", B[id].a, B[id].b); say(S[id]);
    printf("  guess of side %d:", z); for (int i = 0; i < n.n[z]; i++) { uint32_t t = T[n.list[z] + n.on[z][i]]; printf(" %d/%d", t & 31, t >> 5 & 7); } printf("\n");
    for (int i = 0; i < n.n[z]; i++) { uint32_t t = T[n.list[z] + n.on[z][i]]; if ((int)(t & 31) != mb) continue; for (int j = 0; j < n.nt[1 - z]; j++) { uint32_t u = T[n.list[1 - z] + j]; int k = u >> 5 & 7; if ((int)(u & 31) != tb || !(k == 4 || (k == 1 && (int)(u >> 8 & 255) - 64 == ax && (int)(u >> 16 & 255) - 64 == ay))) continue; const Cell& x = C[n.strip[z][i] + j]; bool la = x.child >= nmax - L.size() && x.child != 0xFFFFFFFF; printf("  mine %d/%d theirs %d/%d gain %d child %u%s", t & 31, t >> 5 & 7, u & 31, k, x.gain, x.child, la ? " (last)" : ""); if (x.child == 0xFFFFFFFF) { printf("\n"); continue; } const F& b = la ? LB[nmax - 1 - x.child] : B[x.child]; printf(" worth %.3f..%.3f\n   ", b.a, b.b); say(la ? L[nmax - 1 - x.child] : S[x.child]); } }
}
