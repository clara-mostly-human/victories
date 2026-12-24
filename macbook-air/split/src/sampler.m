
// (only in the copy for measuring) a look at the calling thread's place in the program about 3,000 times a second while `gm_on`
#include <mach/mach.h>
#include <mach-o/dyld.h>
#include <pthread.h>
static thread_act_t looked;
static uint64_t* seen;
static _Atomic uint32_t n_seen;
static _Atomic int looks_on;
static void* look(void* p) {
    uint64_t last = 0;
    unsigned r = 12345;
    for (;;) {
        r = r * 1103515245 + 12345;
        usleep(150 + (r >> 16) % 300);
        if (!looks_on) continue;
        thread_basic_info_data_t b;
        mach_msg_type_number_t m = THREAD_BASIC_INFO_COUNT;
        if (thread_suspend(looked) != KERN_SUCCESS) return NULL;
        arm_thread_state64_t s;
        mach_msg_type_number_t k = ARM_THREAD_STATE64_COUNT;
        kern_return_t ok = thread_get_state(looked, ARM_THREAD_STATE64, (thread_state_t)&s, &k);
        thread_info(looked, THREAD_BASIC_INFO, (thread_info_t)&b, &m);
        int on = looks_on;
        thread_resume(looked);
        uint64_t t = b.user_time.seconds * 1000000ull + b.user_time.microseconds + b.system_time.seconds * 1000000ull + b.system_time.microseconds;
        if (on && ok == KERN_SUCCESS && t - last > 50 && n_seen < 1000000) {
            seen[2 * n_seen] = arm_thread_state64_get_pc(s) - _dyld_get_image_vmaddr_slide(0);
            seen[2 * n_seen + 1] = arm_thread_state64_get_lr(s) - _dyld_get_image_vmaddr_slide(0);
            n_seen++;
        }
        last = t;
    }
}
void gm_look(void) {
    looked = mach_thread_self();
    seen = malloc(16000000);
    pthread_t t;
    pthread_create(&t, NULL, look, NULL);
    pthread_detach(t);
}
void gm_on(int on) { looks_on = on; }
void gm_looked(const char* to) {
    FILE* f = fopen(to, "w");
    for (uint32_t i = 0; i < n_seen; i++) fprintf(f, "0x%llx 0x%llx\n", seen[2 * i], seen[2 * i + 1]);
    fclose(f);
    n_seen = 0;
}
