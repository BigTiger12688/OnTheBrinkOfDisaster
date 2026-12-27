#define NOMINMAX
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <fcntl.h>
#include <io.h>
#include <algorithm>
#include <cmath>
#include <filesystem>
#include <fstream>
#include <iostream>
#include <memory>
#include <stdexcept>
#include <string>
#include <vector>
#include "sherpa-onnx/c-api/c-api.h"
#include "yyjson.h"
#include "spoken_numbers.h"

namespace fs = std::filesystem;
using std::string;
using std::runtime_error;
using Tts = std::unique_ptr<const SherpaOnnxOfflineTts, decltype(&SherpaOnnxDestroyOfflineTts)>;
using Wave = std::unique_ptr<const SherpaOnnxWave, decltype(&SherpaOnnxFreeWave)>;
using Audio = std::unique_ptr<const SherpaOnnxGeneratedAudio, decltype(&SherpaOnnxDestroyOfflineTtsGeneratedAudio)>;

struct Profile {
    const char *id, *reference, *transcript;
    float base_speed, silence;
    bool english;
};

constexpr char zh[] = "只剩十分钟了！别再等了，马上检查附件，然后提交！";
constexpr char en[] = "Ten minutes left! Check the attachments and submit now!";
constexpr Profile profiles[] = {
    {"m1", "References/m1.wav", zh, .963f, .2f, false},
    {"f1", "References/f1.wav", zh, .94f, .72f, false},
    {"enm", "References/enm.wav", en, .95f, .65f, true},
    {"enf", "References/enf.wav", en, .95f, .65f, true},
};

static string value(yyjson_val *obj, const char *name) {
    auto item=yyjson_obj_get(obj,name);
    if(!yyjson_is_str(item)) throw runtime_error("Missing speech parameter");
    string data(yyjson_get_str(item),yyjson_get_len(item));
    if(data.empty()||data.find('\0')!=string::npos)
        throw runtime_error("Invalid speech parameter");
    return data;
}

static Tts load_model() {
    SherpaOnnxOfflineTtsConfig cfg{};
    auto &zip=cfg.model.zipvoice;
    zip.encoder="encoder.int8.onnx";
    zip.decoder="decoder.int8.onnx";
    zip.vocoder="vocos_24khz.onnx";
    zip.tokens="tokens.txt";
    zip.lexicon="lexicon.txt,lexicon-en-us.txt";
    for(auto path:{zip.encoder,zip.decoder,zip.vocoder,zip.tokens,"lexicon.txt","lexicon-en-us.txt"}) {
        if(!fs::is_regular_file(path)||fs::file_size(path)==0)
            throw runtime_error("Incomplete ZipVoice model or lexicon");
    }
    zip.feat_scale=.1f;
    zip.t_shift=.5f;
    zip.target_rms=.1f;
    zip.guidance_scale=1.f;
    cfg.model.num_threads=4;
    cfg.model.provider="cpu";
    Tts tts(SherpaOnnxCreateOfflineTts(&cfg),SherpaOnnxDestroyOfflineTts);
    if(!tts) throw runtime_error("ZipVoice initialization failed");
    return tts;
}

// ZipVoice uses speed when estimating the *combined* reference/target length.
// A fast value can shorten the target to zero. Change only the finished speech
// with WSOLA (50 ms window, 25 ms hop, 12 ms alignment search at 24 kHz).
static std::vector<float> change_tempo(const float *src,int n,double speed) {
    constexpr int hop=600, window=2*hop, search=288;
    int size=int(std::lround(n/speed));
    std::vector<float> result(size);
    std::copy_n(src,window,result.begin());
    for(int pos=hop;pos+hop<size;pos+=hop) {
        const int length=std::min(window,size-pos);
        int expected=std::clamp(int(std::lround(pos*speed)),0,n-length);
        int best=expected;
        if(pos+window>=size) best=n-length;
        else {
            double quality=-1.e10;
            for(int p=std::max(0,expected-search);p<=std::min(n-length,expected+search);++p) {
                double dot=0., energy=1.e-12;
                for(int j=0;j<hop;j+=3) {
                    dot+=src[p+j]*result[pos+j];
                    energy+=src[p+j]*src[p+j];
                }
                const double q=dot/std::sqrt(energy)-.00002*std::abs(p-expected);
                if(q>quality) {quality=q;best=p;}
            }
        }
        for(int j=0;j<hop;j++) {
            const float w=float(j)/hop;
            result[pos+j]+=(src[best+j]-result[pos+j])*w;
        }
        std::copy_n(src+best+hop,length-hop,result.begin()+pos+hop);
    }
    return result;
}

