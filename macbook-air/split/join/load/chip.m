// chip SECONDS: how busy the fast cores, slow cores and the GPU were, at what clock, and how much power went where. No root needed.
#import <Foundation/Foundation.h>
#include <dlfcn.h>
typedef CFTypeRef Sub;
static CFDictionaryRef (*CopyGroup)(CFStringRef,CFStringRef,uint64_t,uint64_t,uint64_t);
static void (*Merge)(CFMutableDictionaryRef,CFDictionaryRef,CFTypeRef);
static Sub (*Create)(void*,CFMutableDictionaryRef,CFMutableDictionaryRef*,uint64_t,CFTypeRef);
static CFDictionaryRef (*Sample)(Sub,CFMutableDictionaryRef,CFTypeRef);
static CFDictionaryRef (*Delta)(CFDictionaryRef,CFDictionaryRef,CFTypeRef);
static CFStringRef (*Group)(CFDictionaryRef),(*SubGroup)(CFDictionaryRef),(*Name)(CFDictionaryRef),(*Unit)(CFDictionaryRef),(*StName)(CFDictionaryRef,int);
static int (*StCount)(CFDictionaryRef); static int64_t (*StRes)(CFDictionaryRef,int),(*Val)(CFDictionaryRef,int);
#define G(v,n) *(void**)&v=dlsym(h,n); if(!v){printf("no %s\n",n);return 1;}
int main(int c,char**a){ @autoreleasepool{
 void*h=dlopen("/usr/lib/libIOReport.dylib",RTLD_NOW); if(!h){printf("%s\n",dlerror());return 1;}
 G(CopyGroup,"IOReportCopyChannelsInGroup")G(Merge,"IOReportMergeChannels")G(Create,"IOReportCreateSubscription")G(Sample,"IOReportCreateSamples")G(Delta,"IOReportCreateSamplesDelta")
 G(Group,"IOReportChannelGetGroup")G(SubGroup,"IOReportChannelGetSubGroup")G(Name,"IOReportChannelGetChannelName")G(Unit,"IOReportChannelGetUnitLabel")G(StName,"IOReportStateGetNameForIndex")G(StCount,"IOReportStateGetCount")G(StRes,"IOReportStateGetResidency")G(Val,"IOReportSimpleGetIntegerValue")
 double secs=c>1?atof(a[1]):5; BOOL all=c>2;
 CFDictionaryRef e=CopyGroup(CFSTR("Energy Model"),NULL,0,0,0),p=CopyGroup(CFSTR("CPU Stats"),NULL,0,0,0),g=CopyGroup(CFSTR("GPU Stats"),NULL,0,0,0);
 CFMutableDictionaryRef m=CFDictionaryCreateMutableCopy(NULL,0,e); if(p)Merge(m,p,NULL); if(g)Merge(m,g,NULL);
 CFMutableDictionaryRef sd=NULL; Sub s=Create(NULL,m,&sd,0,NULL); if(!s){printf("no subscription\n");return 1;}
 CFDictionaryRef x=Sample(s,sd,NULL); [NSThread sleepForTimeInterval:secs]; CFDictionaryRef y=Sample(s,sd,NULL),d=Delta(x,y,NULL);
 for(NSDictionary*ch in ((__bridge NSDictionary*)d)[@"IOReportChannels"]){ CFDictionaryRef k=(__bridge CFDictionaryRef)ch;
  NSString*gr=(__bridge NSString*)Group(k),*sg=(__bridge NSString*)SubGroup(k),*n=(__bridge NSString*)Name(k),*u=(__bridge NSString*)Unit(k);
  if([gr isEqual:@"Energy Model"]){ double v=Val(k,0); NSString*t=[u stringByTrimmingCharactersInSet:NSCharacterSet.whitespaceCharacterSet]; double f=[t isEqual:@"mJ"]?1e-3:[t isEqual:@"uJ"]?1e-6:[t isEqual:@"nJ"]?1e-9:1; double w=v*f/secs; if(w>0.05||all) printf("power %-22s %6.2f W\n",n.UTF8String,w); }
  else if([sg containsString:@"Performance States"]&&StCount(k)>1){ double t=0,idle=0; int N=StCount(k); for(int i=0;i<N;i++){double r=StRes(k,i);t+=r; NSString*q=(__bridge NSString*)StName(k,i); if([q isEqual:@"IDLE"]||[q isEqual:@"OFF"]||[q isEqual:@"DOWN"])idle+=r;}
   if(t<=0)continue; printf("%-9s %-34s %-10s busy %5.1f%%:",gr.UTF8String,sg.UTF8String,n.UTF8String,100*(1-idle/t));
   for(int i=0;i<N;i++){double r=StRes(k,i)/t*100; NSString*q=(__bridge NSString*)StName(k,i); if(r>=3&&!([q isEqual:@"IDLE"]||[q isEqual:@"OFF"]||[q isEqual:@"DOWN"]))printf(" %s %.0f%%",q.UTF8String,r);} printf("\n"); }
 }}return 0;}
