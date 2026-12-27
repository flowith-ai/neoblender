// CPU-only coordinator. Does not import Metal. Only "run" can create a device worker.
#import <Foundation/Foundation.h>
#include <CommonCrypto/CommonDigest.h>
#include <mach/mach_time.h>
#include <libproc.h>
#include <fcntl.h>
#include <sys/mman.h>
#include <sys/file.h>
#include <sys/sysctl.h>
#include <dispatch/dispatch.h>
#include <cerrno>
#include <cstdint>
#include <thread>
#include <sys/wait.h>
#include <sys/stat.h>
#include <sys/mount.h>
#include <spawn.h>
#include <unistd.h>
#include <zlib.h>
#include <algorithm>
#include <array>
#include <chrono>
#include <cmath>
#include <filesystem>
#include <fstream>
#include <iomanip>
#include <iostream>
#include <map>
#include <set>
#include <sstream>
#include <stdexcept>
#include <string>
#include <vector>
#include "color.hpp"
using std::string;
using std::vector;
namespace fs=std::filesystem;
using Dict = NSDictionary*;
using Clock=std::chrono::steady_clock;
static const vector<string> names={"phone-365","monster-17431","classroom-17431","monster-69061","classroom-69061","monster-91387","classroom-91387","junk-shop-17431"};
static constexpr int scenes=8;
static constexpr int W[]={1280,1080,1920,1080,1920,1080,1920,2160}, H[]={720,1080,1080,1080,1080,1080,1080,1080};
static constexpr int spp[]={256,96,96,96,96,96,96,96};
static constexpr int seeds[]={365,17431,17431,69061,69061,91387,91387,17431};
static bool isPhone(int i){return i==0;}
static bool captureJob(int i){return i==1 || i==2;}
static int pilot(int){return 80;}
static int minimum(int){return 64;}
static string sceneName(int i){const auto &k=names.at(i);return k.substr(0,k.rfind('-'));}
static const string head="e09ef08951a51a68380907cac453c08f4614f8dd";
static constexpr size_t packageFiles=342;
static const string transport="0.0,10.0,1.0,12,4,4,12,0,8";
static NSString* pixelFilter(int i){return sceneName(i)=="classroom"?@"GAUSSIAN":@"BLACKMAN_HARRIS";}
static const string banner="id\tstatus\tgpu_start_s\tgpu_end_s\tgpu_ms\tsubmit_ns\tcallback_ns\tlabel";
static void need(bool ok,const string& message){if(!ok) throw std::runtime_error(message);}
static string s(NSString* x){need([x isKindOfClass:NSString.class],"missing string");return x.UTF8String;}
static NSString* ns(const string& x){return [NSString stringWithUTF8String:x.c_str()];}
static volatile sig_atomic_t cancelFlag=0;
static int firstScene=0;
static string batchRoot=".";
static string resultsRoot="results";
static string workerDir(int i){return "results/"+names.at(i);}
static void selectBatch(int argc,char**){need(argc==2,"use verify, run or check without extra arguments");}
static double sec(){return std::chrono::duration<double>(Clock::now().time_since_epoch()).count();}
static string pathFor(int i){return resultsRoot+"/"+names.at(i);}
static string readAll(const string& path){
    std::ifstream in(path,std::ios::binary); need(in.good(),"Cannot open "+path);
    std::ostringstream b; b<<in.rdbuf(); return b.str();
}
static void save(const string& f,const void* data,size_t bytes){
    std::ofstream out(f,std::ios::binary);
    out.write((const char*)data,bytes);out.close();need(out.good(),"Write failed "+f);
}
static void saveText(const string& f,const string& b){save(f,b.data(),b.size());}
static id parse(const string& b){
    NSData* data=[NSData dataWithBytes:b.data() length:b.size()];
    id x=[NSJSONSerialization JSONObjectWithData:data options:0 error:nil];need(x!=nil,"invalid JSON");return x;
}
static Dict object(const string& b){id x=parse(b);need([x isKindOfClass:NSDictionary.class],"expected object");return x;}
static void dump(const string& path,id a){
    NSData* d=[NSJSONSerialization dataWithJSONObject:a options:NSJSONWritingPrettyPrinted|NSJSONWritingSortedKeys error:nil];
    need(d && [d writeToFile:ns(path) atomically:YES],"JSON write failed: "+path);
}
static string sha(const string& file){
    std::ifstream f(file,std::ios::binary);need(f.good(),"missing: "+file);
    CC_SHA256_CTX ctx;CC_SHA256_Init(&ctx);
    vector<char> b(1024*1024);
    while(f){f.read(b.data(),b.size()); CC_SHA256_Update(&ctx,b.data(),(CC_LONG)f.gcount());}
    need(f.eof(),"read failed: "+file);
    unsigned char v[32];CC_SHA256_Final(v,&ctx);
    std::ostringstream out;for(auto c:v)out<<std::hex<<std::setw(2)<<std::setfill('0')<<int(c);return out.str();
}
static bool relativeName(const string& p){
    return !p.empty() && p[0]!='/' && p.find("..")==string::npos && p.find('\n')==string::npos;
}
static void seal(){
    std::ifstream f("SHA256SUMS"); need(f.good(),"Open the extracted package root first.");
    std::set<string> files;string line;
    while(std::getline(f,line)){
        need(line.size()>66 && line.substr(64,2)=="  ","bad manifest record");
        const string p=line.substr(66);
        need(relativeName(p) && files.insert(p).second && !fs::is_symlink(p) && fs::is_regular_file(p),"missing, duplicate or unsafe member: "+p);
        need(sha(p)==line.substr(0,64),"SHA-256 mismatch: "+p);
    }
    for(const char* top:{"bin","lib","color","scenes","tools","jobs"}){
        need(!fs::is_symlink(top),"symlink root");
        for(const auto& item:fs::recursive_directory_iterator(top)){
            auto p=item.path().string();
            need(!item.is_symlink(),"unexpected symlink "+p);
            if(item.is_regular_file() && item.path().filename()!=".DS_Store"){
                need(files.count(p),"unsealed file: "+p);
            }
        }
    }
    need(f.eof() && files.size()==packageFiles,"unexpected manifest size");
    need(head.size()==40 && head.find_first_not_of("0123456789abcdef")==string::npos,"unresolved revision");
    std::cout<<"Verified "<<files.size()<<" SHA-256 entries."<<std::endl;
}
static vector<string> argsOf(Dict j){
    need([j[@"argv"] isKindOfClass:NSArray.class],"missing command");
    vector<string> v;for(NSString *a in j[@"argv"])v.push_back(s(a));return v;
}
static Dict job(int i){return object(readAll("jobs/"+names.at(i)+".json"));}
// Reject strings, bools and fractional sample counts that intValue would silently coerce.
static bool boolean(id x){
    return [x isKindOfClass:NSNumber.class] && CFGetTypeID((__bridge CFTypeRef)x)==CFBooleanGetTypeID();
}
static bool flag(id x,bool want=true){return boolean(x) && bool([x boolValue])==want;}
static double number(id x){
    need([x isKindOfClass:NSNumber.class] && !boolean(x) && std::isfinite([x doubleValue]),"invalid numeric field");
    return [x doubleValue];
}
static bool arrayOf(id x,NSUInteger n){return [x isKindOfClass:NSArray.class] && [x count]==n;}
static Dict asDict(id x){need([x isKindOfClass:NSDictionary.class],"expected object");return x;}
static void validatePlan(int i, Dict j){
    auto a=argsOf(j);
    bool phone=isPhone(i);
    auto key=names.at(i);
    auto path="scenes/"+sceneName(i);
    vector<string> want=phone?vector<string>{"bin/gpu_bench","still","scenes/phone/phone_dark.nb","1280","720","256","1",workerDir(i)}:
        vector<string>{"bin/instanced",path,std::to_string(spp[i]),std::to_string(seeds[i]),"1","live"};
    need(a==want && s(j[@"id"])==key && s(j[@"revision"])==head,"unexpected command or revision");
    need(number(j[@"width"])==W[i] && number(j[@"height"])==H[i] && number(j[@"seed"])==seeds[i] &&
         number(j[@"spp"])==spp[i] && number(j[@"runs"])==1 && number(j[@"timeout_seconds"])==599 &&
         number(j[@"minimum"])==minimum(i) && number(j[@"pilot"])==pilot(i) && flag(j[@"can_stop_early"]) &&
         flag(j[@"timing_valid"],false) && [j[@"stage"] isEqual:@"fixed"],"wrong camera plan");
    Dict e=asDict(j[@"env"]);
    for(NSString *k in e){
        const string name=s(k),value=s(e[k]);
        need((name.starts_with("NB_")||name.starts_with("HB_")||name.starts_with("BENCH_")||
             name=="SEED"||name=="DENOISE"||name=="RAYON_NUM_THREADS"||name=="NEOBLENDER_DAEMON"||
             name=="PYTHONDONTWRITEBYTECODE"||name=="INTEGRATED_FOOTPRINT") &&
             name.find('=')==string::npos && (value.empty()||relativeName(value)), "unsafe variable "+name);
    }
    need([e[@"NB_CORE_PACED"] isEqual:@"1"] && [e[@"NB_BENCH_STOP_ON_RESET"] isEqual:@"1"] &&
         [e[@"NB_REVIEW_GUARD_MS"] isEqual:@"100"] && [e[@"NB_GUIDE_BOUNDED"] isEqual:@"1"] &&
         [e[@"NB_CORE_TRACE_PATHS"] isEqual:@"65536"] && [e[@"NB_CORE_BANDS"] isEqual:@"bounded"] &&
         [e[@"NB_OIDN_LIB"] isEqual:@"lib/libOpenImageDenoise.dylib"] &&
         [e[@"NB_OIDN_DEVICE"] isEqual:@"metal"] && [e[@"NB_OIDN_QUALITY"] isEqual:@"high"] &&
         [e[@"NB_OIDN_PREFILTER"] isEqual:@"accurate"] && [e[@"NB_OIDN_VERIFY_GUIDES"] isEqual:@"1"] &&
         [e[@"NB_INSTANCED_DETAIL"] isEqual:@"0"] && [e[@"NB_CAMERA_MIN_SAMPLES"] isEqual:@"0"] &&
         [e[@"NB_INSTANCED_NOISE"] isEqual:@"0.009999999776482582"] &&
         [e[@"NB_CAMERA_EXPOSURE"] isEqual:@"1.0"] && [e[@"NB_CACHE_DIR"] isEqual:ns(workerDir(i)+"/cache")],
         "GPU or adaptive policy mismatch");
    if(captureJob(i)){
        need([e[@"NB_STAN3_TEST_COUNTS"] isEqual:@"1"] &&
             [e[@"NB_DUMP_AOV"] isEqual:ns(workerDir(i)+"/diagnostic")],"capture policy");
    }else{
        need(!e[@"NB_STAN3_TEST_COUNTS"] && !e[@"NB_DUMP_AOV"],"unexpected capture");
    }
    if(phone){
        need([e[@"DENOISE"] isEqual:@"1"] && [e[@"SEED"] isEqual:@"365"] && [e[@"NB_DEBUG"] isEqual:@"1"] &&
             [e[@"BENCH_REQUIRE_GPU"] isEqual:@"1"] && [e[@"NB_BENCH_LINEAR"] isEqual:@"1"] &&
             [e[@"BENCH_DEVICE"] isEqual:@"gpu"] && [e[@"NB_DEVICE"] isEqual:@"gpu"] &&
             [e[@"NB_ADAPTIVE"] isEqual:@"0"] && [e[@"NB_UNIFORM_CAMERA"] isEqual:@"1"] &&
             [e[@"BENCH_FRAME"] isEqual:@"0"] && [e[@"BENCH_GLASS_SPP"] isEqual:@"0"] &&
             [e[@"NB_SCENE_TRANSPORT"] isEqual:ns(transport)],"Phone policy");
    }else{
        need(s(j[@"scene"])==sceneName(i) && s(j[@"path"])==path && [j[@"pixel_filter"] isEqual:pixelFilter(i)] &&
             number(j[@"frame"])==1 && number(j[@"film_bytes"])==48 && number(j[@"clean_bytes"])==12 &&
             flag(j[@"ao"],false) && flag(j[@"compositor"],false) && j[@"border"]==NSNull.null &&
             [j[@"passes"] isEqual:@[@0]] && [j[@"live_stdin"] isEqual:@"FRAME 0\n"] &&
             [e[@"NB_LIVE_FILM"] isEqual:@"1"] && [e[@"NB_FILM_FD"] isEqual:@"60"] && [e[@"NB_DENOISED_FD"] isEqual:@"61"] &&
             [e[@"NB_INSTANCED_GUIDES"] isEqual:@"1"] && [e[@"NB_INSTANCED_AO"] isEqual:@"0"],"live film profile: "+key);
    }
}
static void validateJob(int i, Dict j){
    validatePlan(i,j);
    auto a=argsOf(j);
    need(access(a[0].c_str(),X_OK)==0 && sha(a[0])==s(j[@"binary_sha256"]),"executable permission or hash: "+a[0]);
    if(isPhone(i)){
        string src=readAll(a[2]);
        need(src.find("shot(\"hero_dark\"")!=string::npos && src.find("body = extrude(")!=string::npos,"Phone input");
    }else{
        auto path=a[1];
        need(sha(path+"/native.json")==s(j[@"native_sha256"]),"wrong native export");
        auto scene=object(readAll(path+"/native.json"));
        need(number(scene[@"width"])==W[i] && number(scene[@"height"])==H[i] && [scene[@"camera"] count]>=9 &&
             [scene[@"assets"] count]>0 && !scene[@"border"] && scene[@"camera_passes"]==NSNull.null &&
             number(scene[@"frame"])==1 && [scene[@"pixel_filter"] isEqual:pixelFilter(i)] &&
             [scene[@"view_layer"] isEqual:j[@"layer"]],"scene data: "+names[i]);
        need(fs::file_size(path+"/corners.bin")>0 && fs::file_size(path+"/instances.bin")>0,"missing geometry");
    }
}
static void inspectPlan(){
    for(int i=0;i<scenes;i++) @autoreleasepool {
        auto j=job(i);validateJob(i,j);
        std::cout<<names.at(i)<<"  "<<W[i]<<"x"<<H[i]<<"  ";
        for(auto &p:argsOf(j))std::cout<<p<<' ';
        std::cout<<" [dry]"<<std::endl;
    }
}
// No graphics APIs are used to encode or check PNG pixels.
static void be32(string& out,uint32_t n){uint32_t x=htonl(n);out.append((char*)&x,4);}
static void chunk(string& out,const char* type,const string& data){
    be32(out,(uint32_t)data.size());size_t start=out.size();out.append(type,4);out+=data;
    be32(out,crc32(0,(Bytef*)out.data()+start,(uInt)data.size()+4));
}
static string png(const vector<unsigned char>& rgb,int w,int h){
    string data;data.reserve((w*3+1)*h);
    for(int y=0;y<h;y++){data.push_back(0);data.append((char*)&rgb[y*w*3],w*3);}
    uLongf n=compressBound(data.size()); string z(n,'\0');
    need(compress2((Bytef*)z.data(),&n,(const Bytef*)data.data(),data.size(),4)==Z_OK,"PNG compression failed");z.resize(n);
    string out="\x89PNG\r\n\x1a\n",header;
    be32(header,w);be32(header,h);header.append("\x08\x02\x00\x00\x00",5);
    chunk(out,"IHDR",header);chunk(out,"sRGB",string(1,0));chunk(out,"IDAT",z);chunk(out,"IEND",{});return out;
}
static vector<float> readPlane(const string& file,int w,int h){
    size_t bytes=size_t(w)*h*12;
    need(fs::file_size(file)==bytes,"short or oversized film: "+file);
    vector<float> v(bytes/4);std::ifstream in(file,std::ios::binary);
    in.read((char*)v.data(),bytes);need(in.good(),"linear read failed");return v;
}
static void checkPlane(const vector<float>& v){
    float hi=-INFINITY,lo=INFINITY; for(float c:v){need(std::isfinite(c),"invalid or unwritten pixel");hi=std::max(hi,c);lo=std::min(lo,c);}
    need(hi>0 && hi>lo,"blank frame");
}
static string displayPNG(int i,vector<float> v){
    checkPlane(v);int w=W[i],h=H[i];
    vector<unsigned char> rgb(w*h*3);
    display(sceneName(i),v.data(),rgb.data(),w,h);
    auto [l,r]=std::minmax_element(rgb.begin(),rgb.end());need(*l!=*r,"blank PNG");
    return png(rgb,w,h);
}