static void save_wav(const fs::path &path,const SherpaOnnxGeneratedAudio &audio,double speed) {
    if(!audio.samples||audio.sample_rate!=24000||audio.n<2400||audio.n>64000000)
        throw runtime_error("Invalid speech output");
    std::vector<float> scaled;
    if(std::abs(speed-1.)>.001) {
        std::vector<float> padded(audio.samples, audio.samples+audio.n);
        padded.resize(padded.size()+1440, 0.f);
        scaled=change_tempo(padded.data(), int(padded.size()), speed);
        scaled.resize(size_t(std::lround(audio.n/speed)));
    }
    const float *samples=scaled.empty()?audio.samples:scaled.data();
    const int count=scaled.empty()?audio.n:int(scaled.size());
    double peak=0;
    for(int i=0;i<count;++i) {
        double x=samples[i];
        if(!std::isfinite(x)) throw runtime_error("Invalid waveform");
        peak=std::max(peak,std::abs(x));
    }
    if(peak<.01)throw runtime_error("Silent speech output");
    double gain=32767*.96/peak;
    fs::create_directories(path.parent_path());
    std::ofstream out(path,std::ios::binary);
    if(!out)throw runtime_error("Cannot open output WAV");
    uint32_t bytes=uint32_t(count)*2;
    const uint32_t header[11]={0x46464952,bytes+36,0x45564157,0x20746d66,16,0x10001,24000,48000,0x100002,0x61746164,bytes};
    out.write(reinterpret_cast<const char*>(header),sizeof(header));
    int16_t buffer[8192];
    for(int start=0;start<count;start+=8192) {
        int n=std::min(8192,count-start);
        for(int i=0;i<n;++i) buffer[i]=static_cast<int16_t>(std::lround(gain*samples[start+i]));
        out.write(reinterpret_cast<const char*>(buffer),n*2);
    }
    out.close();
    if(!out)throw runtime_error("Failed to write output WAV");
}

static void synthesize(const string &line,Tts &tts) {
    using Json = std::unique_ptr<yyjson_doc,decltype(&yyjson_doc_free)>;
    Json doc(yyjson_read(line.data(),line.size(),0),yyjson_doc_free);
    if(!doc)throw runtime_error("Invalid UTF-8 JSON");
    auto obj=yyjson_doc_get_root(doc.get());
    auto voice=value(obj,"voice");
    auto text=value(obj,"text");
    auto path=fs::u8path(value(obj,"path"));
    if(!path.is_absolute()||path.extension()!=L".wav")
        throw runtime_error("Expected an absolute WAV filename");
    if(std::count_if(text.begin(),text.end(),[](unsigned char c){return (c&0xc0)!=0x80;})>2000)
        throw runtime_error("The speech text exceeds 2000 characters");
    auto rate=yyjson_obj_get(obj,"speed");
    double speed=yyjson_is_num(rate)?yyjson_get_num(rate):1.;
    if(!std::isfinite(speed)||speed<.6||speed>1.6)
        throw runtime_error("Invalid speech rate");
    const Profile *profile=nullptr;
    for(auto &p:profiles)if(voice==p.id)profile=&p;
    if(!profile)throw runtime_error("Unknown voice");
    text=spoken::normalize(std::move(text),profile->english);
    if(!fs::is_regular_file(profile->reference)) throw runtime_error("Missing reference audio");
    Wave ref(SherpaOnnxReadWave(profile->reference),SherpaOnnxFreeWave);
    if(!ref||!ref->samples||ref->sample_rate!=24000||ref->num_samples<24000)
        throw runtime_error("Invalid reference audio");
    if(!tts)tts=load_model();
    SherpaOnnxGenerationConfig cfg{};
    cfg.reference_audio=ref->samples;
    cfg.reference_audio_len=ref->num_samples;
    cfg.reference_sample_rate=ref->sample_rate;
    cfg.reference_text=profile->transcript;
    cfg.num_steps=4;
    cfg.speed=profile->base_speed;
    cfg.silence_scale=profile->silence;
    cfg.extra="{\"min_char_in_sentence\":30}";
    Audio audio(SherpaOnnxOfflineTtsGenerateWithConfig(tts.get(),text.c_str(),&cfg,nullptr,nullptr),
                SherpaOnnxDestroyOfflineTtsGeneratedAudio);
    if(!audio)throw runtime_error("ZipVoice could not synthesize this text");
    save_wav(path,*audio,speed);
}

static void reply_error(const char *msg) {
    auto doc=yyjson_mut_doc_new(nullptr);
    auto obj=yyjson_mut_obj(doc);yyjson_mut_doc_set_root(doc,obj);
    yyjson_mut_obj_add_bool(doc,obj,"ok",false);
    yyjson_mut_obj_add_str(doc,obj,"error",msg);
    auto data=yyjson_mut_write(doc,0,nullptr);
    std::cout<<(data?data:"{\"ok\":false,\"error\":\"Speech failed\"}")<<'\n'<<std::flush;
    std::free(data);yyjson_mut_doc_free(doc);
}

int main(int argc, char **argv) {
    _setmode(_fileno(stdin),_O_BINARY);
    _setmode(_fileno(stdout),_O_BINARY);
    wchar_t self[32768];
    auto n=GetModuleFileNameW(nullptr,self,32768);
    if(n==0||n>=32768)return 1;
    fs::current_path(fs::path(self).parent_path());
    Tts tts(nullptr,SherpaOnnxDestroyOfflineTts);
    // Open the model while the user is editing. Only the optional desktop
    // invocation preloads. Plain stdin clients retain lazy initialization.
    if (argc == 2 && string(argv[1]) == "--preload") {
        try { tts = load_model(); } catch (const std::exception &) {
            // Retry on the first real utterance to report the usual JSON error.
        }
    }
    string line;
    while(std::getline(std::cin,line)) {
        try {
            synthesize(line,tts);
            std::cout<<"{\"ok\":true}\n"<<std::flush;
        } catch (const fs::filesystem_error &) {
            reply_error("Could not access speech model or WAV folder");
        } catch (const runtime_error &ex) {
            reply_error(ex.what());
        } catch (...) {
            reply_error("Speech synthesis failed");
        }
    }
}
