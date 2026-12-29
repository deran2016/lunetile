# Tilemap#flash_data of VX Ace: colour, brightness cycle, wrapping and depth. Runs under the original runtime
# and under Lunetile, which must give the same text (tests/runtime_vxa_flash_expected.txt).
def flash_reference
  out = File.open('types-reference.txt', 'wb')
  pixel = lambda { |bitmap, x, y| color = bitmap.get_pixel(x, y); [color.red.to_i, color.green.to_i, color.blue.to_i] }
  shot = lambda do |points|
    Graphics.update
    bitmap = Graphics.snap_to_bitmap
    result = points.map { |x, y| pixel.call(bitmap, x, y) }
    bitmap.dispose
    result
  end
  record = lambda { |name, value| out.write("#{name}\t#{value.inspect}\n") }
  back = Sprite.new
  back.bitmap = Bitmap.new(544, 416)
  back.z = -100
  back.bitmap.fill_rect(0, 0, 544, 416, Color.new(100, 60, 20))
  sheet = Bitmap.new(512, 512)
  sheet.fill_rect(0, 0, 512, 512, Color.new(40, 80, 120))
  view = Viewport.new(0, 0, 544, 416)
  map = Tilemap.new(view)
  map.bitmaps[5] = sheet
  data = Table.new(20, 13, 4)
  20.times { |x| data[x, 2, 0] = 1; data[x, 3, 2] = 2; data[x, 4, 3] = 15 }
  flags = Table.new(8192)
  flags[2] = 0x10
  map.map_data, map.flags = data, flags
  colors = [0xF00, 0x0F0, 0x00F, 0xFFF, 0x888, 0x123, 0x1F00, 0x8000, 0xF0F, 0xF0F]
  flash = Table.new(20, 13)
  colors.each_with_index { |color, x| [1, 2, 3, 4].each { |y| flash[x, y] = color } }
  map.flash_data = flash
  Graphics.transition(0)
  grid = (0...colors.size).to_a.product([1, 2, 3, 4]).map { |x, y| [x * 32 + 31, y * 32 + 16] }
  record.call('before update', shot.call(grid))
  cycle = (0...40).map { map.update; shot.call([[4 * 32 + 5, 48]])[0][0] }
  record.call('cycle', cycle)
  record.call('no update', (0...3).map { shot.call([[4 * 32 + 5, 48]])[0][0] })
  10.times { map.update }
  record.call('bright', shot.call(grid))
  record.call('edges', shot.call([[0, 32], [0, 31], [0, 159], [0, 160], [319, 40], [320, 40], [287, 40], [288, 40]]))
  over = Sprite.new(view)
  over.bitmap = Bitmap.new(544, 160)
  over.bitmap.fill_rect(0, 0, 544, 160, Color.new(0, 0, 0))
  [-1, 0, 1, 199, 200, 201].each { |z| over.z = z; record.call("sprite z #{z}", shot.call([[5, 48], [5, 80], [5, 112], [5, 144]])) }
  over.dispose
  small = Table.new(3, 2)
  small[0, 1], small[1, 1], small[2, 1] = 0x800, 0x080, 0x008
  map.flash_data = small
  row = (0...17).map { |x| [x * 32 + 5, 45] }
  [[0, 0], [32, 0], [640, 0], [-32, 0], [-70, 0], [0, 32], [0, -32], [1280, 416]].each do |ox, oy|
    map.ox, map.oy = ox, oy
    record.call("scroll #{ox} #{oy}", shot.call(row))
  end
  map.ox = map.oy = 0
  view.ox = 32
  record.call('viewport scroll', shot.call(row))
  view.ox = 0
  deep = Table.new(20, 13, 2)
  deep[1, 1, 0], deep[2, 1, 1] = 0xF00, 0xF00
  map.flash_data = deep
  record.call('three dimensions', shot.call(row))
  deep[1, 1, 0] = 0x0F0
  record.call('changed cell', shot.call(row))
  map.visible = false
  record.call('hidden', shot.call(row))
  map.visible = true
  map.flash_data = nil
  record.call('none', shot.call(row))
  map.dispose
  back.dispose
ensure
  out.close if out
end