static double spaceGiB(){struct statfs st;need(statfs(".",&st)==0,"df failed");return double(st.f_bavail)*st.f_bsize/1073741824.;}
static void checkSpace(){need(spaceGiB()>4,"less than 4 GiB free");}
static string sysout(NSString* path, NSArray* args){
    NSTask *p=[NSTask new];p.executableURL=[NSURL fileURLWithPath:path];p.arguments=args;
    p.environment=@{@"PATH":@"/usr/bin:/bin:/usr/sbin:/sbin",@"LC_ALL":@"C"};
    NSPipe *pipe=[NSPipe pipe];p.standardOutput=pipe;p.standardError=[NSFileHandle fileHandleWithNullDevice];
    NSError *err=nil;
    need([p launchAndReturnError:&err],"unable to run "+s(path));
    NSData* out=[pipe.fileHandleForReading readDataToEndOfFile];[p waitUntilExit];
    need(p.terminationStatus==0,"failed: "+s(path));
    return string((const char*)out.bytes,out.length);
}
// Read-only checks on the destination. Never claim a Studio lease.
static Dict sampleGPU(){
    string b=sysout(@"/usr/sbin/ioreg",@[@"-a",@"-r",@"-l",@"-c",@"AGXAccelerator"]);
    id all=[NSPropertyListSerialization propertyListWithData:[NSData dataWithBytes:b.data() length:b.size()] options:NSPropertyListImmutable format:nil error:nil];
    need([all isKindOfClass:NSArray.class] && [all count]==1,"Apple GPU counters unavailable");
    Dict dev=all[0];id u=dev[@"PerformanceStatistics"][@"Device Utilization %"];
    need([u isKindOfClass:NSNumber.class] && [u doubleValue]>=0 && [u doubleValue]<=100,"invalid GPU load");
    NSMutableDictionary* clients=[NSMutableDictionary dictionary];
    for(Dict c in dev[@"IORegistryEntryChildren"]){
        NSString* n=c[@"IOUserClientCreator"]; if(![n isKindOfClass:NSString.class])continue;
        id usage=c[@"AppUsage"]; if([usage isKindOfClass:NSDictionary.class]) usage=@[usage];
        if(![usage isKindOfClass:NSArray.class])continue;
        for(Dict d in usage)if([d isKindOfClass:NSDictionary.class] && d[@"accumulatedGPUTime"])
            clients[n]=@([clients[n] unsignedLongLongValue]+[d[@"accumulatedGPUTime"] unsignedLongLongValue]);
    }
    return @{@"time":@(sec()),@"util":u,@"clients":clients};
}
// All swap values are raw bytes. Hold the start-of-batch baseline across
// stages (including skips); do not hide swap retained by the previous scene.
using Bytes=uint64_t;
static constexpr Bytes swapLimit=12'000'000'000ULL;
struct Memory {
    int level=0;
    Bytes used=0;
};
static Memory initial;
static Memory systemMemory(){
    int level=0;size_t n=sizeof(level);
    need(sysctlbyname("kern.memorystatus_vm_pressure_level",&level,&n,nullptr,0)==0 &&
         n==sizeof(level) && (level==1||level==2||level==4),"cannot read macOS memory pressure");
    struct xsw_usage x={};n=sizeof(x);
    need(sysctlbyname("vm.swapusage",&x,&n,nullptr,0)==0 && n==sizeof(x) &&
         x.xsu_used<=x.xsu_total,"cannot read swap usage");
    return {level,x.xsu_used};
}
static Bytes growth(Memory m){return m.used>initial.used ? m.used-initial.used : 0;}
static bool critical(Memory m){return m.level==DISPATCH_MEMORYPRESSURE_CRITICAL;}
static bool over(Memory m){return critical(m)||growth(m)>=swapLimit;}
struct MemoryLog {
    string file;
    Memory last{};
    Bytes peak=0;
    double t0=sec();
    std::ofstream stream;
    explicit MemoryLog(const string& p):file(p+"/memory.tsv"),stream(file){
        need(stream.good(),"cannot write memory log");
        stream<<"elapsed_s\tpressure\tswap_used_bytes\tgrowth_bytes\tbaseline_bytes\n";
    }
    void flush(){stream.flush();need(stream.good(),"write memory log");}
    bool record(){
        last=systemMemory();
        peak=std::max(peak,last.used);
        stream<<std::fixed<<std::setprecision(3)<<sec()-t0<<'\t'<<last.level<<'\t'
              <<last.used<<'\t'<<growth(last)<<'\t'<<initial.used<<'\n';
        flush();return over(last);
    }
};
enum class Gate {ready,busy,pressure};
static void pauseUntil(double t){
    while(!cancelFlag){
        auto left=t-sec();if(left<=0)return;
        usleep((useconds_t)std::min(100000.,left*1e6+1));
    }
}
static NSArray* renderers(){
    const std::set<string> block={"stan3","Blender","blender","cycles","instanced","instanced-old","gpu_bench","neoblender","production","ffmpeg"};
    NSMutableArray* found=[NSMutableArray array];
    string cmd;std::istringstream lines(sysout(@"/bin/ps",@[@"-ax",@"-o",@"pid=,comm="]));
    while(getline(lines,cmd)){
        std::istringstream row(cmd);int pid=-1;row>>pid;std::getline(row,cmd);
        if(cmd.empty()||pid==getpid())continue;
        string leaf=fs::path(cmd.substr(std::min(cmd.size(),cmd.find_first_not_of(" \t")))).filename().string();
        if(block.count(leaf))[found addObject:ns(leaf)];
    }
    return found;
}
static Gate idle(const string& report,MemoryLog& memory){
    NSMutableArray* samples=[NSMutableArray array];
    double start=sec(),due=start;
    Dict prev=nil;int quiet=0;
    Gate state=Gate::busy;
    while(!cancelFlag && due<=start+120){
        pauseUntil(due);
        if(cancelFlag||sec()>start+120)break;
        @autoreleasepool {
            auto now=sampleGPU();
            const double measured=sec();
            due=measured+1.;
            NSArray* others=renderers();
            bool pressure=memory.record();
            NSMutableDictionary* active=[NSMutableDictionary dictionary];
            if(prev){
                double d=[now[@"time"] doubleValue]-[prev[@"time"] doubleValue];
                need(d>0,"GPU observation clock invalid");
                for(NSString *key in now[@"clients"]){
                    if(!prev[@"clients"][key])continue;
                    double pct=([now[@"clients"][key] doubleValue]-[prev[@"clients"][key] doubleValue])/(d*1e7);
                    if(pct>=0.1)active[key]=@(pct);
                }
            }
            // Diagnostic per-client counters can lag. The device percentage,
            // not the previous frame or a single client's delta, gates entry.
            quiet=([now[@"util"] doubleValue]<=10 && others.count==0)?quiet+1:0;
            [samples addObject:@{@"elapsed_s":@(measured-start),@"device_pct":now[@"util"],
              @"clients_pct":active,@"other_workers":others,@"quiet":@(quiet),@"pressure":@(pressure)}];
            prev=now;
            if(quiet>=4 && !pressure && sec()<=start+120){state=Gate::ready;break;}
        }
    }
    if(state!=Gate::ready && !cancelFlag){
        pauseUntil(start+120);
        if(quiet>=4 && over(memory.last))state=Gate::pressure;
    }
    dump(report,@{@"samples":samples,@"busy":@(state==Gate::busy),@"gate_version":@2,
                  @"waited_s":@(sec()-start),@"admitted":@(state==Gate::ready)});
    return state;
}
static void verifyGate(Dict gate){
    NSArray* a=gate[@"samples"];
    need(number(gate[@"gate_version"])==2,"missing current admission evidence");
    need([a isKindOfClass:NSArray.class] && flag(gate[@"busy"],false) &&
        a.count>=4 && flag(gate[@"admitted"]),"invalid start");
    double last=-2.;
    for(NSUInteger k=a.count-4;k<a.count;k++){
        Dict m=asDict(a[k]);double pct=number(m[@"device_pct"]),t=number(m[@"elapsed_s"]);
        need(pct>=0 && pct<=10 && arrayOf(m[@"other_workers"],0),"contested start");
        need(t>=0 && t<=120 && t-last>=0.99999,"invalid gate interval");
        last=t;
    }
    need(flag(a[a.count-1][@"pressure"],false),"memory pressure at admission");
}


