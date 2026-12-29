# Long music plays as a stream. The harness provides Data/long.* (15 minutes) and Data/longloop.ogg.
def verify(condition, message); raise message unless condition; end
def bgm; Audio.__voices.find { |voice| voice[:channel] == 0 }; end
def memory
  call = Win32API.new('psapi', 'GetProcessMemoryInfo', 'LPL', 'I')
  buffer = [40].pack('L').ljust(40, "\0")
  verify(call.call(Win32API.new('kernel32', 'GetCurrentProcess', '', 'L').call, buffer, 40) != 0, 'Memory query')
  buffer.unpack('L*')[8]
end
report = []
Audio.bgm_play('Data/tone.wav', 1)
if Audio.__voices.empty?
  File.write('runtime-complete.txt', 'no audio device,false,false')
  exit
end
%w[ogg mp3 wma].each do |format|
  Audio.bgm_stop
  GC.start
  before = memory
  started = Process.clock_gettime(Process::CLOCK_MONOTONIC)
  Audio.bgm_play("Data/long.#{format}", 5)
  elapsed = (Process.clock_gettime(Process::CLOCK_MONOTONIC) - started) * 1000
  sleep 1.5
  voice = bgm
  verify(voice && voice[:samples] > 44100, "#{format} did not play")
  verify(voice[:duration_us].between?(890_000_000, 930_000_000), "#{format} duration #{voice[:duration_us]}")
  GC.start
  grown = (memory - before) / 1048576.0
  # Fully decoded, 15 minutes take 75 MiB in mono; a stream needs the encoded file and a second of sound.
  verify(grown < 50, "#{format} uses #{grown.round} MiB")
  verify(elapsed < 600, "#{format} started after #{elapsed.round} ms")
  report << [format, elapsed.round(1), grown.round(1)]
end

# Pitch, volume, fade and ME pause act on a stream as on a decoded sound.
Audio.bgm_play('Data/long.ogg', 5, 150)
sleep 0.5
first = bgm[:samples]
sleep 1
speed = (bgm[:samples] - first) / 44100.0
verify(speed.between?(1.3, 1.75), "Pitch 150 advanced #{speed} s in a second")
Audio.bgm_play('Data/long.ogg', 9, 150)
verify(bgm[:samples] > first, 'Volume change restarted the stream')
Audio.me_play('Data/tone.wav', 1)
sleep 0.1
paused = bgm
verify(paused[:paused], 'ME did not pause the stream')
sleep 0.3
verify(bgm[:samples] == paused[:samples], 'Paused stream advanced')
sleep 1.2
verify(!bgm[:paused] && bgm[:samples] > paused[:samples], 'Stream did not resume after ME')
Audio.bgm_fade(200)
sleep 0.5
verify(bgm.nil?, 'Stream did not fade out')

# Positions are source positions, inside the tagged loop region (10 s, length 2 s).
Audio.__play_at(0, 'loop', File.binread('Data/longloop.ogg'), 5, 100, 11_500)
verify(Audio.__position(0).between?(11_490, 11_800), "Start position #{Audio.__position(0)}")
sleep 1
position = Audio.__position(0)
verify(position.between?(10_200, 11_200), "Loop position #{position}")
Audio.__play_at(0, 'loop', File.binread('Data/longloop.ogg'), 5, 100, 25_000)
verify(Audio.__position(0).between?(10_990, 11_300), "Start beyond the loop #{Audio.__position(0)}")
Audio.__play_at(0, 'mp3', File.binread('Data/long.mp3'), 5, 100, 60_000)
verify(Audio.__position(0).between?(59_990, 60_400), "MP3 start position #{Audio.__position(0)}")

# A damaged file stops its own sound only.
damaged = File.binread('Data/long.ogg')
damaged[60_000, 4000] = ("\x55\xaa".b * 2000)
Audio.__play_at(0, 'damaged', damaged, 5, 100, 0)
Audio.bgs_play('Data/long.mp3', 5)
40.times { sleep 0.5; break unless bgm }
verify(Audio.__voices.any? { |voice| voice[:channel] == 1 }, 'A damaged BGM stopped the BGS')
report << ['damaged', bgm ? 'continued' : 'stopped']
Audio.__simulate_device_loss(true)
verify(Audio.__voices.empty?, 'Lost device kept streams')
Audio.__simulate_device_loss(false)
sleep 0.4
Audio.bgm_play('Data/long.ogg', 5)
sleep 0.2
verify(bgm && bgm[:samples] > 0, 'Stream did not return with the device')
File.write('stream-result.txt', report.inspect)
File.write('runtime-complete.txt', 'stream,false,false')
