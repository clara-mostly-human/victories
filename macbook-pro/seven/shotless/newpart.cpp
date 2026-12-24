// newpart OUT SENT FILE...: the records of the store files FILE that are not in SENT yet, as a store log of their own in OUT; SENT.new: SENT with them
#include <algorithm>
#include <array>
#include <cstdio>
#include <cstring>
#include <vector>
typedef std::array<unsigned char, 36> Rec;
static bool load(const char* p, std::vector<Rec>& v, unsigned char* head) {
    FILE* f = fopen(p, "rb");
    if (!f) return false;
    if (head ? fread(head, 1, 16, f) != 16 || memcmp(head, "VSTORE01", 8) != 0 : false) { fclose(f); return false; }
    Rec r;
    while (fread(r.data(), 1, 36, f) == 36) v.push_back(r);   // (one cut short is left for the next time)
    fclose(f);
    return true;
}
int main(int c, char** a) {
    std::vector<Rec> all, sent, more, both;
    unsigned char head[16];
    for (int i = 3; i < c; i++) if (!load(a[i], all, head)) { fprintf(stderr, "cannot read %s\n", a[i]); return 1; }
    load(a[2], sent, nullptr);
    std::sort(all.begin(), all.end());
    all.erase(std::unique(all.begin(), all.end()), all.end());
    std::set_difference(all.begin(), all.end(), sent.begin(), sent.end(), std::back_inserter(more));
    std::set_union(sent.begin(), sent.end(), more.begin(), more.end(), std::back_inserter(both));
    FILE* f = fopen(a[1], "wb");
    fwrite(head, 1, 16, f); fwrite(more.data(), 36, more.size(), f);
    if (fclose(f)) return 1;
    char to[4096]; snprintf(to, sizeof to, "%s.new", a[2]);
    f = fopen(to, "wb"); fwrite(both.data(), 36, both.size(), f);
    if (fclose(f)) return 1;
    printf("%zu records, %zu of them new\n", all.size(), more.size());
}
