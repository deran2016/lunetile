module RPG::Cache
  @cache = {}
  def self.load_bitmap(folder, filename, hue = 0)
    key = [folder, filename, hue]
    cached = @cache[key]
    return cached if cached && !cached.disposed?
    bitmap = filename.empty? ? Bitmap.new(32, 32) : Bitmap.new(folder + filename)
    bitmap.hue_change(hue) if hue != 0
    @cache[key] = bitmap
  end
  {animation: 'Animations', autotile: 'Autotiles', battleback: 'Battlebacks', battler: 'Battlers',
   character: 'Characters', fog: 'Fogs', gameover: 'Gameovers', icon: 'Icons', panorama: 'Panoramas',
   picture: 'Pictures', tileset: 'Tilesets', title: 'Titles', transition: 'Transitions', windowskin: 'Windowskins'}.each do |method, folder|
    define_singleton_method(method) { |filename, hue = 0| load_bitmap("Graphics/#{folder}/", filename, hue) }
  end
  def self.tile(filename, tile_id, hue)
    key = [:tile, filename, tile_id, hue]
    return @cache[key] if @cache[key] && !@cache[key].disposed?
    bitmap = Bitmap.new(32, 32)
    bitmap.blt(0, 0, tileset(filename), Rect.new((tile_id - 384) % 8 * 32, (tile_id - 384) / 8 * 32, 32, 32))
    bitmap.hue_change(hue) if hue != 0
    @cache[key] = bitmap
  end
  def self.clear
    @cache.clear
    GC.start
    nil
  end
end

