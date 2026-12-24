#include <stdio.h>
#include <time.h>
#include <stdlib.h>
#include <pthread.h>
#include <pthread/qos.h>
int pthread_cpu_number_np(size_t*);
#include <mach/mach_time.h>
#include <unistd.h>
static double now(){struct timespec t;clock_gettime(CLOCK_MONOTONIC,&t);return t.tv_sec+t.tv_nsec*1e-9;}
static double cpu(){struct timespec t;clock_gettime(CLOCK_THREAD_CPUTIME_ID,&t);return t.tv_sec+t.tv_nsec*1e-9;}
int main(int c,char**v){ int q=atoi(v[1]); if(q) pthread_set_qos_class_self_np(q,0);
 for(int r=0;r<3;r++){double a=now(),b=cpu();volatile double x=1;double y=1;long n=0;while(now()-a<1.0){for(int i=0;i<100000;i++)y=y*1.0000001+0.1;n++;}x=y;
 size_t core;pthread_cpu_number_np(&core);printf("qos %d: core %zu, %.1f M steps a CPU second, had a core %.0f%% of the time\n",q,core,n*0.1/(cpu()-b),100*(cpu()-b)/(now()-a));}}