struct Plane {
    int fd=-1; size_t n=0; void* mem=MAP_FAILED;
    void init(size_t bytes,bool poison){
        int pg=getpagesize();n=(bytes+pg-1)/pg*pg;
        char name[32];snprintf(name,sizeof name,"/nb%08x%08x",arc4random(),arc4random());
        fd=shm_open(name,O_RDWR|O_CREAT|O_EXCL,0600); need(fd>=3,"shm_open");
        need(shm_unlink(name)==0 && ftruncate(fd,n)==0,"shm size");
        struct stat st={};need(fstat(fd,&st)==0 && (st.st_mode & S_IFMT)==0 && !st.st_ino && !st.st_nlink && size_t(st.st_size)==n,"Darwin shm expected");
        if(poison){
            mem=mmap(nullptr,n,PROT_READ|PROT_WRITE,MAP_SHARED,fd,0);
            need(mem!=MAP_FAILED,"shm mapping");
            std::fill_n((float*)mem,bytes/4,NAN);
        }
    }
    ~Plane(){if(mem!=MAP_FAILED)munmap(mem,n);if(fd>=0)close(fd);}
};
enum Outcome {good, noImage, fault, unavailable, memorySkip};
static int next(int scene,Outcome o){
    if(scene<0 || scene+1>=scenes)return -1;
    return (o==good || o==memorySkip || o==noImage) ? scene+1 : -1;
}
static void testPolicy(){
    for(int i=0;i<scenes;i++){
        need(next(i,unavailable)==-1 && next(i,fault)==-1,"stop policy");
        for(auto state:{good,memorySkip,noImage})
            need(next(i,state)==(i+1<scenes?i+1:-1),"fixed order, no retry");
    }
}
static bool has(const string& b,const string& p){return b.find(p)!=string::npos;}
static string valueLine(const string& log,const string& prefix){
    std::istringstream a(log);string line,res;int n=0;
    while(getline(a,line))if(line.starts_with(prefix)){res=line.substr(prefix.size());n++;}
    need(n==1,"missing/duplicate "+prefix);return res;
}
static bool failedMetal(const string& b){
    for(auto x:{"hardware exception","out of GPU memory","InnocentVictim","ImpactingInteractivity","Metal command buffer error","GPU Hang","STAN3_STOP","NB_REVIEW_LIMIT","NB_REVIEW_INTERRUPTED","NB_OIDN_LIMIT","kIOGPU","MTLCommandBufferError","GPU hang","GPU Hang","device lost","Device Removed","Command Buffer execution failed","GPU benchmark failed","Metal error","Metal failed","GPU error","GPU failed","GPU timeout","Metal timeout","GPU reset","invalid Metal","Metal command failed","retrying Metal","resumed interrupted Metal pass","falling back to CPU","using CPU instead","rt=0"}) if(has(b,x))return true;
    return false;
}
static string deviceName(const string& log){
    auto observer=valueLine(log,"STAN3_OBSERVER ready rt=1 device=");
    auto worker=valueLine(log,"NB_REVIEW_DEVICE rt=1 limit_ms=100 name=");
    size_t a=observer.rfind(" recommended="), b=worker.rfind(" registry=");
    need(a!=string::npos && b!=string::npos && worker.starts_with("Apple M") &&
         observer.substr(0,a)==worker.substr(0,b),"observer and worker device disagreement");
    auto registry=worker.substr(b+10);
    need(!registry.empty() && registry.find_first_not_of("0123456789")==string::npos &&
         registry.find_first_not_of("0")!=string::npos,"invalid device registry");
    need(valueLine(log,"NB_REVIEW_POLICY ")=="audit_ms=100 hard_ms=none","wrong command policy");
    return worker.substr(0,b);
}
static size_t verifyTimes(const string& b,const string& log){
    need(!failedMetal(log),"GPU failure marker");
    deviceName(log);
    unsigned long long count=0,submitted=0,timed=0;double peak=0;
    need(sscanf(valueLine(log,"NB_REVIEW_COMMANDS ").c_str(),"count=%llu peak_ms=%lf submitted=%llu",&count,&peak,&submitted)==3 &&
         sscanf(valueLine(log,"STAN3_TIMED ").c_str(),"count=%llu",&timed)==1 &&
         timed==count && count==submitted && count>0 && count<10000000 && peak>0 && std::isfinite(peak),"incomplete command totals");
    unsigned long long slow=0;
    need(sscanf(valueLine(log,"NB_REVIEW_AUDIT ").c_str(),"slow=%llu",&slow)==1 && slow<=count,"missing command audit");
    std::set<unsigned long long> marked;
    std::istringstream audit(log);string row;
    while(getline(audit,row))if(row.starts_with("NB_REVIEW_SLOW ")){
        unsigned long long serial=0;double elapsed=0;
        need(sscanf(row.c_str(),"NB_REVIEW_SLOW i=%llu ms=%lf",&serial,&elapsed)==2 &&
             serial>0 && serial<=count && marked.insert(serial).second && std::isfinite(elapsed) &&
             elapsed>=100 && elapsed<=peak+.002,"invalid slow-command receipt");
    }
    need(marked.size()==slow,"slow-command audit mismatch");
    size_t above=0,atOrAbove=0;
    vector<char> seen(count+1,0);size_t n=0;double top=0;
    std::istringstream stream(b); string line;
    need(getline(stream,line) && line==banner,"invalid command record");
    while(getline(stream,line)){
        unsigned long long idNum=0,f=0,g=0;long status=0;double a=0,c=0,d=0;
        need(sscanf(line.c_str(),"%llu\t%ld\t%lf\t%lf\t%lf\t%llu\t%llu",&idNum,&status,&a,&c,&d,&f,&g)==7 &&
             idNum>=1 && idNum<=count && !seen[idNum] && status==4 && c>a && a>0 && d>0 && f>0 && g>=f &&
             std::abs((c-a)*1000.-d)<0.002,"failed, duplicate, or invalid Metal timestamp");
        seen[idNum]=1;n++;top=std::max(top,d);
        // Durations in the trace have been rounded to six decimal places.
        above+=d>100.;atOrAbove+=d>=100.;
    }
    need(n==count && std::abs(top-peak)<0.002 && above<=slow && slow<=atOrAbove,
         "timings do not match worker");
    return n;
}
static bool cameraTarget(id x){return float(number(x))==.01f;}
static Dict distribution(int i,Dict d){
    const int cap=spp[i], pixels=W[i]*H[i];
    need(number(d[@"cap"])==cap && number(d[@"minimum"])==minimum(i) && number(d[@"pilot"])==pilot(i) &&
         number(d[@"step"])==16 && number(d[@"exposure"])==1 && cameraTarget(d[@"target"]),
         "camera policy mismatch");
    NSArray* counts=d[@"histogram"];
    need(arrayOf(counts,cap+1),"wrong histogram length");
    int lo=0,hi=0;
    int64_t count=0,work=0;
    for(int k=0;k<=cap;k++){
        double n=number(counts[k]);
        need(n>=0 && n<=pixels && n==std::floor(n),"invalid histogram count");
        if(n==0)continue;
        need(k>=pilot(i) && k%16==0,"impossible sample count");
        if(!lo)lo=k;
        hi=k;
        count+=int64_t(n);work+=int64_t(n)*k;
    }
    const double mean=double(work)/pixels;
    need(count==pixels && number(d[@"min"])==lo && number(d[@"max"])==hi &&
         std::abs(number(d[@"mean"])-mean)<1.e-8,"pixel coverage or sample statistics mismatch");
    return @{@"cap":@(cap),@"min":@(lo),@"max":@(hi),@"mean":@(mean),@"pilot":@(pilot(i)),
             @"pixels_below_cap":@(pixels-[counts[cap] intValue]),@"sample_count":@(work)};
}
static void commandEvidence(Dict cmd){
    double count=number(cmd[@"count"]);
    need(flag(cmd[@"valid"]) && count>0 && count==std::floor(count) && number(cmd[@"max_ms"])>0,
         "missing renderer command evidence");
}
static void verifySummary(Dict samples,Dict saved){
    need(saved.count==samples.count,"incomplete sample statistics");
    for(NSString* key in samples){
        const double expected=number(samples[key]),actual=number(saved[key]);
        // NSJSONSerialization may round the computed mean across a JSON round trip.
        need([key isEqual:@"mean"] ? std::abs(expected-actual)<1.e-8 : expected==actual,
             "mismatched sample statistic "+s(key));
    }
}
static Dict validateReply(int i,const string& reply,const string& log){
    need(!failedMetal(reply) && !failedMetal(log),"device or retry marker");
    const auto device=deviceName(log);
    if(isPhone(i)){
        auto r=object(reply);
        auto h=object(valueLine(log,"BENCH_HOT "));
        auto samples=object(valueLine(log,"CAMERA_RECEIPT "));
        commandEvidence(object(valueLine(log,"NB_METAL_COMMANDS ")));
        need(valueLine(log,"NB_SCENE_EFFECTIVE ")==transport && [samples[@"estimator"] isEqual:@"cycles_half"],
             "Phone camera or transport mismatch");
        need([r[@"device"] isEqual:@"metal"] && [r[@"denoiser"] isEqual:@"oidn-quality-metal"] && flag(r[@"denoise"]) &&
             number(r[@"first_denoise_ms"])>0 &&
             [r[@"mode"] isEqual:@"still"] && [r[@"scene"] isEqual:@"phone_dark"] && number(r[@"frame"])==0 &&
             number(r[@"glass_samples"])==0 && number(r[@"w"])==W[i] && number(r[@"h"])==H[i] &&
             number(r[@"spp"])==spp[i] && number(h[@"cap"])==spp[i] && number(h[@"seed"])==365 &&
             arrayOf(h[@"ms"],0) && arrayOf(h[@"trace"],0) && arrayOf(h[@"denoise"],0) &&
             s(r[@"png"])==workerDir(i)+"/phone_dark_256spp.png","Phone settings mismatch");
        return distribution(i,samples);
    }
    const string prefix="READY\nFILM 0\nRESULT ";
    need(reply.starts_with(prefix),"live handshake missing");
    auto r=object(reply.substr(prefix.size()));
    commandEvidence(asDict(r[@"metal_commands"]));
    need(flag(r[@"metal_rt"]) && flag(r[@"noisy_guides"],false) && s(r[@"device"])==device &&
         [r[@"guide_normal"] isEqual:@"camera_forward_z"] && [r[@"denoiser"] isEqual:@"metal_oidn"] &&
         flag(r[@"denoise_guides"]) && flag(r[@"denoise_ao"],false) && [r[@"guide_prefilter"] isEqual:@"accurate"] &&
         number(r[@"spp"])==spp[i] && number(r[@"seed"])==seeds[i] && number(r[@"width"])==W[i] && number(r[@"height"])==H[i] &&
         flag(r[@"shared_film"]) && arrayOf(r[@"ms"],1) && arrayOf(r[@"denoise_ms"],1) &&
         r[@"border"]==NSNull.null && r[@"replay"]==NSNull.null && !r[@"resumed_groups"] &&
         [r[@"pixel_filter"] isEqual:pixelFilter(i)],"worker response mismatch");
    auto a=asDict(r[@"adaptive"]);
    NSArray* frames=a[@"frames"];
    need([a[@"detail"] isEqual:@"oidn"] && [a[@"filter"] isEqual:@"inverse_cdf"] &&
         [a[@"estimator"] isEqual:@"cycles_half"] && number(a[@"tile"])==1 &&
         number(a[@"pilot"])==pilot(i) && cameraTarget(a[@"target"]) && arrayOf(frames,1),"adaptive camera mismatch");
    return distribution(i,asDict(frames[0]));
}

