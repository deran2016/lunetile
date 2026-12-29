# How sprites in a viewport blend with what lies behind the viewport, and what its color and tone reach.
# Every case is one 32x32 cell; the caller reads the centre of each cell from the finished picture.
def viewport_blend_scene
  back = Sprite.new
  back.bitmap = Bitmap.new(320, 160)
  back.bitmap.fill_rect(0, 0, 320, 160, Color.new(100, 60, 20))
  keep = [back]
  index = 0
  cell = lambda do |color, tone, sprites|
    view = Viewport.new(index % 10 * 32, index / 10 * 32, 32, 32)
    view.z = 10
    view.color = Color.new(*color) if color
    view.tone = Tone.new(*tone) if tone
    keep << view
    sprites.each do |blend, opacity, rgba|
      sprite = Sprite.new(view)
      sprite.bitmap = Bitmap.new(32, 32)
      sprite.bitmap.fill_rect(0, 0, 32, 32, Color.new(*rgba))
      sprite.blend_type, sprite.opacity = blend, opacity
      sprite.z = keep.size
      keep << sprite
    end
    index += 1
  end
  gray = [80, 80, 80, 255]
  half = [80, 120, 200, 128]
  looks = [[], [[0, 255, gray]], [[0, 128, gray]], [[0, 255, half]], [[1, 255, gray]], [[1, 128, gray]], [[1, 255, half]], [[2, 255, gray]],
           [[2, 128, half]], [[0, 255, half], [1, 200, gray]]]
  looks.each { |sprites| cell.call(nil, nil, sprites) }
  looks.each { |sprites| cell.call([255, 0, 0, 100], nil, sprites) }
  looks.each { |sprites| cell.call(nil, [40, -30, 10, 0], sprites) }
  looks.each { |sprites| cell.call(nil, [0, 0, 0, 200], sprites) }
  looks.each { |sprites| cell.call([0, 200, 80, 60], [-40, 20, 10, 100], sprites) }
  [keep, index]
end
