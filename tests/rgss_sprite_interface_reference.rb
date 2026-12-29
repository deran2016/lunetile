# Methods, variables and call order of RPG::Sprite that user scripts override or read. Written for Ruby 1.8 and 4;
# runs under the original runtime (scripts/probe_original_types.py) and under Lunetile, which must give the same text.
$reference = File.open('types-reference.txt', 'w')
$reference.sync = true
def record(name, value)
  $reference.puts name + "\t" + value.inspect
end
$sheet = nil
$sounds = []
module RPG::Cache
  class << self
    def animation(name, hue)
      $sheet = Bitmap.new(960, 384) if $sheet.nil? || $sheet.disposed?
      $sheet
    end
  end
end
module Audio
  class << self
    def se_play(*values)
      $sounds << values
    end
  end
end
def timing(frame, condition, scope, name)
  value = RPG::Animation::Timing.new
  value.frame, value.condition, value.flash_scope, value.flash_duration = frame, condition, scope, 4
  value.flash_color = Color.new(255, 0, 0, 200)
  value.se = RPG::AudioFile.new(name, 70, 90)
  value
end
def animation(position)
  value = RPG::Animation.new
  value.animation_name, value.position, value.frame_max = 'A', position, 3
  value.frames = [0, 1, 2].map do |index|
    frame = RPG::Animation::Frame.new
    frame.cell_max = 2
    frame.cell_data = Table.new(2, 8)
    2.times { |i| [index * 6 + i, 10 + i, 20 + index, 50 + i, 30, i, 200, i].each_with_index { |item, k| frame.cell_data[i, k] = item } }
    frame.cell_data[1, 0] = -1 if index == 1
    frame
  end
  value.timings = [timing(0, 0, 0, 'start'), timing(1, 0, 1, 'target'), timing(1, 2, 0, 'miss'), timing(2, 1, 3, 'hide'), timing(2, 1, 2, '')]
  value
end
def plain(value)
  case value
  when nil, true, false, Integer, String then value
  when Float then value.round
  when Array then value.size > 8 ? "#{value.size} #{value[0].class}" : value.map { |item| plain(item) }
  else value.class.to_s
  end
end
def variables(sprite)
  sprite.instance_variables.map { |name| name.to_s }.select { |name| name[0, 2] == '@_' && name[0, 3] != '@__' }.sort.map { |name| [name, plain(sprite.instance_variable_get(name))] }
end
def cells(sprite, name)
  list = sprite.instance_variable_get(name)
  list && list[0, 2].map { |cell| [cell.visible, cell.x, cell.y, cell.z, cell.ox, cell.oy, (cell.zoom_x * 100).round, cell.angle.round, cell.mirror, cell.opacity, cell.blend_type, cell.src_rect.x, cell.src_rect.y, cell.src_rect.width, cell.src_rect.height] }
end
def frame(sprite)
  Graphics.update
  sprite.update
end
begin
  names = RPG::Sprite.instance_methods(false).map { |name| name.to_s }.sort
  record('methods', names.map { |name| [name, RPG::Sprite.instance_method(name).arity] })
  record('class_variables', RPG::Sprite.class_variables.map { |name| name.to_s }.sort)
  sprite = RPG::Sprite.new
  sprite.bitmap = Bitmap.new(64, 80)
  sprite.x, sprite.y, sprite.ox, sprite.oy = 100, 200, 32, 80
  record('new', variables(sprite))
  %w[whiten appear escape collapse whiten collapse appear].each { |name| sprite.send(name); 3.times { frame(sprite) }; record(name, [variables(sprite), sprite.opacity, sprite.color.alpha.round]) }
  50.times { frame(sprite) }
  record('blink?', [sprite.blink?, sprite.blink_on, sprite.blink?, sprite.blink_on.nil?].values_at(0, 2))
  5.times { frame(sprite) }
  record('blink', [variables(sprite), sprite.color.alpha.round])
  sprite.blink_off
  sprite.damage('Miss', false)
  record('damage', variables(sprite))
  sprite.dispose_damage
  record('dispose_damage', variables(sprite))
  # Animations advance on even frame counts only.
  Graphics.frame_count = 0
  [0, 1, 2, 3].each do |position|
    [true, false].each do |hit|
      sprite.opacity = hit ? 255 : 101
      sprite.animation(animation(position), hit)
      states = [[variables(sprite), cells(sprite, '@_animation_sprites')]]
      8.times { frame(sprite); states << [sprite.effect?, sprite.instance_variable_get('@_animation_duration'), cells(sprite, '@_animation_sprites')] }
      record("animation #{position} #{hit}", states)
    end
  end
  record('sounds', $sounds)
  $sounds.clear
  sprite.opacity = 255
  loop_data = animation(1)
  sprite.loop_animation(loop_data)
  states = [[variables(sprite), cells(sprite, '@_loop_animation_sprites')]]
  8.times { frame(sprite); states << [sprite.effect?, sprite.instance_variable_get('@_loop_animation_index'), cells(sprite, '@_loop_animation_sprites')] }
  record('loop', states)
  first = sprite.instance_variable_get('@_loop_animation_sprites')[0]
  sprite.loop_animation(loop_data)
  record('loop again', sprite.instance_variable_get('@_loop_animation_sprites')[0].equal?(first))
  sprite.animation(animation(1), true)
  sprite.x, sprite.y = 90, 230
  record('moved', [cells(sprite, '@_animation_sprites'), cells(sprite, '@_loop_animation_sprites')])
  sprite.loop_animation(nil)
  record('loop off', variables(sprite))
  sprite.animation(nil, true)
  record('animation off', [variables(sprite), sprite.effect?])
  sprite.dispose
  # A screen animation shown by several sprites in one frame has cells only once.
  whole = animation(3)
  sprites = [RPG::Sprite.new, RPG::Sprite.new]
  sprites.each { |item| item.animation(whole, true) }
  record('screen animation', sprites.map { |item| plain(item.instance_variable_get('@_animation_sprites')) })
  6.times { sprites.each { |item| item.update }; Graphics.update }
  record('screen animation end', [sprites.map { |item| item.effect? }, $sheet.disposed?])
  sprites.each { |item| item.dispose }
  viewport = Viewport.new(10, 20, 300, 200)
  sprite = RPG::Sprite.new(viewport)
  sprite.animation(animation(3), true)
  record('viewport', cells(sprite, '@_animation_sprites'))
  sprite.dispose
  $calls = []
  class SpriteSpy < RPG::Sprite
    (RPG::Sprite.instance_methods(false).map { |name| name.to_s } + ['flash']).each do |name|
      next if name == 'blink?' || name == 'effect?'
      class_eval "def #{name}(*values)\n$calls << ['#{name}', values.map { |value| plain(value) }]\nsuper\nend"
    end
  end
  Graphics.frame_count = 0
  spy = SpriteSpy.new
  spy.animation(animation(1), true)
  8.times { frame(spy) }
  spy.loop_animation(animation(1))
  4.times { frame(spy) }
  spy.damage(3, true)
  frame(spy)
  spy.whiten
  spy.dispose
  record('calls', $calls)
rescue Exception => error
  record('error', [error.class.to_s, error.message, error.backtrace[0, 3]])
end
$reference.close
