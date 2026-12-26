// Lunex offline game-SFX renderer, wraps the pinned MIT Firing Order simulator.
// This models audible character only, not real vehicle construction or performance.
#define FIRING_ORDER_NO_APP
#include "upstream/firing-order.cpp"
#include <fstream>
#include <iomanip>

struct Profile { EngineSpec spec; double idle_rpm, load_rpm, coast_rpm, load_gas; std::string family; };
static EngineSpec base(const std::string& name) {
    for (auto s : makeEngines()) if (s.name == name) return s;
    throw std::runtime_error("upstream profile missing: " + name);
}
static Profile profile(const std::string& key) {
    if (key == "g_klasse") {
        auto s = base("Muscle V8"); s.name="Lunex 4x4 V8"; s.idle=720; s.redline=5800; s.crackle=0; s.exLevel=.84; s.inLevel=.42; s.inertia=.45; s.airHz=7200;
        return {s,720,2600,1900,.56,"road"};
    }
    if (key == "unimog") {
        auto s=base("Semi-truck Diesel"); s.name="Lunex slow I6 diesel"; s.idle=650; s.redline=2600; s.litres=7.6; s.crackle=0; s.inertia=2.1; s.mechLevel=.75; s.whistle=2.1;
        return {s,650,1550,1150,.72,"road"};
    }
    if (key == "cessna") {
        auto s=base("VW Type 1 Flat-four"); s.name="Lunex light aircraft boxer"; s.idle=730; s.redline=2700; s.litres=5.1; s.propeller=true; s.propBlades=2; s.propGear=1.; s.propLevel=.92; s.crackle=0; s.inertia=1.6; s.airHz=5700;
        return {s,730,2250,1750,.62,"air"};
    }
    if (key == "hovercraft") {
        auto s=base("Turbo Straight-six"); s.name="Lunex hovercraft impeller"; s.idle=1450;s.redline=5800;s.propeller=true;s.propBlades=5;s.propGear=.57;s.propLevel=.85;s.crackle=0;s.inertia=.95;s.whistle=.5;
        return {s,1450,3800,2400,.68,"air"};
    }
    if (key == "raumschiff") {
        auto s=base("Twin-rotor Rotary"); s.name="Lunex fictional pulse core";s.idle=850;s.redline=5700;s.crackle=0;s.exNoise=.12;s.exLevel=.64;s.inLevel=.2;s.mechLevel=.12;s.inertia=.7;
        return {s,850,3550,1250,.52,"plasma"};
    }
    throw std::runtime_error("unknown Lunex vehicle key: " + key);
}
static void write_u16(std::ostream& f, uint16_t x) { char b[2]{char(x),char(x>>8)}; f.write(b,2); }
static void write_u32(std::ostream& f, uint32_t x) { char b[4]{char(x),char(x>>8),char(x>>16),char(x>>24)};f.write(b,4); }
static void wav(const std::string& path, const std::vector<float>& x) {
    std::ofstream f(path,std::ios::binary); if(!f) throw std::runtime_error("cannot write WAV");
    f.write("RIFF",4);write_u32(f,36+uint32_t(x.size()*2));f.write("WAVEfmt ",8);write_u32(f,16);write_u16(f,1);write_u16(f,1);write_u32(f,RATE);write_u32(f,RATE*2);write_u16(f,2);write_u16(f,16);f.write("data",4);write_u32(f,uint32_t(x.size()*2));
    for(float a:x)write_u16(f,static_cast<uint16_t>(static_cast<int16_t>(std::lround(clampd(a,-.98,.98)*32767))));if(!f) throw std::runtime_error("WAV write failed");
}
static float rms(const std::vector<float>& x) { double ss=0;for(float a:x)ss+=a*a;return float(std::sqrt(ss/std::max<size_t>(1,x.size()))); }
static void render(const std::string& key,const std::string& state,const std::string& perspective,const std::string& path,double explicit_rpm=-1,double explicit_gas=-1) {
    const auto p=profile(key); const int mic=perspective=="outside"?0:perspective=="bay"?1:perspective=="cabin"?2:-1;
    if(mic<0)throw std::runtime_error("unknown perspective");
    bool one=state=="start"||state=="stop"; double rpm=p.idle_rpm, gas=.09,target=.085;
    if(state=="load"||state=="flight"){rpm=p.load_rpm;gas=p.load_gas;target=.16;}
    else if(state=="coast"){rpm=p.coast_rpm;gas=.02;target=.075;}
    else if(state=="hover"||state=="lift"){rpm=state=="lift"?p.idle_rpm*1.35:p.idle_rpm*1.12;gas=.22;target=.10;}
    else if(state=="band_coast"||state=="band_load"){
        if(p.family!="road"||!std::isfinite(explicit_rpm)||!std::isfinite(explicit_gas)
          ||explicit_rpm<p.spec.idle||explicit_rpm>p.spec.redline||explicit_gas<0||explicit_gas>1)
            throw std::runtime_error("road band requires valid explicit RPM and gas");
        rpm=explicit_rpm;gas=explicit_gas;
        const double fraction=(rpm-p.spec.idle)/(p.spec.redline-p.spec.idle);
        target=state=="band_load"?(.112+.055*fraction):(.060+.030*fraction);
    }
    else if(!one&&state!="idle")throw std::runtime_error("unknown state");
    if(state=="start"||state=="stop")target=.11;
    Engine engine(p.spec); Studio studio; studio.mic=mic; studio.volume=.65;studio.levelControl=.55;
    constexpr int block=256;std::vector<float> buf(block*2);std::vector<float> samples; const auto t0=std::chrono::steady_clock::now();
    if(state=="start"){engine.setCold(1.0);engine.start();engine.setThrottle(.08);}
    else {engine.warmStart();engine.hold(rpm,gas);for(int i=0;i<96;i++)studio.render(engine,buf.data(),block);if(state=="stop"){engine.release();engine.setThrottle(0);engine.toggleIgnition();}}
    const int frames=int(RATE*(one?3.5:2.8));double actual_rpm=0,actual_gas=0;int blocks=0;double lp=0,lf=0;
    for(int i=0;i<frames;i+=block){const int n=std::min(block,frames-i);studio.render(engine,buf.data(),n);const auto t=engine.telemetry();actual_rpm+=t.rpm;actual_gas+=t.throttle;++blocks;
        for(int j=0;j<n;j++){double x=.5*(buf[2*j]+buf[2*j+1]);if(key=="raumschiff"){ // fictional layered resonance; engine is the pulse source
            lp+=.055*(x-lp);lf+=.008*(x-lf);double tsec=double(i+j)/RATE;double freq=state=="flight"||state=="load"?106:39;double ring=std::sin(2*PI*freq*tsec)*std::min(.2,4.0*std::abs(lf));x=.48*x+.85*lp+.4*ring;
        } samples.push_back(float(x));}}
    if(!one){size_t cross=RATE/10,n=samples.size();for(size_t i=0;i<cross;i++){double t=double(i)/cross;samples[i]=float(samples[n-cross+i]*(1-t)+samples[i]*t);}samples.resize(n-cross);}else{size_t fade=RATE/12;for(size_t i=0;i<fade;i++){samples[i]*=float(i)/fade;samples[samples.size()-1-i]*=float(i)/fade;}}
    const float measured=rms(samples); if(!std::isfinite(measured)||measured<1e-5)throw std::runtime_error("silent/invalid simulation");
    if(mic==2)target*=.65;else if(mic==1)target*=.9;double gain=std::min(5.,target/measured);for(auto& x:samples)x=float(clampd(x*gain,-.93,.93));
    // Opt-in source data is WAV PCM (mono for Bevy spatial panning).
    wav(path,samples);double sec=double(samples.size())/RATE;double wall=std::chrono::duration<double>(std::chrono::steady_clock::now()-t0).count();
    std::ofstream m(path+".json");m<<std::fixed<<std::setprecision(4)<<"{\n  \"vehicle\": \""<<key<<"\",\n  \"engine\": \""<<p.spec.name<<"\",\n  \"state\": \""<<state<<"\",\n  \"perspective\": \""<<perspective<<"\",\n  \"target_rpm\": "<<rpm<<",\n  \"mean_rpm\": "<<actual_rpm/blocks<<",\n  \"mean_throttle\": "<<actual_gas/blocks<<",\n  \"seconds\": "<<sec<<",\n  \"loop\": "<<(one?"false":"true")<<",\n  \"loop_start_frame\": 0,\n  \"loop_end_frame\": "<<samples.size()<<",\n  \"rms\": "<<rms(samples)<<",\n  \"render_wall_seconds\": "<<wall<<"\n}\n";
    std::printf("%s %s %s %.2fs %.2f rms %.2f render wall s\n",key.c_str(),state.c_str(),perspective.c_str(),sec,rms(samples),wall);
}
int main(int argc,char** argv){
    try{
        if(argc!=5&&argc!=7){
            std::fprintf(stderr,"Usage: lunex-render <vehicle> <idle|load|coast|start|stop|hover|flight|lift|band_coast|band_load> <outside|bay|cabin> <file.wav> [rpm gas]\n");
            return 2;
        }
        const std::string state=argv[2];
        const bool band=state=="band_coast"||state=="band_load";
        if(band!=(argc==7))throw std::runtime_error("explicit RPM/gas arguments required only for band states");
        render(argv[1],state,argv[3],argv[4],band?std::stod(argv[5]):-1,band?std::stod(argv[6]):-1);
        return 0;
    }catch(const std::exception& e){std::fprintf(stderr,"%s\n",e.what());return 1;}
}