def verify(condition, message)
  raise message unless condition
end
# Dialogs only log while LUNETILE_TEST_BACKGROUND is set; the text was read from the original message boxes.
if defined?(RGSS_VERSION)
  msgbox('one', 2, nil, [3, 'x'])
  msgbox_p('one', nil, [3, 'x'])
else
  verify(print('one', 2, nil, [3, 'x']).nil?, 'print returned a value')
  p('one', nil, [3, 'x'])
end
log = File.read('rgssxp.log', encoding: 'UTF-8')
verify(log.include?("Dialog: one2nil3x\n"), 'print text differs from the original message box')
verify(log.include?("Dialog: \"one\"\nnil\n[3, \"x\"]\n"), 'p text differs from the original message box')
%w[Lunetile Windows].each { |word| verify(log.include?(word), "Startup log lacks #{word}") }
Graphics.update
verify(File.read('rgssxp.log', encoding: 'UTF-8').include?('GPU: '), 'Startup log lacks the GPU')

# A failed save keeps the previous file, leaves no partial file and still writes over a file the script left open.
save_data([1, 2], 'state.rxdata')
begin
  save_data(proc {}, 'state.rxdata')
  raise 'Unserializable data accepted'
rescue TypeError
end
verify(load_data('state.rxdata') == [1, 2], 'Failed save damaged the previous file')
open_file = File.open('state.rxdata', 'rb')
save_data([3], 'state.rxdata')
open_file.close
verify(load_data('state.rxdata') == [3], 'Save over an open file failed')
verify(Dir.glob('state.rxdata*') == ['state.rxdata'], 'Temporary save file left behind')

begin
  raise ArgumentError, 'bad value'
rescue ArgumentError => error
  text = RGSSXP.error_text(error)
end
verify(text =~ /\AScript 'Runtime smoke' line \d+: ArgumentError occurred\.\n\nbad value/, "Error text: #{text}")

unless defined?(RGSS_VERSION)
  # A window inside a viewport moves with it and is clipped to it.
  viewport = Viewport.new(100, 80, 40, 40)
  window = Window.new(viewport)
  window.width = window.height = 96
  window.contents = Bitmap.new(64, 64)
  window.contents.fill_rect(0, 0, 64, 64, Color.new(200, 40, 10))
  Graphics.update
  verify(Graphics.__scene_pixel(120, 100) == [200, 40, 10, 255], "Viewport window origin: #{Graphics.__scene_pixel(120, 100)}")
  verify(Graphics.__scene_pixel(150, 100) == [0, 0, 0, 255], 'Viewport did not clip the window')
  viewport.ox = 10
  Graphics.update
  verify(Graphics.__scene_pixel(107, 100) == [200, 40, 10, 255], 'Viewport scrolling ignored')
end
File.write('runtime-complete.txt', 'compat,false,false')
