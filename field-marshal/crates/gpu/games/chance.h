// How many aims a field of chances settles, on solved positions (see chance.cpp). Paths of shots by tick, and the fields.
#pragma once
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <vector>
#include <string>
#include <algorithm>
#include <cmath>
#include <map>
using std::vector; using std::string;
template <class T> static vector<T> load(const string& p, size_t head = 0) {
    FILE* f = fopen(p.c_str(), "rb"); if (!f) { fprintf(stderr, "no %s\n", p.c_str()); exit(1); }
    fseek(f, 0, SEEK_END); size_t n = ftell(f) - head; fseek(f, head, SEEK_SET); vector<T> v(n / sizeof(T)); if (fread(v.data(), sizeof(T), v.size(), f) != v.size()) exit(1); fclose(f); return v;
}
struct Map {
    int w = 0, h = 0; const uint8_t* wall = nullptr; vector<int8_t> legs;
    static constexpr int SPAN = 72, LEGS = 24, LEG = 17;
    bool is_wall(int x, int y) const { return x < 0 || y < 0 || x >= w || y >= h || wall[y * w + x]; }
    // the open tiles a shot from (ox, oy) along (dx, dy) crosses, by tick from the one it is fired in; false: not on the table
    bool path(int ox, int oy, int dx, int dy, int bounces, int ticks, vector<int>* on) const {
        int k = 0;
        for (int t = 0; t < ticks; t++) on[t].clear();
        for (int t = 0; t < ticks; t++) {
            if (abs(dx) > SPAN || abs(dy) > SPAN || k >= LEGS) return false;
            const int8_t* l = legs.data() + ((size_t)((dy + SPAN) * (2 * SPAN + 1) + dx + SPAN) * LEGS + k) * LEG;
            int m = (uint8_t)l[0]; if (m == 255) return false;
            int lx = ox + l[1], ly = oy + l[2]; bool turned = false;
            for (int i = 0; i < m; i++) {
                int x = ox + l[3 + 2 * i], y = oy + l[4 + 2 * i];
                if (is_wall(x, y)) {
                    int wx = x - lx, wy = y - ly;
                    if (bounces > 0 && abs(wx) + abs(wy) == 1) { ox = lx; oy = ly; if (wx) dx = -dx; if (wy) dy = -dy; k = 0; bounces--; turned = true; break; }
                    return true;
                }
                on[t].push_back(y * w + x); lx = x; ly = y;
            }
            if (!turned) k++;
        }
        return true;
    }
};
