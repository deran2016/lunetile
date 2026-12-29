# A lost graphics device is restored in place: same pixels, no error, every entry point.
def check(value, message); raise message unless value; end
VXA = RUBY_ENGINE && Graphics.respond_to?(:snap_to_bitmap)
LOG = 'rgssxp.log'
def log; File.read(LOG, encoding: 'UTF-8'); end
def losses; log.scan('Graphics device lost').size; end

Graphics.resize_screen(320, 240)
atlas = Bitmap.new(VXA ? 512 : 256, 1024)
(atlas.height / 16).times { |y| (atlas.width / 16).times { |x| atlas.fill_rect(x * 16, y * 16, 16, 16, Color.new(x * 7 % 256, y * 11 % 256, (x + y) * 13 % 256, 96 + (x + y) % 160)) } }
back = Viewport.new(5, 7, 280, 200)
back.tone = Tone.new(20, -10, 5, 40)
back.color = Color.new(200, 20, 30, 40)
tilemap = Tilemap.new(back)
if VXA
  map = Table.new(9, 7, 4)
  7.times { |y| 9.times { |x| map[x, y, 0] = [1536, 1, 256, 512][(x + y) % 4]; map[x, y, 2] = 17 } }
  tilemap.map_data = map
  tilemap.flags = Table.new(8192)
  9.times { |i| tilemap.bitmaps[i] = atlas }
else
  map = Table.new(9, 7, 3)
  7.times { |y| 9.times { |x| map[x, y, 0] = 384 + (x + y * 8) % 64 } }
  tilemap.tileset = atlas
  tilemap.map_data = map
  tilemap.priorities = Table.new(1024)
end
sprite = Sprite.new(back)
sprite.bitmap = Bitmap.new(120, 40)
sprite.bitmap.draw_text(0, 0, 120, 40, 'Device 장치')
sprite.x, sprite.y, sprite.z, sprite.angle = 60, 90, 50, 12
window = Window.new
window.windowskin = atlas
window.x, window.y, window.width, window.height, window.z = 150, 120, 128, 80, 200
window.contents = Bitmap.new(96, 48)
window.contents.fill_rect(0, 0, 96, 48, Color.new(10, 200, 90, 180))
moving = Sprite.new
moving.bitmap = Bitmap.new(16, 16)
moving.bitmap.fill_rect(0, 0, 16, 16, Color.new(250, 250, 0))
moving.z = 300

draw = -> { Graphics.__present(RGSSXP.scene_commands, -1.0, nil, 0.0) }
pixels = -> { bitmap = Graphics.__snapshot; bytes = bitmap.__pixel_bytes; bitmap.dispose; bytes }
draw.call
before = pixels.call
check(before.each_byte.uniq.size > 50, 'Scene is too plain to compare')

# Both loss points, through the ordinary update.
[1, 2].each do |point|
  Graphics.__simulate_device_loss(point)
  draw.call
  check(pixels.call == before, "Loss point #{point} changed the picture")
end
check(losses == 2, "Expected 2 losses, got #{losses}")

# A changed bitmap is not lost with the texture.
moving.bitmap.fill_rect(4, 4, 8, 8, Color.new(0, 0, 255))
Graphics.__simulate_device_loss(1)
draw.call
check(pixels.call != before && Graphics.__scene_pixel(6, 6) == [0, 0, 255, 255], 'Pending bitmap change was lost')
moving.bitmap.fill_rect(0, 0, 16, 16, Color.new(250, 250, 0))

20.times do |i|
  Graphics.__simulate_device_loss(1 + i % 2)
  Graphics.update
  Input.update
end
draw.call
check(pixels.call == before, 'Repeated losses changed the picture')

# freeze and transition: the frozen picture cannot be restored, so the new scene appears at once.
Graphics.__simulate_device_loss(1)
Graphics.freeze
Graphics.transition(4)
Graphics.freeze
Graphics.__simulate_device_loss(1)
mask = Bitmap.new(320, 240)
mask.gradient_fill_rect(mask.rect, Color.new(0, 0, 0), Color.new(255, 255, 255)) if VXA
RGSSXP.instance_variable_set(:@device_loss_mask, mask)
Graphics.__present(RGSSXP.scene_commands, 0.25, mask, 0.2)
Graphics.transition(4)
draw.call
check(pixels.call == before, 'Transition with a loss left a wrong picture')

# Screen size changes and direct readback.
Graphics.__simulate_device_loss(1)
Graphics.resize_screen(400, 300)
Graphics.update
Graphics.__simulate_device_loss(1)
Graphics.resize_screen(320, 240)
draw.call
check(pixels.call == before, 'Resizing with a loss changed the picture')
Graphics.__simulate_device_loss(1)
Graphics.__scene_pixel(0, 0)
if VXA
  draw.call
  Graphics.__simulate_device_loss(1)
  bitmap = Graphics.snap_to_bitmap
  check(bitmap.__pixel_bytes == before, 'snap_to_bitmap returned a blank picture after a loss')
end
Graphics.update

# The adapter stays missing: hardware is retried, then the software renderer continues the game.
Graphics.__simulate_no_gpu(true)
Graphics.__simulate_device_loss(2)
started = Time.now
draw.call
elapsed = Time.now - started
check(elapsed.between?(9, 15), "Software fallback took #{elapsed} s")
check(log.include?('using the slower software renderer'), 'Software renderer was not logged')
after = pixels.call
# Blending and rotated edges round differently in software; more than a trace of visible change is an error.
visible = before.each_byte.zip(after.each_byte).count { |a, b| (a - b).abs > 2 }
check(visible < before.bytesize / 100, "Software picture differs in #{visible} of #{before.bytesize} bytes")
File.write('software-difference.txt', "#{visible} of #{before.bytesize} bytes differ by more than 2")
Graphics.__simulate_no_gpu(false)
Graphics.__simulate_device_loss(1)
60.times { Graphics.update; Input.update }
draw.call
check(pixels.call == before, 'Return to hardware changed the picture')
check(log.scan('Graphics device restored').size == losses, 'A loss was not restored')
File.write('runtime-complete.txt', "device-loss #{losses},false,false")
