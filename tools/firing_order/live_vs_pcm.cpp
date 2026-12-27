// E63 audio-only callback bench. Same pinned Engine/Studio and exact
// original game profile function as lunex_render.cpp; no device/vehicle model
// integration, no external process or new sound assets required by the game.
#define main lunex_original_offline_main
#include "lunex_render.cpp"
#undef main
#include <filesystem>
#include <numeric>
#include <memory>
#include <array>
#include <sstream>
#include <ctime>
#ifdef _WIN32
#ifndef NOMINMAX
#define NOMINMAX
#endif
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#endif

namespace fs=std::filesystem;
constexpr int kBlock=512;
constexpr double kDeadline=1000.0*kBlock/RATE;
constexpr double kVoiceGain=.50;
static constexpr const char* kKeys[]={"g_klasse","unimog","cessna","hovercraft","raumschiff"};
static double elapsed(std::chrono::steady_clock::time_point t){return std::chrono::duration<double,std::milli>(std::chrono::steady_clock::now()-t).count();}
static double threadCpu(){
#ifdef _WIN32
    FILETIME creation,exit,kernel,user;
    if(!GetThreadTimes(GetCurrentThread(),&creation,&exit,&kernel,&user))throw std::runtime_error("GetThreadTimes failed");
    const auto value=[](FILETIME t){return (uint64_t(t.dwHighDateTime)<<32)|t.dwLowDateTime;};
    return (value(kernel)+value(user))/10000.0;
#else
    return double(std::clock())*1000.0/CLOCKS_PER_SEC;
#endif
}
static uint64_t threadCycles(){
#ifdef _WIN32
    ULONG64 cycles=0;
    if(!QueryThreadCycleTime(GetCurrentThread(),&cycles))throw std::runtime_error("QueryThreadCycleTime failed");return uint64_t(cycles);
#else
    return 0;
#endif
}
static uint16_t u16(const std::vector<uint8_t>& b,size_t p){if(p+2>b.size())throw std::runtime_error("truncated PCM16");return uint16_t(b[p])|uint16_t(b[p+1])<<8;}
static uint32_t u32(const std::vector<uint8_t>& b,size_t p){if(p+4>b.size())throw std::runtime_error("truncated RIFF");return uint32_t(b[p])|uint32_t(b[p+1])<<8|uint32_t(b[p+2])<<16|uint32_t(b[p+3])<<24;}
static bool tag(const std::vector<uint8_t>& b,size_t p,const char* s){return p+4<=b.size()&&std::equal(s,s+4,b.begin()+p);}
// Deliberately only the actual deployed source format (mono PCM16 @48 kHz).
// Like existing PcmClip, decode once before callback; malformed/missing is a
// hard failure, never a placeholder tone or hidden substitute asset.
static std::vector<float> decode(const std::vector<uint8_t>& b){
    if(b.size()<12||!tag(b,0,"RIFF")||!tag(b,8,"WAVE")||uint64_t(u32(b,4))+8!=b.size())throw std::runtime_error("bad RIFF/WAVE length");
    size_t fmt=0,data=0,dataLen=0;
    for(size_t p=12;p+8<=b.size();){size_t n=u32(b,p+4),start=p+8;if(n>b.size()-start)throw std::runtime_error("truncated RIFF chunk");
        if(tag(b,p,"fmt ")){if(fmt||n<16)throw std::runtime_error("invalid/duplicate fmt");fmt=start;}
        if(tag(b,p,"data")){if(data||!n||n%2)throw std::runtime_error("invalid/duplicate data");data=start;dataLen=n;}
        p=start+n+(n&1);
    }
    if(!fmt||!data||u16(b,fmt)!=1||u16(b,fmt+2)!=1||u32(b,fmt+4)!=RATE||u16(b,fmt+12)!=2||u16(b,fmt+14)!=16||dataLen/2>RATE*120)throw std::runtime_error("unexpected source WAV format");
    std::vector<float> result;result.reserve(dataLen/2);double sum=0;
    for(size_t p=data;p<data+dataLen;p+=2){auto raw=u16(b,p);int v=raw>=32768?int(raw)-65536:int(raw);float sample=float(v)/32768.f;result.push_back(sample);sum+=double(sample)*sample;}
    if(sum/result.size()<1e-8)throw std::runtime_error("silent source asset");return result;
}
static std::vector<float> load(const fs::path& path){std::ifstream f(path,std::ios::binary);if(!f)throw std::runtime_error("missing game asset: "+path.string());
    f.seekg(0,std::ios::end);auto n=f.tellg();if(n<=0||n>16*1024*1024)throw std::runtime_error("unexpected source size: "+path.string());f.seekg(0);
    std::vector<uint8_t>b(static_cast<size_t>(n));f.read(reinterpret_cast<char*>(b.data()),n);if(!f)throw std::runtime_error("truncated source: "+path.string());return decode(b);}