static void cancelHandler(int){cancelFlag=1;}
static volatile sig_atomic_t ownedWorker[2]={0,0};
static void timeLimit(int){
    for(int k=0;k<2;k++){
        pid_t pid=ownedWorker[k];
        if(pid>0)kill(pid,SIGKILL);
    }
    _exit(124);
}
struct Limit {
    Limit(){alarm(599);}
    ~Limit(){alarm(0);}
};
struct Child {
    int slot=0;
    pid_t pid=-1;
    int send=-1;
    int status=-1;
    long long peak=0;
    void closePipe(){ if(send!=-1)close(send); send=-1; }
    bool reap(){
        // Never let the alarm hold a PID after it has become reusable.
        ownedWorker[slot]=0;
        pid_t got;
        do {got=waitpid(pid,&status,0);}while(got<0 && errno==EINTR);
        const bool ok=got==pid;
        pid=-1;closePipe();return ok;
    }
    bool terminate(){
        closePipe();
        if(pid<=0)return false;
        const bool sent=kill(pid,SIGKILL)==0;
        return reap() && sent && WIFSIGNALED(status) && WTERMSIG(status)==SIGKILL;
    }
    ~Child(){terminate();}
    bool poll(){
        rusage_info_v4 usage={};
        if(proc_pid_rusage(pid,RUSAGE_INFO_V4,(rusage_info_t*)&usage)==0)
            peak=std::max(peak,(long long)usage.ri_lifetime_max_phys_footprint);
        siginfo_t info{};
        int rc=waitid(P_PID,(id_t)pid,&info,WEXITED|WNOHANG|WNOWAIT);
        if(rc<0 && errno==EINTR)return false;
        if(rc<0 && errno==ECHILD){ownedWorker[slot]=0;pid=-1;closePipe();}
        need(rc==0,"child wait failed");
        if(info.si_pid==0)return false;
        need(info.si_pid==pid && reap(),"child reap failed");
        return true;
    }

