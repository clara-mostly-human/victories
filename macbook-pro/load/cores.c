// cores SECONDS: how busy each core was over that time, and the GPU (asked four times a second)
#include <mach/mach.h>
#include <stdio.h>
#include <stdlib.h>
#include <unistd.h>
#include <CoreFoundation/CoreFoundation.h>
#include <IOKit/IOKitLib.h>
static int gpu(void) {
    io_service_t s = IOServiceGetMatchingService(kIOMainPortDefault, IOServiceMatching("IOAccelerator"));
    if (!s) return -1;
    int v = -1;
    CFDictionaryRef d = IORegistryEntryCreateCFProperty(s, CFSTR("PerformanceStatistics"), NULL, 0);
    if (d) { CFNumberRef n = CFDictionaryGetValue(d, CFSTR("Device Utilization %")); if (n) CFNumberGetValue(n, kCFNumberIntType, &v); CFRelease(d); }
    IOObjectRelease(s);
    return v;
}
static unsigned read_ticks(unsigned t[64][4]) {
    natural_t n; processor_info_array_t a; mach_msg_type_number_t c;
    host_processor_info(mach_host_self(), PROCESSOR_CPU_LOAD_INFO, &n, &a, &c);
    for (unsigned i = 0; i < n; i++) for (int k = 0; k < 4; k++) t[i][k] = (unsigned)a[4 * i + k];
    vm_deallocate(mach_task_self(), (vm_address_t)a, c * sizeof(int));
    return n;
}
int main(int argc, char** argv) {
    int secs = argc > 1 ? atoi(argv[1]) : 10, sum = 0, many = 0;
    unsigned a[64][4], b[64][4], n = read_ticks(a);
    for (int i = 0; i < 4 * secs; i++) { usleep(250000); int g = gpu(); if (g >= 0) { sum += g; many++; } }
    read_ticks(b);
    double all = 0;
    printf("cores");
    for (unsigned i = 0; i < n; i++) {
        double t = 0, idle = b[i][CPU_STATE_IDLE] - a[i][CPU_STATE_IDLE];
        for (int k = 0; k < 4; k++) t += b[i][k] - a[i][k];
        printf(" %.0f", 100 * (1 - idle / t)); all += 1 - idle / t;
    }
    printf("  in all %.1f of %u cores; GPU %.0f%%\n", all, n, many ? (double)sum / many : -1.0);
}
