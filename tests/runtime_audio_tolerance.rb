def verify(condition, message)
  raise message unless condition
end
def chunk(id, data, pad = true)
  id + [data.bytesize].pack('V') + data + (pad && data.bytesize.odd? ? "\0" : '')
end
def wave(name, *chunks, size: nil)
  body = 'WAVE'.b + chunks.join.b
  File.binwrite(name, 'RIFF'.b + [size || body.bytesize].pack('V') + body)
end
def format(tag, bits)
  chunk('fmt ', [tag, 1, 22050, 22050 * bits / 8, bits / 8, bits].pack('vvVVvv'))
end
tone = Array.new(22050) { |i| 128 + (Math.sin(i * 0.1) * 20).round }.pack('C*')
wave('size-zero.wav', format(1, 8), chunk('data', tone), size: 0)
wave('size-large.wav', format(1, 8), chunk('data', tone), size: 0x7fffffff)
wave('no-padding.wav', format(1, 8), chunk('data', tone + "\x80".b, false))
wave('data-truncated.wav', format(1, 8), 'data' + [tone.bytesize * 2].pack('V') + tone)
wave('trailing-bytes.wav', format(1, 8), chunk('data', tone), 'xyz')
wave('partial-frame.wav', format(1, 16), chunk('data', tone + "\x80".b))
wave('mu-law.wav', format(7, 8), chunk('data', tone))
wave('no-data.wav', format(1, 8))
wave('no-format.wav', chunk('data', tone))

# Without an output device every call succeeds silently.
Audio.__simulate_device_loss(true)
%i[bgm bgs me se].each { |kind| Audio.public_send("#{kind}_play", 'size-zero.wav', 10) }
verify(Audio.__voices.empty?, 'Voices exist without a device')
Audio.bgm_fade(10)
Audio.bgm_stop
Audio.se_stop
log = File.read('rgssxp.log', encoding: 'UTF-8')
verify(log.scan('continuing without sound').size == 1, 'Missing device was not logged exactly once')
Audio.__simulate_device_loss(false)
sleep 0.4
Audio.bgm_play('size-zero.wav', 10)
device = !Audio.__voices.empty?
if device
  verify(File.read('rgssxp.log', encoding: 'UTF-8').include?('Audio output restored'), 'Recovery was not logged')
  # Losing the device while playing also only silences the game.
  Audio.__simulate_device_loss(true)
  sleep 0.1
  verify(Audio.__voices.empty?, 'Lost device kept voices')
  Audio.__simulate_device_loss(false)
  sleep 0.4
end
%w[size-zero size-large no-padding data-truncated trailing-bytes partial-frame mu-law].each do |name|
  Audio.se_play("#{name}.wav", 5)
  next unless device
  voice = Audio.__voices.last
  verify(voice && voice[:channel] == 3, "#{name} did not play")
  verify(voice[:decoder] == (name == 'mu-law' ? 'media-foundation' : 'wav'), "#{name} used #{voice[:decoder]}")
  Audio.se_stop
end
%w[no-data no-format].each do |name|
  begin
    Audio.se_play("#{name}.wav", 5)
    raise "Unusable WAVE accepted: #{name}"
  rescue RGSSError
  end
end
70.times { Audio.se_play('size-zero.wav', 1) }
verify(Audio.__voices.count { |voice| voice[:channel] == 3 } <= 64, 'SE limit exceeded')
Audio.se_stop
File.write('audio-tolerance.txt', device ? 'device' : 'no device')
File.write('runtime-complete.txt', 'audio-tolerance,false,false')