    void start(int i,Dict j,Plane& film,Plane& clean){
        auto dir=pathFor(i);auto local=workerDir(i);bool phone=isPhone(i);
        string cwd=fs::current_path().string();
        fs::create_directories(dir+"/cache/archives");fs::create_directories(dir+"/tmp");fs::create_directories(dir+"/home");
        vector<string> a=argsOf(j);
        // Keep results/... exactly as required by the unmodified timing
        // observer and by Phone. Change only the worker's working directory.
        // Resolve read-only inputs from the validated package before spawn.
        a[0]=cwd+"/"+a[0];
        a[phone?2:1]=cwd+"/"+a[phone?2:1];
        NSMutableDictionary* e=[j[@"env"] mutableCopy];
        e[@"PATH"]=@"/usr/bin:/bin:/usr/sbin:/sbin"; e[@"LC_ALL"]=@"C";
        e[@"HOME"]=ns(cwd+"/"+dir+"/home");
        e[@"TMPDIR"]=ns(cwd+"/"+dir+"/tmp/");
        e[@"NB_CACHE_DIR"]=ns(local+"/cache");
        e[@"NB_OIDN_LIB"]=ns(cwd+"/lib/libOpenImageDenoise.dylib");
        e[@"STAN3_TRACE"]=ns(local+"/commands.tsv");
        // Set on our worker only. Never export it to any other process.
        need(!has(cwd,":"),"move package to a path without a colon");
        e[@"DYLD_INSERT_LIBRARIES"]=ns(cwd+"/lib/command-timing.dylib");
        if(!phone){
            e[@"NB_INSTANCED_ARCHIVES"]=ns(local+"/cache/archives");
            e[@"NB_FILM_FD"]=@"60";e[@"NB_DENOISED_FD"]=@"61";
        }
        vector<string> vals;for(NSString* k in e)vals.push_back(s(k)+"="+s(e[k]));
        vector<char*> args,env;
        for(auto& x:a)args.push_back(x.data());args.push_back(nullptr);
        for(auto& x:vals)env.push_back(x.data());env.push_back(nullptr);
        int fds[2];need(pipe(fds)==0,"pipe");
        posix_spawn_file_actions_t act;posix_spawnattr_t attr;
        need(!posix_spawn_file_actions_init(&act)&&!posix_spawnattr_init(&attr),"spawn state");
        need(!posix_spawnattr_setflags(&attr,POSIX_SPAWN_CLOEXEC_DEFAULT) &&
             !posix_spawn_file_actions_adddup2(&act,fds[0],STDIN_FILENO) &&
             !posix_spawn_file_actions_addopen(&act,STDOUT_FILENO,(dir+"/stdout.log").c_str(),O_CREAT|O_EXCL|O_WRONLY,0600) &&
             !posix_spawn_file_actions_addopen(&act,STDERR_FILENO,(dir+"/stderr.log").c_str(),O_CREAT|O_EXCL|O_WRONLY,0600),"stdio");
        if(!phone){
            need(film.fd<60 && clean.fd<60 &&
                 !posix_spawn_file_actions_adddup2(&act,film.fd,60) &&
                 !posix_spawn_file_actions_adddup2(&act,clean.fd,61),"film descriptors");
        }
        // Both log descriptors were opened relative to the package above.
        need(!posix_spawn_file_actions_addchdir_np(&act,batchRoot.c_str()),"worker chdir");
        slot=0;
        need(!ownedWorker[slot],"occupied worker slot");
        pid_t launched=-1;
        // Keep the deadline armed across fork and PID registration.
        sigset_t blocked,prior;
        sigemptyset(&blocked);sigaddset(&blocked,SIGALRM);
        need(!sigprocmask(SIG_BLOCK,&blocked,&prior),"deadline mask");
        int rc=posix_spawn(&launched,args.front(),&act,&attr,args.data(),env.data());
        if(!rc){pid=launched;ownedWorker[slot]=launched;}
        need(!sigprocmask(SIG_SETMASK,&prior,nullptr),"deadline restore");
        posix_spawnattr_destroy(&attr);posix_spawn_file_actions_destroy(&act);
        close(fds[0]);send=fds[1];need(rc==0,"spawn: "+string(strerror(rc)));
        if(phone)closePipe();
    }
};
static bool traceFault(const string& path){
    std::ifstream f(path); string line;getline(f,line);
    while(getline(f,line)){
        long status;double a,b;
        if(sscanf(line.c_str(),"%*d\t%ld\t%lf\t%lf",&status,&a,&b)!=3 ||
            status!=4 || !std::isfinite(a) || !std::isfinite(b) || !(b>a && a>0))return true;
    }
    return false;
}
static void logUsage(int i,const Child& p,const string& why){
    dump(pathFor(i)+"/worker.json",@{@"outcome":ns(why),@"wait_status":@(p.status),@"max_seen_process_footprint":@(p.peak)});
}
static bool allRetired(const string& dir, size_t expected=0){
    std::ifstream issue(dir+"/commands.tsv.issued"),done(dir+"/commands.tsv");
    string line;
    if (!issue.good() || !getline(done,line) || line!=banner) return false;
    std::map<unsigned long long,unsigned long long> issued;
    std::set<unsigned long long> retired;
    while(getline(issue,line)){
        unsigned long long idNum,host;
        if(sscanf(line.c_str(),"%llu\t%llu",&idNum,&host)!=2 || !host || idNum==0 || !issued.emplace(idNum,host).second)return false;
    }
    while(getline(done,line)){
        unsigned long long idNum,host,callback;
        double a,b,ms; int state;
        if(sscanf(line.c_str(),"%llu\t%d\t%lf\t%lf\t%lf\t%llu\t%llu",&idNum,&state,&a,&b,&ms,&host,&callback)!=7 ||
           !(state==4 && b>a && a>0 && ms>0 && std::abs((b-a)*1000-ms)<0.002 && callback>=host) ||
           !issued.count(idNum) || issued.at(idNum)!=host || !retired.insert(idNum).second)return false;
    }
    return (!expected||expected==issued.size()) && issued.size()==retired.size() && (issued.empty() || issued.rbegin()->first==issued.size());
}
// Extract the actual sample histogram after validateReply checked its structure.
static Dict frameDistribution(const string& reply){
    auto r=object(valueLine(reply,"RESULT "));
    NSArray* frames=asDict(r[@"adaptive"])[@"frames"];
    need(arrayOf(frames,1),"expected one camera receipt");
    return asDict(frames[0]);
}
static vector<string> evidence(int i) {
    vector<string> files={"frame.rgb","frame.png","commands.tsv","commands.tsv.issued","stdout.log","stderr.log","worker.json","before.json","memory.tsv"};
    if(captureJob(i)) for(const char* f:{"before.rgb","albedo.rgb","normal.rgb","samples.u16"})
        files.emplace_back(f);
    return files;
}
static void validateCapture(int i,const string& p,Dict receipt){
    const size_t pixels=size_t(W[i])*H[i];
    const auto counts=readAll(p+"/samples.u16");
    need(counts.size()==pixels*2,"incorrect per-pixel count length");
    vector<int> hist(spp[i]+1);
    for(size_t n=0;n<pixels;n++){
        const unsigned k=uint8_t(counts[2*n])+256u*uint8_t(counts[2*n+1]);
        need(k>=unsigned(pilot(i)) && k<=unsigned(spp[i]) && !(k%16),"invalid per-pixel count");
        hist[k]++;
    }
    NSArray* expected=receipt[@"histogram"];
    need(arrayOf(expected,spp[i]+1),"bad histogram length");
    for(int k=0;k<=spp[i];k++)need(number(expected[k])==hist[k],"sample map disagrees with camera receipt");
    for(const char* name:{"before.rgb","albedo.rgb","normal.rgb"}){
        auto plane=readPlane(p+"/"+name,W[i],H[i]);
        checkPlane(plane);
    }
}
static void splitCapture(int i,const string& p,Dict receipt) {
    const string prefix=p+"/diagnostic";
    const size_t bytes=size_t(W[i])*H[i]*12;
    need(!fs::is_symlink(prefix+".aov") && !fs::is_symlink(prefix+".samples") &&
         fs::file_size(prefix+".aov")==8+3*bytes && fs::file_size(prefix+".samples")==2*size_t(W[i])*H[i],"instance diagnostic missing or short");
    std::ifstream aov(prefix+".aov",std::ios::binary);
    uint32_t wh[2]={};
    aov.read((char*)wh,8);
    need(aov.good() && wh[0]==uint32_t(W[i]) && wh[1]==uint32_t(H[i]),"AOV width or height mismatch");
    vector<float> v(bytes/4);
    for(const char* name:{"before.rgb","albedo.rgb","normal.rgb"}){
        aov.read((char*)v.data(),bytes);need(aov.good(),"partial AOV");
        checkPlane(v);save(p+"/"+name,v.data(),bytes);
    }
    aov.close();fs::rename(prefix+".samples",p+"/samples.u16");
    validateCapture(i,p,receipt);
    need(fs::remove(prefix+".aov"),"cannot remove this job's duplicate packed AOV");
}