static void rejectNegative(const fs::path& root){
    bool bad=false;try{decode({'R','I','F','F',4,0,0,0,'W','A','V','E'});}catch(...){bad=true;}if(!bad)throw std::runtime_error("empty WAV accepted");
    bad=false;try{load(root/"assets/audio/engines/road/INTENTIONALLY_ABSENT_E63.wav");}catch(...){bad=true;}if(!bad)throw std::runtime_error("missing WAV accepted");
    bad=false;try{profile("unknown-profile");}catch(...){bad=true;}if(!bad)throw std::runtime_error("unknown profile accepted");
    // Real deployed file, altered sample-rate bytes only in memory.
    std::ifstream f(root/"assets/audio/engines/road/g_klasse_load_outside.wav",std::ios::binary);
    std::vector<uint8_t> b{std::istreambuf_iterator<char>(f),{}};
    if(b.size()<44)throw std::runtime_error("actual source unavailable");
    b[24]=0;b[25]=0;b[26]=0;b[27]=0;
    bad=false;try{decode(b);}catch(...){bad=true;}if(!bad)throw std::runtime_error("invalid sample rate accepted");
}
struct Command {const char* phase;double rpm,gas;bool on;};
static const char* phases[]={"start","idle","load","coast","stop"};
static constexpr int phaseBlocks[]={56,38,75,75,38};
static Command command(const Profile& p,int phase){
    switch(phase){
        case 0:return {phases[0],p.idle_rpm,.08,true};
        case 1:return {phases[1],p.idle_rpm,.09,true};
        case 2:return {phases[2],p.load_rpm,p.load_gas,true};
        case 3:return {phases[3],p.coast_rpm,.02,true};
        default:return {phases[4],p.idle_rpm,0.,false};
    }
}
struct LiveVoice{
    Profile p;Engine engine;Studio studio;int mic;std::string key;
    explicit LiveVoice(const std::string& k,int m,unsigned seed):p(profile(k)),engine(p.spec,true,seed),mic(m),key(k){studio.mic=m;studio.volume=.65;studio.levelControl=.55;}
    void control(Command c,int phase){
        if(phase==0){engine.setCold(1.0);engine.start();engine.setThrottle(c.gas);}
        else if(phase==4){engine.release();engine.setThrottle(0.);engine.toggleIgnition();}
        else {if(mic==1)engine.warmStart();engine.hold(c.rpm,c.gas,false,c.on);}
    }
    void render(float* b,int n){studio.render(engine,b,n);}
};
struct PcmLayer {
    std::vector<float> frames;double phase=0.,gain=0.,target=0.,rate=1.,targetRate=1.;bool loop=true,started=false;
    explicit PcmLayer(std::vector<float> f,bool l=true):frames(std::move(f)),loop(l){}
    void trig(double g){phase=0.;gain=target=g;started=true;}
    void mix(float* out,int n,double scalar,bool road){
        // Bounded phase-continuous linear PCM reference. Voice fades/pitch
        // use the existing game's 26/32, 14/23 and 34/11 constants, here
        // evaluated per sample instead of per Bevy frame. This comparator
        // is not Rodio's renderer or a second gameplay transmission.
        if(!loop&&!started)return;
        if(loop&&gain<1e-5&&target<1e-5){phase=std::fmod(phase+rate*n,double(frames.size()));return;}
        const double gainA=1.-std::exp(-(target<gain?(road?32.:23.):(road?26.:14.))/RATE);
        const double pitchA=1.-std::exp(-(road?34.:11.)/RATE);
        for(int i=0;i<n;++i){
            if(!loop&&phase>=frames.size()){started=false;break;}
            if(loop&&phase>=frames.size())phase=std::fmod(phase,double(frames.size()));
            const size_t a=size_t(phase),next=loop?(a+1)%frames.size():std::min(a+1,frames.size()-1);
            const double frac=phase-a;const float x=float((1.-frac)*frames[a]+frac*frames[next]);
            if(loop)gain+=(target-gain)*gainA;rate+=(targetRate-rate)*pitchA;const float value=float(x*gain*scalar);
            out[2*i]+=value;out[2*i+1]+=value;phase+=rate;
        }
    }
};
struct PcmVoice{
    Profile p;std::string key;bool road;int mic;std::vector<std::pair<std::string,PcmLayer>> layers;
    explicit PcmVoice(const fs::path& root,const std::string& k,int m):p(profile(k)),key(k),road(p.family=="road"),mic(m){
        const auto dir=root/"assets/audio/engines"/p.family;
        const std::string perspective=m==2?"cabin":"outside";
        auto add=[&](const std::string& name,bool loop=true){layers.emplace_back(name,PcmLayer(load(dir/(key+"_"+name+"_"+perspective+".wav")),loop));};
        if(m==1){layers.emplace_back("bay",PcmLayer(load(root/"tools/firing_order/reference/g_klasse_load_bay.wav")));return;}
        add("start",false);add("stop",false);
        if(road){for(auto rpm:bands())for(const char* type:{"coast","load"})add("rpm"+std::to_string(rpm)+"_"+type);}
        else if(key=="raumschiff"){add("hover");add("flight");}
        else{add("idle");add("load");add("coast");if(key=="hovercraft")add("lift");
            if(key=="cessna")layers.emplace_back("prop",PcmLayer(load(root/"assets/audio/world/cessna_prop.wav")));}
    }
    std::array<int,6> bands()const{return key=="g_klasse"?std::array<int,6>{750,1200,1900,2800,4100,5800}:std::array<int,6>{650,900,1250,1700,2200,2600};}
    PcmLayer& layer(const std::string& state){for(auto& i:layers)if(i.first==state)return i.second;throw std::runtime_error("missing decoded layer: "+state);}
    void target(const std::string& state,double gain,double rate){auto& l=layer(state);l.target=gain;l.targetRate=rate;}
    void control(Command c,int phase){
        if(mic==1){target("bay",1.,1.);return;}
        for(auto& i:layers)if(i.second.loop)i.second.target=0.;
        if(phase==0)layer("start").trig(.68);
        if(phase==4){layer("stop").trig(.68);return;}
        if(road){
            auto b=bands();size_t upper=1;while(upper+1<b.size()&&c.rpm>b[upper])++upper;
            const int lo=b[upper-1],hi=b[upper];const double t=clampd((c.rpm-lo)/(hi-lo),0.,1.);
            for(auto x:{std::pair<int,double>{lo,1.-t},{hi,t}}){
                const double r=clampd(c.rpm/x.first,.4,2.4);const auto ref="rpm"+std::to_string(x.first);
                target(ref+"_coast",x.second*(1.-c.gas),r);target(ref+"_load",x.second*c.gas,r);
            }
        }else if(key=="raumschiff"){
            const bool flight=phase==2;target("hover",flight?0.:1.,clampd(c.rpm/(p.idle_rpm*1.12),.68,1.8));target("flight",flight?1.:0.,clampd(c.rpm/p.load_rpm,.68,1.8));
        }else{
            const double fraction=clampd((c.rpm-p.idle_rpm)/(p.spec.redline-p.idle_rpm),0.,1.);
            const double idle=clampd(1.-fraction*3.5,0.,1.)*(1.-c.gas*.7),rest=1.-idle;
            const double group=key=="cessna"?.82:1.;
            target("idle",idle*group,clampd(c.rpm/p.idle_rpm,.65,1.9));
            target("load",rest*c.gas*group,clampd(c.rpm/p.load_rpm,.45,2.4));
            target("coast",rest*(1.-c.gas)*group,clampd(c.rpm/p.coast_rpm,.45,2.4));
            // Actual extra shipped SFX under this synthetic acoustic workload.
            if(key=="cessna")target("prop",(.24+c.gas*.22)*(mic==2?.43:1.),clampd(c.rpm/2250.,.4,2.1));
            if(key=="hovercraft")target("lift",phase==2?.3:0.,clampd(c.rpm/(p.idle_rpm*1.35),.65,1.25));
        }
    }
    void render(float* out,int n,double scalar){for(auto& l:layers)l.second.mix(out,n,scalar,road);}
};
struct PhaseStats {
    double sumsq=0.,firstRms=0.,peak=0.,requestedRpm=0.,requestedGas=0.,actualRpm=0.,actualGas=0.,firstCallbackMs=0.;
    uint64_t samples=0;int settleStreak=0;double settledMs=-1.;
};
struct Result {
    std::string name,method;int voices=0,mic=0,blocks=0,misses=0;double initMs=0,cpuMs=0,wallMs=0,p50=0,p95=0,p99=0,maxMs=0,peak=0.;
    uint64_t cycles=0;std::array<PhaseStats,5> phase{};std::vector<float> capture;
};
static double percentile(const std::vector<double>& sorted,double p){return sorted[std::min(sorted.size()-1,size_t(std::ceil(p*sorted.size())-1))];}
static Result benchmark(const fs::path& root,int voices,int mic,bool live,bool capture){
    Result r;r.name=mic==1?"g_bay_fixed_load":std::string(voices==1?"g_single":voices==2?"road_pair":"mixed_five")+(mic==2?"_cabin":"_outside");
    r.method=live?"pinned_live_callback":"deployed_pcm_reference";r.voices=voices;r.mic=mic;
    std::vector<std::unique_ptr<LiveVoice>> lv;std::vector<std::unique_ptr<PcmVoice>> pv;
    auto t0=std::chrono::steady_clock::now();
    for(int i=0;i<voices;++i){if(live)lv.push_back(std::make_unique<LiveVoice>(kKeys[i],mic,unsigned(i)));else pv.push_back(std::make_unique<PcmVoice>(root,kKeys[i],mic));}
    r.initMs=elapsed(t0);std::vector<double> times;times.reserve(320);std::array<float,kBlock*2> mixed{},source{};
    if(capture)r.capture.reserve(RATE*4);const double scalar=kVoiceGain/voices;
    const int first=mic==1?2:0,last=mic==1?2:4;
    const auto begin=std::chrono::steady_clock::now();const double cpuStart=threadCpu();const auto cycleStart=threadCycles();
    for(int phase=first;phase<=last;++phase){
        const int count=mic==1?phaseBlocks[0]+phaseBlocks[1]+phaseBlocks[2]+phaseBlocks[3]+phaseBlocks[4]:phaseBlocks[phase];
        // Command handover at an actual callback boundary. Record first
        // callback completion; no sleeping or OS audio device involved.
        for(int k=0;k<count;++k){const auto blockStart=std::chrono::steady_clock::now();
            if(k==0){for(int i=0;i<voices;++i){if(live)lv[i]->control(command(lv[i]->p,phase),phase);else pv[i]->control(command(pv[i]->p,phase),phase);}}
            mixed.fill(0.f);
            if(live){for(auto& v:lv){v->render(source.data(),kBlock);for(size_t n=0;n<mixed.size();++n)mixed[n]+=float(source[n]*scalar);}}
            else {for(auto& v:pv)v->render(mixed.data(),kBlock,scalar);}
            // Same output traversal for both references; capture metrics
            // outside timed callback block (not a recording I/O benchmark).
            const double ms=elapsed(blockStart);times.push_back(ms);r.blocks++;r.misses+=ms>kDeadline;
            double sum=0;for(size_t n=0;n<mixed.size();n+=2){const float a=mixed[n],b=mixed[n+1];
                if(!std::isfinite(a)||!std::isfinite(b)||std::abs(a)>=1||std::abs(b)>=1)throw std::runtime_error("invalid/clipped callback output");
                sum+=double(a)*a+double(b)*b;r.peak=std::max(r.peak,double(std::max(std::abs(a),std::abs(b))));
                r.phase[phase].peak=std::max(r.phase[phase].peak,double(std::max(std::abs(a),std::abs(b))));
                if(capture)r.capture.push_back(.5f*(a+b));}
            auto& m=r.phase[phase];m.sumsq+=sum;m.samples+=mixed.size();
            const auto c=live?command(lv.front()->p,phase):command(pv.front()->p,phase);
            if(k==0){m.firstRms=std::sqrt(sum/mixed.size());m.firstCallbackMs=ms;m.requestedRpm=c.rpm;m.requestedGas=c.gas;}
            if(live){const auto t=lv.front()->engine.telemetry();
                if(k==0){m.actualRpm=t.rpm;m.actualGas=t.throttle;}
                // For fixed hold phases only: true first profile telemetry
                // within 1% RPM (minimum 5 rpm) and .02 gas for 3 consecutive
                // completed callbacks. Start/stop are not fixed hold targets.
                if(phase>=1&&phase<=3&&m.settledMs<0.){
                    if(std::abs(t.rpm-c.rpm)<=std::max(5.,c.rpm*.01)&&std::abs(t.throttle-c.gas)<=.02)m.settleStreak++;else m.settleStreak=0;
                    if(m.settleStreak==3)m.settledMs=double(k+1)*kBlock*1000./RATE;
                }
            }
        }
    }
    r.cycles=threadCycles()-cycleStart;r.cpuMs=threadCpu()-cpuStart;r.wallMs=elapsed(begin);std::sort(times.begin(),times.end());r.p50=percentile(times,.5);r.p95=percentile(times,.95);r.p99=percentile(times,.99);r.maxMs=times.back();
    double power=0;for(auto& phase:r.phase)power+=phase.sumsq;if(!std::isfinite(power)||power<1e-4)throw std::runtime_error("silent benchmark");return r;
}
static void jsonResult(std::ostream& f,const Result& r){
    f<<std::fixed<<std::setprecision(6)<<"{\"case\":\""<<r.name<<"\",\"method\":\""<<r.method<<"\",\"voices\":"<<r.voices<<",\"mic\":"<<r.mic
     <<",\"blocks\":"<<r.blocks<<",\"audio_seconds\":"<<double(r.blocks*kBlock)/RATE<<",\"deadline_ms\":"<<kDeadline<<",\"missed_blocks\":"<<r.misses
     <<",\"init_ms\":"<<r.initMs<<",\"thread_cycles\":"<<r.cycles<<",\"thread_cpu_ms\":"<<r.cpuMs<<",\"wall_ms\":"<<r.wallMs<<",\"p50_ms\":"<<r.p50<<",\"p95_ms\":"<<r.p95<<",\"p99_ms\":"<<r.p99<<",\"max_ms\":"<<r.maxMs<<",\"peak\":"<<r.peak<<",\"phases\":[";
    bool comma=false;for(int i=0;i<5;++i){const auto& m=r.phase[i];if(!m.samples)continue;if(comma)f<<",";comma=true;
        f<<"{\"state\":\""<<phases[i]<<"\",\"first_block_rms\":"<<m.firstRms<<",\"mean_rms\":"<<std::sqrt(m.sumsq/m.samples)<<",\"peak\":"<<m.peak
         <<",\"first_callback_ms\":"<<m.firstCallbackMs<<",\"requested_rpm\":"<<m.requestedRpm<<",\"requested_gas\":"<<m.requestedGas;
        if(r.method=="pinned_live_callback") {f<<",\"first_measured_rpm\":"<<m.actualRpm<<",\"first_measured_gas\":"<<m.actualGas<<",\"measured_hold_settle_ms\":";if(m.settledMs>=0.)f<<m.settledMs;else f<<"null";}
        else f<<",\"first_measured_rpm\":null,\"first_measured_gas\":null,\"measured_hold_settle_ms\":null";
        f<<"}";}
    f<<"]}";
}
int main(int argc,char** argv){
    try{
        if(argc!=4&&argc!=5)throw std::runtime_error("Usage: live-vs-pcm <repository_root> <output_directory> --bench [--capture]");
        if(std::string(argv[3])!="--bench"||(argc==5&&std::string(argv[4])!="--capture"))throw std::runtime_error("unknown benchmark option");
        const fs::path root=argv[1],out=argv[2];const bool capture=argc==5;
        if(!fs::is_directory(root/"assets/audio/engines")||!fs::is_directory(out))throw std::runtime_error("invalid root/output directory");
        flushDenormals();rejectNegative(root);
        std::ofstream f(out/"e63-live-vs-pcm.json");if(!f)throw std::runtime_error("cannot write benchmark report");
        f<<"{\"source_revision\":\"1ac83c18551f7cf099feefebb1ff24f5e97ce1d9\",\"sample_rate\":"<<RATE<<",\"callback_frames\":"<<kBlock<<",\"negative_cases_passed\":4,\"results\":[\n";
        bool comma=false;
        for(auto config:{std::pair<int,int>{1,0},{1,2},{1,1},{2,0},{5,0}}){
            std::vector<Result> pair;pair.reserve(2);
            for(bool live:{true,false}){
                const bool keep=capture&&config.first==1;
                Result r=benchmark(root,config.first,config.second,live,keep);
                if(comma)f<<",\n";comma=true;jsonResult(f,r);f.flush();
                if(keep)wav((out/(r.name+"_"+r.method+"_raw.wav")).string(),r.capture);
                std::printf("%s %-23s %d engines p95 %.3fms / %.3f deadline; %d/%d slow blocks; CPU %.1fms\n",r.name.c_str(),r.method.c_str(),r.voices,r.p95,kDeadline,r.misses,r.blocks,r.cpuMs);std::fflush(stdout);
                if(keep)pair.push_back(std::move(r));
            }
            // Optional level-matched audition copies, only attenuation. Not a
            // second measured run and not evidence that anyone listened.
            if(pair.size()==2){const auto minimum=std::min(rms(pair[0].capture),rms(pair[1].capture));
                for(auto& r:pair){const double gain=minimum/rms(r.capture);for(auto& x:r.capture)x=float(x*gain);wav((out/(r.name+"_"+r.method+"_matched.wav")).string(),r.capture);}}
        }
        f<<"\n]}\n";if(!f)throw std::runtime_error("failed to write report");return 0;
    }catch(const std::exception& e){std::fprintf(stderr,"E63 bench failed: %s\n",e.what());return 2;}
}
