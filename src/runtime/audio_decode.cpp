#include <windows.h>
#include <mfapi.h>
#include <mfidl.h>
#include <mfreadwrite.h>
#include <shlwapi.h>
#include <wrl/client.h>
#include <vorbis/vorbisfile.h>
#include <algorithm>
#include <cmath>
#include <cstring>
#include <limits>
#include <memory>
#include <stdexcept>
#include "audio.h"

namespace {
constexpr size_t limit=128*1024*1024;
constexpr DWORD all_streams=static_cast<DWORD>(MF_SOURCE_READER_ALL_STREAMS),first_audio=static_cast<DWORD>(MF_SOURCE_READER_FIRST_AUDIO_STREAM),media_source=static_cast<DWORD>(MF_SOURCE_READER_MEDIASOURCE);
uint16_t le16(const unsigned char* p){return p[0]|p[1]<<8;}
uint32_t le32(const unsigned char* p){return p[0]|p[1]<<8|p[2]<<16|static_cast<uint32_t>(p[3])<<24;}
uint32_t be32(const unsigned char* p){return static_cast<uint32_t>(p[0])<<24|p[1]<<16|p[2]<<8|p[3];}
void require(bool yes,const char* error){if(!yes)throw std::runtime_error(error);}
void checked(HRESULT hr,const char* error){if(FAILED(hr))throw std::runtime_error(std::string(error)+" (HRESULT "+std::to_string(static_cast<unsigned long>(hr))+")");}
template<class Result> void shape(Result& result,unsigned channels,unsigned rate){
    require(channels>=1&&channels<=8&&rate>=8000&&rate<=192000,"Unsupported audio channel count or sample rate");
    result.format.wFormatTag=WAVE_FORMAT_PCM;result.format.nChannels=static_cast<WORD>(channels);
    result.format.nSamplesPerSec=rate;result.format.wBitsPerSample=16;
    result.format.nBlockAlign=static_cast<WORD>(channels*2);result.format.nAvgBytesPerSec=rate*channels*2;
}
void append(AudioData& result,const unsigned char* bytes,size_t count){require(count<=limit-result.pcm.size(),"Decoded audio exceeds 128 MiB");result.pcm.insert(result.pcm.end(),bytes,bytes+count);}
AudioData media(const std::vector<unsigned char>& bytes,size_t stream_above);
// Decodes everything unless the caller accepts a stream and the sound is long.
AudioData finish(std::unique_ptr<AudioStream> stream,size_t stream_above){
    AudioData result;result.format=stream->format;result.decoder=stream->decoder;result.ignore_pitch=stream->ignore_pitch;
    // An unknown length counts as long: a stream handles short sounds as well.
    uint64_t estimate=stream->frames?stream->frames:stream->duration_us*stream->format.nSamplesPerSec/1000000;
    // A loop shorter than a second would seek all the time; such a sound is decoded once.
    bool short_loop=stream->loop_length&&stream->loop_length<stream->format.nSamplesPerSec&&estimate*stream->format.nBlockAlign<=limit;
    if(stream_above&&!short_loop&&(!estimate||estimate*stream->format.nBlockAlign>stream_above)){
        result.loop_start=stream->loop_start;result.loop_length=stream->loop_length;
        result.duration_us=estimate*1000000/stream->format.nSamplesPerSec;result.stream=std::move(stream);return result;
    }
    if(estimate)result.pcm.reserve(static_cast<size_t>(std::min<uint64_t>(estimate*stream->format.nBlockAlign,limit)));
    std::vector<unsigned char> buffer(65536/stream->format.nBlockAlign*stream->format.nBlockAlign);
    for(size_t count;(count=stream->decode(buffer.data(),buffer.size()))!=0;)append(result,buffer.data(),count);
    result.loop_start=stream->loop_start;result.loop_length=stream->loop_length;
    require(!result.loop_length||static_cast<uint64_t>(result.loop_start)+result.loop_length<=result.pcm.size()/result.format.nBlockAlign,"Invalid Vorbis loop bounds");
    return result;
}
// Players of the RGSS era accept files whose sizes disagree with the header; use the bytes that exist.
AudioData wave(const std::vector<unsigned char>& bytes){
    require(bytes.size()>=12&&memcmp(bytes.data()+8,"WAVE",4)==0,"Invalid RIFF WAVE header");
    size_t end=static_cast<size_t>(le32(bytes.data()+4))+8;if(end<=12||end>bytes.size())end=bytes.size();
    const unsigned char *format=nullptr,*samples=nullptr,*sampler=nullptr;size_t fmt_size=0,count=0,smpl_size=0;
    for(size_t pos=12;end-pos>=8;){
        auto* chunk=bytes.data()+pos;size_t size=le32(chunk+4);pos+=8;
        size=std::min(size,end-pos);
        if(!memcmp(chunk,"fmt ",4)){format=bytes.data()+pos;fmt_size=size;}
        if(!memcmp(chunk,"data",4)){samples=bytes.data()+pos;count=size;}
        if(!memcmp(chunk,"smpl",4)){sampler=bytes.data()+pos;smpl_size=size;}
        pos+=size;if((size&1)&&pos<end)++pos;
    }
    require(format&&fmt_size>=16&&samples,"WAVE requires fmt and data chunks");
    unsigned tag=le16(format),channels=le16(format+2),rate=le32(format+4),block=le16(format+12),bits=le16(format+14);
    if(tag==WAVE_FORMAT_EXTENSIBLE){require(fmt_size>=40&&le16(format+16)>=22,"Truncated extensible WAVE");tag=le16(format+24);}
    if(tag!=WAVE_FORMAT_PCM&&tag!=WAVE_FORMAT_IEEE_FLOAT)return media(bytes,0);
    require((tag==WAVE_FORMAT_PCM&&(bits==8||bits==16||bits==24||bits==32))||(tag==WAVE_FORMAT_IEEE_FLOAT&&bits==32),"Only PCM/float WAVE is supported");
    require(block==channels*(bits/8)&&block,"Invalid WAVE block alignment");
    count-=count%block;
    AudioData result;shape(result,channels,rate);result.decoder="wav";
    size_t values=count/(bits/8);require(values<=limit/2,"Decoded WAVE exceeds 128 MiB");result.pcm.resize(values*2);
    for(size_t i=0;i<values;++i){
        auto* p=samples+i*(bits/8);int value=0;
        if(tag==WAVE_FORMAT_IEEE_FLOAT){float f;memcpy(&f,p,4);require(std::isfinite(f),"Non-finite WAVE sample");value=static_cast<int>(std::clamp(f,-1.0f,1.0f)*32767);}
        else if(bits==8)value=(static_cast<int>(*p)-128)*256;
        else if(bits==16)value=static_cast<int16_t>(le16(p));
        else if(bits==24)value=static_cast<int16_t>(le16(p+1));
        else value=static_cast<int16_t>(le16(p+2));
        result.pcm[i*2]=static_cast<unsigned char>(value);result.pcm[i*2+1]=static_cast<unsigned char>(value>>8);
    }
    if(sampler&&smpl_size>=60&&le32(sampler+28)>0){
        require(le32(sampler+40)==0,"Unsupported WAVE ping-pong/reverse loop");
        result.loop_start=le32(sampler+44);uint64_t stop=static_cast<uint64_t>(le32(sampler+48))+1;
        require(stop>result.loop_start&&stop<=count/block,"Invalid WAVE loop bounds");result.loop_length=static_cast<UINT32>(stop-result.loop_start);
    }
    return result;
}
struct OggStream:AudioStream {
    std::vector<unsigned char> bytes;size_t pos=0;OggVorbis_File file{};bool opened=false;
    static size_t read_bytes(void* target,size_t unit,size_t count,void* source){auto& m=*static_cast<OggStream*>(source);if(!unit)return 0;size_t items=std::min(count,(m.bytes.size()-m.pos)/unit);memcpy(target,m.bytes.data()+m.pos,items*unit);m.pos+=items*unit;return items;}
    static int seek_bytes(void* source,ogg_int64_t offset,int origin){auto& m=*static_cast<OggStream*>(source);int64_t base=origin==SEEK_SET?0:origin==SEEK_CUR?static_cast<int64_t>(m.pos):origin==SEEK_END?static_cast<int64_t>(m.bytes.size()):-1;if(base<0||offset< -base||offset>static_cast<int64_t>(m.bytes.size())-base)return -1;m.pos=static_cast<size_t>(base+offset);return 0;}
    static long tell_bytes(void* source){return static_cast<long>(static_cast<OggStream*>(source)->pos);}
    explicit OggStream(std::vector<unsigned char> input):bytes(std::move(input)){
        require(ov_open_callbacks(this,&file,nullptr,0,{read_bytes,seek_bytes,nullptr,tell_bytes})==0,"Invalid Ogg Vorbis stream");opened=true;
        try{describe();}catch(...){ov_clear(&file);opened=false;throw;}
    }
    ~OggStream()override{if(opened)ov_clear(&file);}
    void describe(){
        auto* info=ov_info(&file,0);require(info!=nullptr,"Missing Vorbis information");shape(*this,info->channels,info->rate);decoder="vorbis";
        for(long i=1;i<ov_streams(&file);++i){auto* link=ov_info(&file,static_cast<int>(i));require(link&&link->channels==format.nChannels&&link->rate==static_cast<long>(format.nSamplesPerSec),"Chained Vorbis changes format");}
        ogg_int64_t total=ov_pcm_total(&file,-1);if(total>0)frames=static_cast<uint64_t>(total);
        auto* comments=ov_comment(&file,0);uint64_t start=0,length=0,finish=0;bool has_start=false,has_length=false,has_end=false;
        if(comments)for(int i=0;i<comments->comments;++i){
            std::string item(comments->user_comments[i],comments->comment_lengths[i]);auto split=item.find('=');if(split==std::string::npos)continue;
            std::string key=item.substr(0,split);std::transform(key.begin(),key.end(),key.begin(),[](unsigned char c){return static_cast<char>(std::toupper(c));});
            if(key!="LOOPSTART"&&key!="LOOPLENGTH"&&key!="LOOPEND")continue;
            std::string number=item.substr(split+1);require(!number.empty()&&number.size()<=10&&number.find_first_not_of("0123456789")==std::string::npos,"Invalid Vorbis loop tag");
            uint64_t value=std::stoull(number);
            if(key=="LOOPSTART"){start=value;has_start=true;}else if(key=="LOOPLENGTH"){length=value;has_length=true;}else{finish=value;has_end=true;}
        }
        if(has_start||has_length||has_end){if(!has_length)length=has_end&&finish>=start?finish-start:frames-start;require(start<frames&&length>0&&length<=frames-start,"Invalid Vorbis loop bounds");loop_start=static_cast<UINT32>(start);loop_length=static_cast<UINT32>(length);}
    }
    size_t decode(unsigned char* target,size_t count)override{
        size_t done=0;
        while(done<count){
            int stream=0;long part=ov_read(&file,reinterpret_cast<char*>(target+done),static_cast<int>(std::min<size_t>(count-done,16384)),0,2,1,&stream);
            require(part>=0,"Corrupt Vorbis packet");if(!part)break;done+=part;
        }
        return done;
    }
    bool seek(uint64_t frame)override{if(frame>=frames)return false;require(ov_pcm_seek(&file,static_cast<ogg_int64_t>(frame))==0,"Vorbis seek failed");return true;}
};
struct MediaStream:AudioStream {
    template<class T> using ComPtr=Microsoft::WRL::ComPtr<T>;
    ComPtr<IStream> bytes;ComPtr<IMFSourceReader> reader;
    std::vector<unsigned char> pending;size_t used=0;uint64_t position=0;bool ended=false;
    explicit MediaStream(const std::vector<unsigned char>& input){
        bytes.Attach(SHCreateMemStream(input.data(),static_cast<UINT>(input.size())));require(bytes!=nullptr,"Cannot allocate audio byte stream");
        open();
        PROPVARIANT value;PropVariantInit(&value);
        if(SUCCEEDED(reader->GetPresentationAttribute(media_source,MF_PD_DURATION,&value))&&value.vt==VT_UI8)duration_us=value.uhVal.QuadPart/10;
        PropVariantClear(&value);
    }
    // Seeking inside MP3/WMA is not frame exact, so every restart opens the file again.
    void open(){
        reader.Reset();pending.clear();used=0;position=0;ended=false;
        checked(bytes->Seek({},STREAM_SEEK_SET,nullptr),"Rewind audio bytes");
        ComPtr<IMFByteStream> source;checked(MFCreateMFByteStreamOnStream(bytes.Get(),&source),"MF byte stream");
        checked(MFCreateSourceReaderFromByteStream(source.Get(),nullptr,&reader),"MF audio reader");
        checked(reader->SetStreamSelection(all_streams,FALSE),"MF deselect streams");
        checked(reader->SetStreamSelection(first_audio,TRUE),"MF audio stream");
        ComPtr<IMFMediaType> encoded;checked(reader->GetNativeMediaType(first_audio,0,&encoded),"MF encoded audio type");
        GUID codec{};checked(encoded->GetGUID(MF_MT_SUBTYPE,&codec),"MF encoded audio codec");
        ComPtr<IMFMediaType> requested;checked(MFCreateMediaType(&requested),"MF media type");
        checked(requested->SetGUID(MF_MT_MAJOR_TYPE,MFMediaType_Audio),"MF audio type");checked(requested->SetGUID(MF_MT_SUBTYPE,MFAudioFormat_PCM),"MF PCM type");
        checked(requested->SetUINT32(MF_MT_AUDIO_BITS_PER_SAMPLE,16),"MF sample width");
        checked(reader->SetCurrentMediaType(first_audio,nullptr,requested.Get()),"MF decoder format");
        ComPtr<IMFMediaType> actual;checked(reader->GetCurrentMediaType(first_audio,&actual),"MF decoded type");
        UINT32 channels=0,rate=0,bits=0;checked(actual->GetUINT32(MF_MT_AUDIO_NUM_CHANNELS,&channels),"MF channel count");checked(actual->GetUINT32(MF_MT_AUDIO_SAMPLES_PER_SECOND,&rate),"MF sample rate");checked(actual->GetUINT32(MF_MT_AUDIO_BITS_PER_SAMPLE,&bits),"MF sample size");require(bits==16,"MF decoder did not provide 16-bit PCM");
        shape(*this,channels,rate);decoder="media-foundation";
        ignore_pitch=codec==MFAudioFormat_WMAudioV8||codec==MFAudioFormat_WMAudioV9||codec==MFAudioFormat_WMAudio_Lossless||codec==MFAudioFormat_WMASPDIF;
    }
    void next_sample(){
        pending.clear();used=0;DWORD flags=0;ComPtr<IMFSample> sample;
        checked(reader->ReadSample(first_audio,0,nullptr,&flags,nullptr,&sample),"MF decode sample");
        require(!(flags&MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED),"Audio stream changes format");
        if(sample){ComPtr<IMFMediaBuffer> buffer;checked(sample->ConvertToContiguousBuffer(&buffer),"MF contiguous audio");BYTE* data=nullptr;DWORD count=0;checked(buffer->Lock(&data,nullptr,&count),"MF audio lock");pending.assign(data,data+count);buffer->Unlock();}
        if(flags&MF_SOURCE_READERF_ENDOFSTREAM)ended=true;
    }
    // A null target only skips ahead.
    size_t decode(unsigned char* target,size_t count)override{
        size_t done=0;
        while(done<count){
            if(used==pending.size()){if(ended)break;next_sample();continue;}
            size_t part=std::min(count-done,pending.size()-used);if(target)memcpy(target+done,pending.data()+used,part);used+=part;done+=part;
        }
        position+=done/format.nBlockAlign;if(done<count)frames=position;return done;
    }
    bool seek(uint64_t frame)override{
        if(frames&&frame>=frames)return false;
        if(frame<position)open();
        while(position<frame){size_t want=static_cast<size_t>(std::min<uint64_t>(frame-position,1<<20))*format.nBlockAlign;if(decode(nullptr,want)<want)return false;}
        return true;
    }
};
AudioData ogg(std::vector<unsigned char> bytes,size_t stream_above){return finish(std::make_unique<OggStream>(std::move(bytes)),stream_above);}
AudioData media(const std::vector<unsigned char>& bytes,size_t stream_above){return finish(std::make_unique<MediaStream>(bytes),stream_above);}
struct TickEvent {uint64_t tick;DWORD message;std::vector<unsigned char> sysex;unsigned tempo=0,beats=0,denominator=2;};
AudioData midi(const std::vector<unsigned char>& bytes){
    require(bytes.size()>=14&&be32(bytes.data()+4)>=6&&be32(bytes.data()+4)<=bytes.size()-8,"Invalid MIDI header");
    unsigned format=(bytes[8]<<8)|bytes[9],tracks=(bytes[10]<<8)|bytes[11],division=(bytes[12]<<8)|bytes[13];
    require(format<=1&&tracks>0&&tracks<=256&&(format!=0||tracks==1)&&division&&!(division&0x8000),"MIDI requires SMF 0/1 with PPQ time division");
    size_t pos=8+be32(bytes.data()+4);std::vector<TickEvent> events;
    for(unsigned track=0;track<tracks;++track){require(bytes.size()-pos>=8&&!memcmp(bytes.data()+pos,"MTrk",4),"Missing MIDI track");size_t length=be32(bytes.data()+pos+4);pos+=8;require(length<=bytes.size()-pos,"Truncated MIDI track");size_t end=pos+length;uint64_t tick=0;unsigned running=0;
        auto byte=[&](){require(pos<end,"Truncated MIDI event");return static_cast<unsigned>(bytes[pos++]);};
        auto vlq=[&](){uint32_t value=0;for(int i=0;i<4;++i){unsigned part=byte();value=(value<<7)|(part&127);if(!(part&128))return value;}throw std::runtime_error("MIDI variable-length integer exceeds four bytes");};
        while(pos<end){tick+=vlq();require(tick<=0xffffffffull,"MIDI timeline exceeds supported range");unsigned status=byte();if(status<128){require(running>=128,"MIDI running status is missing");--pos;status=running;}
            require(events.size()<1000000,"MIDI exceeds one million events");
            if(status==255){running=0;unsigned type=byte();size_t size=vlq();require(size<=end-pos,"Truncated MIDI meta event");if(type==81){require(size==3,"Invalid MIDI tempo event");unsigned tempo=bytes[pos]<<16|bytes[pos+1]<<8|bytes[pos+2];require(tempo>0,"Zero MIDI tempo");events.push_back({tick,0,{},tempo});}if(type==88){require(size==4&&bytes[pos]>0&&bytes[pos+1]<=7,"Invalid MIDI time signature");events.push_back({tick,0,{},0,bytes[pos],bytes[pos+1]});}if(type==47)events.push_back({tick,0,{},0});pos+=size;}
            else if(status==240||status==247){running=0;size_t size=vlq();require(size<=end-pos&&size<=65536,"Invalid MIDI SysEx length");std::vector<unsigned char> packet;if(status==240)packet.push_back(240);packet.insert(packet.end(),bytes.begin()+pos,bytes.begin()+pos+size);events.push_back({tick,0,std::move(packet),0});pos+=size;}
            else{require(status>=128&&status<240,"Unsupported MIDI system event");running=status;unsigned first=byte();require(first<128,"Invalid MIDI channel data");unsigned second=0;if((status&240)!=192&&(status&240)!=208){second=byte();require(second<128,"Invalid MIDI channel data");}events.push_back({tick,status|(first<<8)|(second<<16),{},0});}
        }
    }
    std::stable_sort(events.begin(),events.end(),[](const auto& a,const auto& b){return a.tick<b.tick;});
    AudioData result;result.is_midi=true;result.decoder="windows-midi-port";uint64_t tick=0,microseconds=0,remainder=0,meter_origin=0;unsigned tempo=500000,beats=4,denominator=2;
    for(auto& event:events){uint64_t delta=(event.tick-tick)*tempo+remainder;microseconds+=delta/division;remainder=delta%division;tick=event.tick;require(microseconds<=24ull*60*60*1000000,"MIDI exceeds 24 hours");if(event.tempo)tempo=event.tempo;else if(event.beats){meter_origin=tick;beats=event.beats;denominator=event.denominator;}else if(event.message||!event.sysex.empty())result.midi.push_back({microseconds,event.message,std::move(event.sysex)});}
    result.duration_us=microseconds;require(result.duration_us>0&&!result.midi.empty(),"Empty MIDI song");
    // Windows imports one-shot SMF segments through the final whole measure; BGM loops retain the file end.
    uint64_t unit=1ull<<denominator,measure=static_cast<uint64_t>(division)*4*beats;
    uint64_t measures=std::max<uint64_t>(1,((tick-meter_origin)*unit+measure-1)/measure);
    uint64_t segment_tick=meter_origin+(measures*measure+unit-1)/unit;
    result.midi_segment_us=microseconds+((segment_tick-tick)*tempo+remainder)/division;
    require(result.midi_segment_us<=24ull*60*60*1000000,"MIDI segment exceeds 24 hours");return result;
}
}
uint64_t AudioLoop::finish()const{return stream->loop_length?static_cast<uint64_t>(stream->loop_start)+stream->loop_length:stream->frames;}
void AudioLoop::rewind(){require(stream->seek(stream->loop_start),"Audio loop start is outside the sound");position=stream->loop_start;}
void AudioLoop::start(uint64_t frame){
    // The end may become known only by reaching it, so a start beyond it is wrapped in a second pass.
    for(int pass=0;pass<2;++pass){
        uint64_t end=finish(),begin=stream->loop_start;
        if(end&&frame>=end)frame=begin+(frame-begin)%(end-begin);
        if(stream->seek(frame)){position=frame;return;}
    }
    throw std::runtime_error("Audio start position is unreachable");
}
void AudioLoop::fill(std::vector<unsigned char>& pcm,size_t count){
    const size_t block=stream->format.nBlockAlign;pcm.resize(count*block);size_t done=0;bool wrapped=false;
    while(done<count){
        uint64_t end=finish();size_t want=count-done;if(end)want=static_cast<size_t>(std::min<uint64_t>(want,end>position?end-position:0));
        size_t got=want?stream->decode(pcm.data()+done*block,want*block)/block:0;
        if(got){
            if(!segments.empty()&&segments.back().source+segments.back().length==position)segments.back().length+=got;
            else segments.push_back({produced,position,got});
            position+=got;produced+=got;done+=got;wrapped=false;
        }
        if(got<want||!want){require(!wrapped,"Empty audio loop");rewind();wrapped=true;}
    }
}
uint64_t AudioLoop::source(uint64_t played){
    while(segments.size()>1&&segments[1].played<=played)segments.erase(segments.begin());
    if(segments.empty())return position;
    auto& item=segments.front();return item.source+std::min(item.length,played>item.played?played-item.played:0);
}
AudioData decode_audio(std::vector<unsigned char> bytes,size_t stream_above){
    require(bytes.size()>=4&&bytes.size()<=limit,"Encoded audio must be 4 bytes..128 MiB");AudioData result;
    if(!memcmp(bytes.data(),"RIFF",4))result=wave(bytes);
    else if(!memcmp(bytes.data(),"OggS",4))result=ogg(std::move(bytes),stream_above);
    else if(!memcmp(bytes.data(),"MThd",4))return midi(bytes);
    else result=media(bytes,stream_above);
    if(result.stream)return result;
    require(!result.pcm.empty()&&result.pcm.size()%result.format.nBlockAlign==0,"Empty or unaligned audio samples");
    result.duration_us=result.pcm.size()/result.format.nBlockAlign*1000000ull/result.format.nSamplesPerSec;return result;
}
