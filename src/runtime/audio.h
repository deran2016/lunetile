#pragma once
#include <windows.h>
#include <mmreg.h>
#include <cstdint>
#include <memory>
#include <string>
#include <vector>

struct MidiEvent {
    uint64_t microseconds=0;
    DWORD message=0;
    std::vector<unsigned char> sysex;
};
// 16-bit PCM decoded on demand. decode() returns fewer bytes than asked only at the end of the file.
struct AudioStream {
    WAVEFORMATEX format{};
    uint64_t frames=0; // 0 until the decoder knows the exact length.
    uint64_t duration_us=0;
    UINT32 loop_start=0,loop_length=0;
    bool ignore_pitch=false;
    std::string decoder;
    virtual ~AudioStream()=default;
    virtual size_t decode(unsigned char* target,size_t bytes)=0;
    // Exact frame position; false when the file ends first.
    virtual bool seek(uint64_t frame)=0;
};
// Endless playback of a stream with the same loop region as a fully decoded sound.
class AudioLoop {
    struct Segment {uint64_t played,source,length;};
    std::vector<Segment> segments;
    uint64_t position=0,produced=0;
    uint64_t finish()const;
    void rewind();
public:
    std::unique_ptr<AudioStream> stream;
    explicit AudioLoop(std::unique_ptr<AudioStream> source):stream(std::move(source)){}
    void start(uint64_t frame);
    void fill(std::vector<unsigned char>& pcm,size_t frames);
    // Source frame heard after the output voice played this many frames.
    uint64_t source(uint64_t played);
};
struct AudioData {
    WAVEFORMATEX format{};
    std::vector<unsigned char> pcm;
    std::vector<MidiEvent> midi;
    uint64_t duration_us=0,midi_segment_us=0;
    UINT32 loop_start=0,loop_length=0;
    bool is_midi=false;
    bool ignore_pitch=false;
    std::string decoder;
    std::unique_ptr<AudioStream> stream;
};
// With stream_above, compressed music whose decoded size exceeds that many bytes is returned as a stream.
AudioData decode_audio(std::vector<unsigned char> bytes,size_t stream_above=0);
void init_audio();
void audio_shutdown();