static void verifyFrame(int i){
    auto p=pathFor(i);auto receipt=object(readAll(p+"/complete.json"));
    need([receipt[@"width"] intValue]==W[i] && [receipt[@"height"] intValue]==H[i] &&
         number(receipt[@"spp"])==spp[i] && s(receipt[@"revision"])==head && s(receipt[@"id"])==names[i] && s(receipt[@"job_sha256"])==sha("jobs/"+names[i]+".json"),"receipt mismatch");
    for(const string& f:evidence(i))
        need(sha(p+"/"+f)==s(receipt[@"files"][ns(f)]),"changed output "+f);
    auto log=readAll(p+"/stderr.log");
    auto n=verifyTimes(readAll(p+"/commands.tsv"),log);
    need(allRetired(p,n) && n==[receipt[@"commands"] unsignedLongLongValue],"bad row count");
    Dict samples=validateReply(i,readAll(p+"/stdout.log"),log);
    verifySummary(samples,asDict(receipt[@"sampling"]));
    if(captureJob(i))validateCapture(i,p,frameDistribution(readAll(p+"/stdout.log")));
    need(flag(receipt[@"speed_claim"],false),"unexpected speed claim");
    need(!fs::exists(p+"/skip.json") && !fs::exists(p+"/no-frame.json"),"contradictory outcome");
    auto worker=object(readAll(p+"/worker.json")),gate=object(readAll(p+"/before.json"));
    need([worker[@"outcome"] isEqual:@"exit 0"]&&[worker[@"wait_status"] intValue]==0,"abnormal exit");
    verifyGate(gate);
    auto pixels=readPlane(p+"/frame.rgb",W[i],H[i]);
    need(displayPNG(i,std::move(pixels))==readAll(p+"/frame.png"),"frame does not match full linear output");
}
static void storeFrame(int i, size_t commands, Dict samples){
    auto p=pathFor(i);
    auto v=readPlane(p+"/frame.rgb",W[i],H[i]);
    auto img=displayPNG(i,std::move(v));
    saveText(p+"/frame.partial",img);need(readAll(p+"/frame.partial")==img,"incomplete PNG write");
    fs::rename(p+"/frame.partial",p+"/frame.png");
    NSMutableDictionary* hashes=[NSMutableDictionary dictionary];
    for(const string& f:evidence(i))
        hashes[ns(f)]=ns(sha(p+"/"+f));
    dump(p+"/complete.json",@{@"id":ns(names[i]),@"revision":ns(head),@"width":@(W[i]),@"height":@(H[i]),@"spp":@(spp[i]),
        @"job_sha256":ns(sha("jobs/"+names[i]+".json")),@"files":hashes,@"commands":@(commands),
        @"sampling":samples,@"speed_claim":@NO});
}
static bool recordedFault(const string& p){
    for(const char* f:{"/stderr.log","/stdout.log"})
        if(fs::exists(p+f) && failedMetal(readAll(p+f)))return true;
    // A deliberate stop can leave issued commands without callbacks.
    // Never forgive any actual failed completion or an invalid GPU clock.
    return traceFault(p+"/commands.tsv");
}
static Outcome skipped(int i,MemoryLog& memory,const Child* child){
    string p=pathFor(i);
    memory.flush();
    need(over(memory.last),"no threshold crossing");
    if(child){
        need(WIFSIGNALED(child->status) && WTERMSIG(child->status)==SIGKILL,"unconfirmed memory stop");
        if(recordedFault(p)){
            logUsage(i,*child,"stop-device");
            std::cerr<<"GPU error at memory stop. End batch."<<std::endl;
            return fault;
        }
        logUsage(i,*child,"内存不够");
    }
    dump(p+"/skip.json",@{@"id":ns(names[i]),@"outcome":@"memory-skip",@"reason":@"内存不够",
        @"trigger":(critical(memory.last)?@"critical":@"swap-growth"),
        @"level":@(memory.last.level),@"baseline_bytes":@(initial.used),
        @"swap_used_bytes":@(memory.last.used),@"swap_growth_bytes":@(growth(memory.last)),
        @"swap_limit_bytes":@(swapLimit),@"peak_swap_bytes":@(memory.peak),
        @"terminated_worker":@(child!=nullptr),@"memory_sha256":ns(sha(memory.file))});
    std::cerr<<names[i]<<" / 内存不够 / pressure="<<memory.last.level
             <<" swap growth="<<growth(memory.last)<<" bytes. Skip."<<std::endl;
    return memorySkip;
}
static void verifySkip(int i,Dict run){
    auto p=pathFor(i);
    auto r=object(readAll(p+"/skip.json"));
    auto base=[run[@"baseline_bytes"] unsignedLongLongValue];
    auto used=[r[@"swap_used_bytes"] unsignedLongLongValue];
    auto delta=used>base?used-base:0ULL;
    need(s(r[@"id"])==names[i] && [r[@"outcome"] isEqual:@"memory-skip"] &&
         [r[@"baseline_bytes"] unsignedLongLongValue]==base && [r[@"swap_growth_bytes"] unsignedLongLongValue]==delta &&
         ([r[@"level"] intValue]==DISPATCH_MEMORYPRESSURE_CRITICAL||delta>=swapLimit) &&
         sha(p+"/memory.tsv")==s(r[@"memory_sha256"]) && !fs::exists(p+"/complete.json") &&
         !recordedFault(p),"invalid memory skip");
    if([r[@"terminated_worker"] boolValue]){
        Dict w=object(readAll(p+"/worker.json"));int st=[w[@"wait_status"] intValue];
        need([w[@"outcome"] isEqual:@"内存不够"] && WIFSIGNALED(st) && WTERMSIG(st)==SIGKILL,
             "unconfirmed worker stop");
    }else need(!fs::exists(p+"/worker.json")&&!fs::exists(p+"/commands.tsv.issued"),"unexpected worker");
}


