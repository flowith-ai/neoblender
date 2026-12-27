from pathlib import Path
p=Path('.')
p.mkdir(exist_ok=True)
s=Path('control.mm').read_text()
def repl(a,b,c):
    global s
    first=s.index(a)
    s=s[:first]+c+'\n'+s[s.index(b,first):]
repl('static string sysout(', '// All swap values','')
repl('static Memory systemMemory()', 'static Bytes growth(', 'static Memory systemMemory(){return {1,0};}')
repl('static NSArray* renderers()', 'static void verifyGate(',r'''static Gate idle(const string& report, MemoryLog& m){
    NSMutableArray* a=[NSMutableArray array];
    for(int i=0;i<4;i++) [a addObject:@{@"device_pct":@0,@"elapsed_s":@(i),@"other_workers":@[],@"pressure":@NO}];
    dump(report,@{@"samples":a,@"gate_version":@2,@"busy":@NO,@"admitted":@YES});
    if(report.find("phone-365")!=string::npos && string(getenv("CASE_MODE"))=="skip"){m.last={4,0};return Gate::pressure;}
    return Gate::ready;
}''')
s=s.replace('try {dump(p+"/after.json",sampleGPU());}catch(...){}','')
s=s.replace('Dict j=job(i);validateJob(i,j);','Dict j=job(i);validatePlan(i,j);')
repl('        e[@"DYLD_INSERT_LIBRARIES"]','        if(!phone){',r'''        e[@"CASE_MODE"]=ns(getenv("CASE_MODE"));
        need(sha(a[0])==sha("stub.py") && readAll(a[0]).starts_with("#!/usr/bin/python3"),"simulation only");''')
s=s[:s.index('#ifndef STAN3_MOCK')]+r'''
int main(int argc, char** argv){@autoreleasepool {
    try {
        batchRoot=string("run-")+getenv("CASE_MODE");
        resultsRoot=batchRoot+"/results";
        testPolicy();
        if(argc>1 && string(argv[1])=="check")return checkBatch();
        return runBatch();
    } catch(const std::exception& e){std::cerr<<e.what()<<std::endl;return 2;}
}}
'''
assert all(t not in s for t in ['ioreg','DYLD_INSERT','MTLCreate','sampleGPU(','sysctlbyname'])
(p/'mock.mm').write_text(s)
