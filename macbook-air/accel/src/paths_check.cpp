// the paths by table against the shots of saved last ticks: a shot in the air at (ox,oy)->(tx,ty) with `traveled`, must be on its own path
#include "chance.h"
int main(int c, char** v) {
    string d = v[1]; auto R = load<int>(d + "/b00.bin"); auto W = load<uint8_t>(d + "/b01.bin"); Map m; m.legs = load<int8_t>(d + "/b24.bin"); m.wall = W.data(); m.w = R[69]; m.h = R[70];
    auto S = load<int>(d + "/states.bin"); size_t n = S.size() / 368, shots = 0, bad = 0, off = 0; vector<int> on[25];
    printf("map %d x %d, walls %d, legs %zu of %d\n", m.w, m.h, (int)std::count(W.begin(), W.begin() + m.w * m.h, 1), m.legs.size(), 145 * 145 * 24 * 17);
    for (size_t i = 0; i < n; i++) { const int* s = &S[368 * i]; for (int j = 0; j < s[5]; j++) { const int* p = s + 48 + 16 * j; int k = p[7] / 2000; shots++; if (k == 0) { off++; continue; } if (k > 24 || !m.path(p[3], p[4], p[5] - p[3], p[6] - p[4], p[15], k, on) || on[k - 1].empty() || on[k - 1].back() != p[10] * m.w + p[9]) { bad++; if (bad < 6) { printf("shot %d,%d -> %d,%d k %d at %d,%d bounces %d; path:", p[3],p[4],p[5],p[6],k,p[9],p[10],p[15]); for (int q=0;q<k&&q<24;q++) { printf(" |"); for (int t: on[q]) printf(" %d,%d", t%m.w, t/m.w); } printf("\n"); } } } }
    printf("%zu states, %zu shots, just turned %zu, not where the table says %zu\n", n, shots, off, bad); return 0;
}
