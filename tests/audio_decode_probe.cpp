#include "audio.h"
#include <algorithm>
#include <array>
#include <chrono>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <mfapi.h>
#include <stdexcept>

void vlq(std::vector<unsigned char>& bytes,unsigned value){std::array<unsigned char,4> parts{};unsigned count=0;parts[count++]=value&127;while((value>>=7)!=0)parts[count++]=128|(value&127);while(count)bytes.push_back(parts[--count]);}
std::vector<unsigned char> song(unsigned hold,unsigned tempo,unsigned beats){
    std::vector<unsigned char> track={0,255,81,3,static_cast<unsigned char>(tempo>>16),static_cast<unsigned char>(tempo>>8),static_cast<unsigned char>(tempo),0,255,88,4,static_cast<unsigned char>(beats),2,24,8,0,192,19,0,144,71,96};
    vlq(track,hold);track.insert(track.end(),{128,71,0});vlq(track,192);track.insert(track.end(),{255,47,0});
    std::vector<unsigned char> bytes={'M','T','h','d',0,0,0,6,0,0,0,1,1,224,'M','T','r','k',0,0,0,static_cast<unsigned char>(track.size())};bytes.insert(bytes.end(),track.begin(),track.end());return bytes;
}
std::vector<unsigned char> contents(const char* path){
    FILE* file=nullptr;if(fopen_s(&file,path,"rb")||!file)throw std::runtime_error("Cannot open audio fixture");
    std::vector<unsigned char> bytes;unsigned char part[65536];for(size_t count;(count=fread(part,1,sizeof(part),file))!=0;)bytes.insert(bytes.end(),part,part+count);
    fclose(file);return bytes;
}
// A stream must produce exactly the samples of the fully decoded sound, repeated over the same loop region.
void compare(const char* path){
    auto bytes=contents(path);auto full=decode_audio(bytes);if(full.stream)throw std::runtime_error("Full decoding returned a stream");
    size_t block=full.format.nBlockAlign;uint64_t frames=full.pcm.size()/block,begin=full.loop_start,end=full.loop_length?begin+full.loop_length:frames;
    for(uint64_t start:{uint64_t{0},frames/3,end-1,end+12345}){
        auto data=decode_audio(bytes,1);if(!data.stream)throw std::runtime_error("Long sound was not streamed");
        if(memcmp(&data.format,&full.format,sizeof(full.format))||data.decoder!=full.decoder||data.ignore_pitch!=full.ignore_pitch)throw std::runtime_error("Stream format differs");
        AudioLoop loop(std::move(data.stream));loop.start(start);
        uint64_t expected=start>=end?begin+(start-begin)%(end-begin):start,total=0;std::vector<unsigned char> chunk;
        for(int part=0;part<9&&total<frames*5/2;++part){
            size_t count=std::max<size_t>(1000,static_cast<size_t>(frames/3))+part;loop.fill(chunk,count);
            for(size_t i=0;i<count;++i){
                if(memcmp(chunk.data()+i*block,full.pcm.data()+expected*block,block)){char error[200];sprintf_s(error,"%s: stream differs at source frame %llu (start %llu, played %llu)",path,expected,start,total+i);throw std::runtime_error(error);}
                if(i==count/2&&loop.source(total+i)!=expected)throw std::runtime_error("Stream position differs");
                if(++expected==end)expected=begin;
            }
            total+=count;
        }
    }
    std::printf("%s: %llu frames, loop %llu..%llu: stream identical\n",path,frames,begin,end);
}
void measure(const char* path){
    using Clock=std::chrono::steady_clock;auto bytes=contents(path);
    auto ms=[](Clock::time_point from){return std::chrono::duration<double,std::milli>(Clock::now()-from).count();};
    auto began=Clock::now();auto data=decode_audio(bytes,1);AudioLoop loop(std::move(data.stream));loop.start(0);std::vector<unsigned char> chunk;loop.fill(chunk,data.format.nSamplesPerSec/4);
    double opened=ms(began);began=Clock::now();double worst=0;
    for(int i=0;i<400;++i){auto one=Clock::now();loop.fill(chunk,data.format.nSamplesPerSec/4);worst=std::max(worst,ms(one));}
    std::printf("{\"seconds\":%llu,\"start_ms\":%.2f,\"decode_100s_ms\":%.2f,\"worst_chunk_ms\":%.2f}\n",data.duration_us/1000000,opened,ms(began),worst);
}
int main(int count,char** arguments){
    if(count>2){
        CoInitializeEx(nullptr,COINIT_MULTITHREADED);MFStartup(MF_VERSION,MFSTARTUP_FULL);
        try{for(int i=2;i<count;++i)if(!strcmp(arguments[1],"measure"))measure(arguments[i]);else compare(arguments[i]);return 0;}
        catch(const std::exception& error){std::fprintf(stderr,"%s\n",error.what());return 1;}
    }
    try {
        struct Case {unsigned hold,tempo,beats;uint64_t end,segment;};
        // Segment lengths measured from the original Windows importer: 3072,6144,2304,3072 music ticks.
        for(const auto& test:std::array<Case,4>{{{576,500000,4,800000,2000000},{2016,500000,4,2300000,4000000},{576,500000,3,800000,1500000},{576,666667,4,1066667,2666668}}}){
            auto data=decode_audio(song(test.hold,test.tempo,test.beats));
            if(!data.is_midi||data.duration_us!=test.end||data.midi_segment_us!=test.segment)throw std::runtime_error("MIDI EOT/whole-measure duration mismatch");
        }
        bool rejected=false;try{decode_audio(song(576,500000,0));}catch(const std::runtime_error&){rejected=true;}
        if(!rejected)throw std::runtime_error("Zero-beat MIDI meter accepted");
        std::puts("MIDI file end, four original segment-length oracles and invalid meter rejection: PASS");return 0;
    }catch(const std::exception& error){std::fprintf(stderr,"%s\n",error.what());return 1;}
}