# User scripts override these methods and read these variables, so names, arguments and call order match
# the original class (tests/rgss_sprite_interface_reference.rb).
class RPG::Sprite < ::Sprite
  # Animations started since the last update: a full-screen one is drawn by the first sprite only.
  @@_animations = []
  # Sheet => how many animations use it. Sheets stay in RPG::Cache when the count returns to zero.
  @@_reference_count = {}
  CELLS = 16
  def initialize(viewport = nil)
    super(viewport)
    @_whiten_duration = @_appear_duration = @_escape_duration = @_collapse_duration = 0
    @_damage_duration = @_animation_duration = 0
    @_blink = false
  end
  def whiten
    self.blend_type, self.opacity = 0, 255
    self.color.set(255, 255, 255, 128)
    start_effect(whiten: 16)
  end
  def appear
    self.blend_type, self.opacity = 0, 0
    self.color.set(0, 0, 0, 0)
    start_effect(appear: 16)
  end
  def escape
    self.blend_type, self.opacity = 0, 255
    self.color.set(0, 0, 0, 0)
    start_effect(escape: 32)
  end
  def collapse
    self.blend_type, self.opacity = 1, 255
    self.color.set(255, 64, 64, 255)
    start_effect(collapse: 48)
  end
  def start_effect(whiten: 0, appear: 0, escape: 0, collapse: 0)
    @_whiten_duration, @_appear_duration, @_escape_duration, @_collapse_duration = whiten, appear, escape, collapse
  end
  private :start_effect
  def blink_on
    return if @_blink
    @_blink = true
    @_blink_count = 0
  end
  def blink_off
    return unless @_blink
    @_blink = false
    self.color.set(0, 0, 0, 0)
  end
  def blink?
    @_blink
  end
  def effect?
    @_whiten_duration > 0 || @_appear_duration > 0 || @_escape_duration > 0 || @_collapse_duration > 0 ||
      @_damage_duration > 0 || @_animation_duration > 0
  end
  def damage(value, critical)
    dispose_damage
    text = value.is_a?(Numeric) ? value.abs.to_s : value.to_s
    bitmap = Bitmap.new(160, 48)
    bitmap.font.name, bitmap.font.size, bitmap.font.bold = 'Arial Black', 32, false
    bitmap.font.color = Color.new(0, 0, 0)
    [[-1,0],[1,0],[0,-1],[0,1]].each { |x,y| bitmap.draw_text(x, y + 12, 160, 36, text, 1) }
    bitmap.font.color = value.is_a?(Numeric) && value < 0 ? Color.new(176,255,144) : Color.new(255,255,255)
    bitmap.draw_text(0, 12, 160, 36, text, 1)
    if critical
      bitmap.font.size = 20
      bitmap.font.color = Color.new(0, 0, 0)
      [[-1,0],[1,0],[0,-1],[0,1]].each { |x,y| bitmap.draw_text(x, y, 160, 20, 'CRITICAL', 1) }
      bitmap.font.color = Color.new(255,255,255)
      bitmap.draw_text(0, 0, 160, 20, 'CRITICAL', 1)
    end
    @_damage_sprite = ::Sprite.new(viewport)
    @_damage_sprite.bitmap = bitmap
    @_damage_sprite.ox, @_damage_sprite.oy = 80, 20
    @_damage_sprite.x, @_damage_sprite.y, @_damage_sprite.z = x, y - oy / 2, 3000
    @_damage_duration = 40
  end
  def dispose_damage
    return unless @_damage_sprite
    @_damage_sprite.bitmap.dispose
    @_damage_sprite.dispose
    @_damage_sprite = nil
    @_damage_duration = 0
  end
  def animation(data, hit)
    dispose_animation
    @_animation = data
    return unless data
    @_animation_hit = hit
    @_animation_duration = data.frame_max
    shown = data.position == 3 && @@_animations.include?(data)
    @_animation_sprites = animation_cells(data, shown ? 0 : CELLS)
    @@_animations << data unless @@_animations.include?(data)
    update_animation
  end
  def loop_animation(data)
    return if data.equal?(@_loop_animation)
    dispose_loop_animation
    @_loop_animation = data
    return unless data
    @_loop_animation_index = 0
    @_loop_animation_sprites = animation_cells(data, CELLS)
    update_loop_animation
  end
  def animation_cells(data, count)
    sheet = RPG::Cache.animation(data.animation_name, data.animation_hue)
    @@_reference_count.delete_if { |bitmap, _| bitmap.disposed? }
    @@_reference_count[sheet] = @@_reference_count.fetch(sheet, 0) + 1
    Array.new(count) do
      cell = ::Sprite.new(viewport)
      cell.bitmap = sheet
      cell.visible = false
      cell
    end
  end
  def dispose_cells(cells)
    sheet = cells[0] && !cells[0].disposed? && cells[0].bitmap
    @@_reference_count[sheet] -= 1 if sheet && @@_reference_count[sheet]
    cells.each(&:dispose)
  end
  private :animation_cells, :dispose_cells
  def dispose_animation
    return unless @_animation_sprites
    dispose_cells(@_animation_sprites)
    @_animation = @_animation_sprites = nil
  end
  def dispose_loop_animation
    return unless @_loop_animation_sprites
    dispose_cells(@_loop_animation_sprites)
    @_loop_animation = @_loop_animation_sprites = nil
  end
  def update_animation
    return dispose_animation if @_animation_duration <= 0
    show_animation_frame(@_animation, @_animation.frame_max - @_animation_duration, @_animation_sprites, @_animation_hit)
  end
  def update_loop_animation
    show_animation_frame(@_loop_animation, @_loop_animation_index, @_loop_animation_sprites, true)
  end
  def show_animation_frame(data, index, cells, hit)
    animation_set_sprites(cells, data.frames[index].cell_data, data.position)
    data.timings.each { |timing| animation_process_timing(timing, hit) if timing.frame == index }
  end
  private :show_animation_frame
  def animation_set_sprites(sprites, cell_data, position)
    sprites.each_with_index do |cell, i|
      next unless cell
      pattern = cell_data[i,0]
      cell.visible = !!pattern && pattern >= 0
      next unless cell.visible
      cell.src_rect.set(pattern % 5 * 192, pattern / 5 * 192, 192, 192)
      if position == 3
        cx, cy = viewport ? [viewport.rect.width / 2, ([Graphics.width, Graphics.height] == [640, 480] ? viewport.rect.height - 160 : viewport.rect.height / 2)] : [Graphics.width / 2, Graphics.height / 2]
      else
        cx, cy = x - ox + src_rect.width / 2, y - oy + src_rect.height / 2
        cy -= src_rect.height / 4 if position == 0
        cy += src_rect.height / 4 if position == 2
      end
      cell.x, cell.y, cell.z = cx + cell_data[i,1], cy + cell_data[i,2], 2000
      cell.ox = cell.oy = 96
      cell.zoom_x = cell.zoom_y = cell_data[i,3] / 100.0
      cell.angle, cell.mirror = cell_data[i,4], cell_data[i,5] == 1
      cell.opacity, cell.blend_type = cell_data[i,6] * opacity / 255, cell_data[i,7]
    end
  end
  def animation_process_timing(timing, hit)
    return unless timing.condition == 0 || (timing.condition == 1 && hit) || (timing.condition == 2 && !hit)
    Audio.se_play('Audio/SE/' + timing.se.name, timing.se.volume, timing.se.pitch) unless timing.se.name.empty?
    case timing.flash_scope
    when 1 then flash(timing.flash_color, timing.flash_duration * 2)
    when 2 then viewport.flash(timing.flash_color, timing.flash_duration * 2) if viewport
    when 3 then flash(nil, timing.flash_duration * 2)
    end
  end
  # Cells follow the sprite between animation frames.
  def x=(value)
    if @_animation_sprites || @_loop_animation_sprites
      delta = value - x
      move_cells { |cell| cell.x += delta } if delta != 0
    end
    super
  end
  def y=(value)
    if @_animation_sprites || @_loop_animation_sprites
      delta = value - y
      move_cells { |cell| cell.y += delta } if delta != 0
    end
    super
  end
  def move_cells(&block)
    @_animation_sprites&.each(&block)
    @_loop_animation_sprites&.each(&block)
  end
  private :move_cells
  def update
    super
    return unless RGSSXP::Timing.legacy_tick?
    if @_whiten_duration > 0
      @_whiten_duration -= 1
      self.color.alpha = 128 - (16 - @_whiten_duration) * 10
    end
    if @_appear_duration > 0
      @_appear_duration -= 1
      self.opacity = 256 - @_appear_duration * 16
    end
    if @_escape_duration > 0
      @_escape_duration -= 1
      self.opacity = 256 - (32 - @_escape_duration) * 10
    end
    if @_collapse_duration > 0
      @_collapse_duration -= 1
      self.opacity = 256 - (48 - @_collapse_duration) * 6
    end
    if @_damage_duration > 0
      left = @_damage_duration -= 1
      @_damage_sprite.y += left >= 38 ? -4 : left >= 36 ? -2 : left >= 34 ? 2 : left >= 28 ? 4 : 0
      @_damage_sprite.opacity = 256 - (12 - left) * 32
      dispose_damage if left == 0
    end
    if (Graphics.frame_count / RGSSXP::Timing.scale).even?
      if @_animation
        @_animation_duration -= 1
        update_animation
      end
      if @_loop_animation
        update_loop_animation
        # A user script may have ended the loop above.
        @_loop_animation_index = (@_loop_animation_index + 1) % @_loop_animation.frame_max if @_loop_animation
      end
    end
    if @_blink
      @_blink_count = (@_blink_count + 1) % 32
      self.color.set(255, 255, 255, (16 - @_blink_count).abs * 6)
    end
    @@_animations.clear
  end
  def dispose
    dispose_damage
    dispose_animation
    dispose_loop_animation
    super
  end
end