static Outcome attempt(int i){
    const string p=pathFor(i);
    Limit limit;double start=sec();
    need(fs::create_directory(p),"prior attempt exists");checkSpace();
    Dict j=job(i);validateJob(i,j);
    std::cout<<names[i]<<" / checking GPU clients..."<<std::endl;
    MemoryLog memory(p);
    Gate gate=idle(p+"/before.json",memory);
    if(cancelFlag)return unavailable;
    if(gate==Gate::pressure)return skipped(i,memory,nullptr);
    if(gate!=Gate::ready){
        std::cerr<<"GPU occupied for 120 seconds. No worker launched."<<std::endl;return unavailable;
    }
    Plane film,clean;
    if(!isPhone(i)){
        size_t pixels=(size_t)W[i]*H[i];film.init(48*pixels,false);clean.init(12*pixels,true);
    }
    Child child;
    if(cancelFlag)return unavailable;
    std::cout<<names[i]<<" / "<<spp[i]<<" spp / "<<head.substr(0,8)<<std::endl;
    if(memory.record())return skipped(i,memory,nullptr);
    checkSpace();
    child.start(i,j,film,clean);
    bool sent=false; double nextCheck=0,nextMemory=0;
    while(!child.poll()){
        double now=sec();
        if(cancelFlag){child.terminate();logUsage(i,child,"cancelled");return unavailable;}
        if(now>=nextMemory){
            nextMemory=now+0.2;
            if(memory.record()){
                if(child.poll())break;
                if(cancelFlag){child.terminate();logUsage(i,child,"cancelled");return unavailable;}
                if(child.terminate())return skipped(i,memory,&child);
                break; // Natural exit won the race. Inspect its real receipt below.
            }
        }
        if(now>=nextCheck){
            if(spaceGiB()<4){child.terminate();logUsage(i,child,"low disk");return unavailable;}
            nextCheck=now+1;
        }
        if(now-start>=586){
            if(child.poll() || !child.terminate())break;
            logUsage(i,child,"deadline");
            auto log=readAll(p+"/stderr.log");
            bool stop=failedMetal(log) || failedMetal(readAll(p+"/stdout.log")) ||
                      !has(log,"STAN3_OBSERVER ready") || !allRetired(p) || traceFault(p+"/commands.tsv");
            std::cerr<<"worker reached deadline"<<std::endl;
            return stop?fault:noImage;
        }
        if(!isPhone(i)&&!sent && fs::exists(p+"/stdout.log") && fs::file_size(p+"/stdout.log")>=6){
            need(readAll(p+"/stdout.log").starts_with("READY\n"),"unexpected startup");
            auto log=readAll(p+"/stderr.log");
            need(!failedMetal(log),"observer readiness");
            deviceName(log);
            need(write(child.send,"FRAME 0\n",8)==8,"FRAME write failed");
            child.closePipe();sent=true;
        }
        usleep(50000);
    }
    memory.flush();
    if(cancelFlag)return unavailable;
    need(child.status>=0,"unable to reap child");
    int code=WIFEXITED(child.status)?WEXITSTATUS(child.status):-1;
    logUsage(i,child,"exit "+std::to_string(code));
    string log=readAll(p+"/stderr.log"), reply=readAll(p+"/stdout.log");
    if(code<0 || (code>=91 && code<=96) || failedMetal(log) || failedMetal(reply) ||
       !has(log,"STAN3_OBSERVER ready") || traceFault(p+"/commands.tsv")){
        std::cerr<<"GPU, clock, observer or worker fault. End batch."<<std::endl;
        try {dump(p+"/after.json",sampleGPU());}catch(...){}
        return fault;
    }
    if(code!=0){
        // Only known ordinary errors permit moving to the next distinct scene.
        // Unknown failures stop the batch. No worker or scene is retried.
        bool ordinary=has(log,"No such file or directory")||has(log,"invalid render request")||
                      has(log,"malformed")||has(log,"invalid scene")||has(log,"Permission denied");
        return ordinary && allRetired(p) ? noImage:fault;
    }
    size_t count=verifyTimes(readAll(p+"/commands.tsv"),log);
    need(allRetired(p,count),"unfinished submissions");
    if(!isPhone(i))need(sent,"missing handshake");
    if(reply.empty() || (!isPhone(i) && reply=="READY\n")){
        saveText(p+"/image-error.txt","No frame received after verified command completions.\n");
        return noImage;
    }
    Dict samples=validateReply(i,reply,log);
    try{
        if(isPhone(i)){
            const auto linear=p+"/phone_dark_256spp.f32", preview=p+"/phone_dark_256spp.png";
            need(!fs::is_symlink(linear) && fs::is_regular_file(linear) &&
                 !fs::is_symlink(preview) && fs::is_regular_file(preview),"Phone output missing");
            fs::rename(linear,p+"/frame.rgb");
            // This secondary preview was generated by this worker in its new directory.
            // Retain the same colour-managed output as for the other jobs.
            need(fs::remove(preview),"cannot discard temporary Phone preview");
        }else{
            save(p+"/frame.rgb",clean.mem,(size_t)W[i]*H[i]*12);
            if(captureJob(i))splitCapture(i,p,frameDistribution(reply));
        }
        storeFrame(i,count,samples);
    }catch(const std::exception& e){
        saveText(p+"/image-error.txt",string(e.what())+"\n");
        std::cerr<<e.what()<<std::endl;return noImage;
    }
    verifyFrame(i);
    std::cout<<names[i]<<" verified "<<count<<" command timings, mean "<<[samples[@"mean"] doubleValue]
             <<" spp, "<<[samples[@"pixels_below_cap"] intValue]<<" pixels below cap. "<<p<<"/frame.png"<<std::endl;
    return good;
}
static int runBatch(){
    int lock=open("SHA256SUMS",O_RDONLY|O_CLOEXEC);
    need(lock>=0 && flock(lock,LOCK_EX|LOCK_NB)==0,"another batch is using this package");
    // Held through process exit. Never touch or rename an existing result tree.
    need(!fs::is_symlink(batchRoot) && (batchRoot=="." || fs::create_directory(batchRoot)),
         "output directory exists. No replay.");
    need(!fs::is_symlink(resultsRoot) && fs::create_directory(resultsRoot),
         "results already exist. No replay. Use check.");
    signal(SIGCHLD,SIG_DFL);signal(SIGALRM,timeLimit);signal(SIGINT,cancelHandler);
    signal(SIGTERM,cancelHandler);signal(SIGHUP,cancelHandler);signal(SIGPIPE,SIG_IGN);
    initial=systemMemory();
    dump(resultsRoot+"/run.json",@{@"from":ns(names[firstScene]),@"revision":ns(head),@"baseline_bytes":@(initial.used),
         @"initial_pressure":@(initial.level),@"swap_limit_bytes":@(swapLimit),@"planned":@(scenes-firstScene)});
    int total=0,skips=0;
    NSMutableArray* steps=[NSMutableArray array];
    auto status=[&](int i,NSString* kind,NSString* message,bool done){
        [steps addObject:@{@"scene":ns(names[i]),@"outcome":kind,@"reason":message}];
        dump(resultsRoot+"/status.json",@{@"from":ns(names[firstScene]),@"fixed_complete":@(total),
             @"planned":@(scenes-firstScene),@"memory_skips":@(skips),@"last":ns(names[i]),@"outcome":kind,
             @"reason":message,@"done":@(done),@"steps":steps});
    };
    std::cout<<"Writing to "<<resultsRoot<<std::endl;
    for(int i=firstScene;i!=-1;){
        if(cancelFlag)break;
        Outcome outcome;
        try {outcome=attempt(i);}
        catch(const std::exception& e){
            status(i,@"safety-stop",ns(e.what()),true);
            throw;
        }
        if(outcome==noImage)dump(pathFor(i)+"/no-frame.json",@{@"scene":ns(names[i]),@"outcome":@"no-frame"});
        if(outcome==good)total++;
        if(outcome==memorySkip)skips++;
        int follow=cancelFlag?-1:next(i,outcome);
        NSString *kind=outcome==good?@"verified":outcome==fault?@"stop-device":
                       outcome==memorySkip?@"memory-skip":outcome==noImage?@"no-frame":@"not-admitted";
        status(i,kind,outcome==memorySkip?@"内存不够":kind,follow<0);
        i=follow;
    }
    std::cout<<"Fixed frames: "<<total<<"/"<<scenes-firstScene<<" (memory skips: "<<skips<<")"<<std::endl;
    return total==scenes && !cancelFlag?0:1;
}
static int checkBatch(){
    int total=0,skips=0;
    bool missing=false;
    need(!fs::is_symlink(batchRoot) && !fs::is_symlink(resultsRoot),"unsafe batch directory");
    Dict run=nil;
    if(fs::exists(resultsRoot+"/run.json")){
        run=object(readAll(resultsRoot+"/run.json"));
        need(s(run[@"from"])==names[firstScene] && number(run[@"planned"])==scenes-firstScene &&
             number(run[@"swap_limit_bytes"])==swapLimit && number(run[@"baseline_bytes"])>=0 &&
             s(run[@"revision"])==head,"wrong batch or --from");
    }
    for(int i=0;i<scenes;i++){
        string p=pathFor(i);
        if(i<firstScene){
            need(!fs::exists(p),"unexpected scene outside requested range");continue;
        }
        if(fs::exists(p)){
            need(!fs::is_symlink(p) && fs::is_directory(p) && !missing && run,"broken scene order or missing run record");
        }
        if(fs::exists(p+"/skip.json")){
            need(run!=nil,"missing swap baseline");verifySkip(i,run);skips++;
            std::cout<<names[i]<<": 内存不够 (skipped)"<<std::endl;continue;
        }
        if(fs::exists(p+"/no-frame.json")){
            need(!fs::exists(p+"/complete.json") && !recordedFault(p) && allRetired(p) &&
                 s(object(readAll(p+"/no-frame.json"))[@"scene"])==names[i],"invalid no-frame receipt");
            std::cout<<names[i]<<": no frame"<<std::endl;continue;
        }
        if(!fs::exists(p+"/complete.json")){
            missing=true;
            std::cout<<names[i]<<": "<<(fs::exists(p)?"incomplete":"not run")<<std::endl;
            continue;
        }
        verifyFrame(i);total++;
        std::cout<<names[i]<<": OK "<<W[i]<<"x"<<H[i]<<std::endl;
    }
    std::cout<<"Fixed frames: "<<total<<"/"<<scenes-firstScene<<" (memory skips: "<<skips<<")"<<std::endl;
    if(total!=scenes)return 1;
    auto status=object(readAll(resultsRoot+"/status.json"));
    need(s(status[@"last"])==names.back() && [status[@"outcome"] isEqual:@"verified"] &&
         flag(status[@"done"]) && number(status[@"fixed_complete"])==scenes,"batch did not finish");
    need(arrayOf(status[@"steps"],scenes),"invalid steps");
    for(int i=0;i<scenes;i++){
        auto step=asDict(status[@"steps"][i]);
        need(s(step[@"scene"])==names[i] && [step[@"outcome"] isEqual:@"verified"],"wrong step record");
    }
    return 0;
}
#ifndef STAN3_MOCK
int main(int argc,char** argv){
    @autoreleasepool {
        try {
            std::string mode=argc>=2?argv[1]:"";
            need(mode=="verify" || mode=="run" || mode=="check",
                 "tools/stan3 verify|run|check");
            selectBatch(argc,argv);
            testPolicy();seal();inspectPlan();
            std::cout<<"From "<<names[firstScene]<<" -> "<<resultsRoot<<std::endl;
            if(mode=="verify"){std::cout<<"Dry verification passed, no GPU worker started."<<std::endl;return 0;}
            if(mode=="check")return checkBatch();
            return runBatch();
        } catch(const std::exception& e){std::cerr<<"STOP: "<<e.what()<<std::endl;return 2;}
    }
}
#endif
