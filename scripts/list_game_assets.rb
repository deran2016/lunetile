# Lists graphics, audio and movie files a project's data refers to; run by lunetile package (tools/studio).
# The packager prepends the RPG class declarations and, for XP, RGSSXP::DATA_ENCODING and src/runtime/text.rb.
# Usage: rgssxp-ruby.exe --disable-gems <combined script> DATA_DIR
# Output lines: folder<TAB>name<TAB>where, e.g. "Graphics/Pictures\tsign\tMap003.rxdata event 4 page 1 command 7".
%w[Table Color Tone Rect].each do |name|
  value_class = Class.new
  value_class.define_singleton_method(:_load) { |_bytes| value_class.allocate }
  Object.const_set(name, value_class)
end

AUDIO_COMMANDS = {132 => 'BGM', 133 => 'ME', 241 => 'BGM', 245 => 'BGS', 249 => 'ME', 250 => 'SE'}.freeze
MAP_SETTING_FOLDERS = {0 => 'Graphics/Panoramas', 1 => 'Graphics/Fogs', 2 => 'Graphics/Battlebacks'}.freeze

def add(folder, name, where)
  return unless name.is_a?(String)
  name = name.strip
  return if name.empty?
  puts [folder, name, where].map { |value| value.to_s.tr("\t\r\n", '   ') }.join("\t")
end

def audio(kind, file, where)
  add("Audio/#{kind}", file.name, where) if file.respond_to?(:name)
end

def move_command(command, where)
  case command.code
  when 41 then add('Graphics/Characters', command.parameters[0], where)
  when 44 then audio('SE', command.parameters[0], where)
  end
end

def move_route(route, where)
  return unless route.respond_to?(:list) && route.list
  route.list.each_with_index { |command, index| move_command(command, "#{where} move #{index + 1}") }
end

def commands(list, where)
  (list || []).each_with_index do |command, index|
    at = "#{where} command #{index + 1}"
    parameters = command.parameters || []
    case command.code
    when 131 then add('Graphics/Windowskins', parameters[0], at)
    when 204 then add(MAP_SETTING_FOLDERS[parameters[0]], parameters[1], at) if MAP_SETTING_FOLDERS[parameters[0]]
    when 209 then move_route(parameters[1], at)
    when 222 then add('Graphics/Transitions', parameters[0], at)
    when 231 then add('Graphics/Pictures', parameters[1], at)
    when 322
      add('Graphics/Characters', parameters[1], at)
      add('Graphics/Battlers', parameters[3], at)
    when 509 then move_command(parameters[0], at) if parameters[0].respond_to?(:code)
    else
      audio(AUDIO_COMMANDS[command.code], parameters[0], at) if AUDIO_COMMANDS[command.code]
    end
  end
end

def page(page, where)
  graphic = page.graphic
  add('Graphics/Characters', graphic.character_name, "#{where} graphic") if graphic && graphic.tile_id.to_i.zero?
  move_route(page.move_route, where)
  commands(page.list, where)
end

def each_item(value)
  (value || []).each { |item| yield item if item }
end

def scan(file, value)
  base = File.basename(file)
  case base
  when 'Actors.rxdata'
    each_item(value) do |actor|
      add('Graphics/Characters', actor.character_name, "#{base} actor #{actor.id}")
      add('Graphics/Battlers', actor.battler_name, "#{base} actor #{actor.id}")
    end
  when 'Enemies.rxdata'
    each_item(value) { |enemy| add('Graphics/Battlers', enemy.battler_name, "#{base} enemy #{enemy.id}") }
  when 'Skills.rxdata', 'Items.rxdata'
    each_item(value) do |item|
      add('Graphics/Icons', item.icon_name, "#{base} #{item.id}")
      audio('SE', item.menu_se, "#{base} #{item.id}")
    end
  when 'Weapons.rxdata', 'Armors.rxdata'
    each_item(value) { |item| add('Graphics/Icons', item.icon_name, "#{base} #{item.id}") }
  when 'Animations.rxdata'
    each_item(value) do |animation|
      add('Graphics/Animations', animation.animation_name, "#{base} #{animation.id}")
      (animation.timings || []).each { |timing| audio('SE', timing.se, "#{base} #{animation.id} frame #{timing.frame}") }
    end
  when 'Tilesets.rxdata'
    each_item(value) do |tileset|
      at = "#{base} #{tileset.id}"
      add('Graphics/Tilesets', tileset.tileset_name, at)
      (tileset.autotile_names || []).each { |name| add('Graphics/Autotiles', name, at) }
      add('Graphics/Panoramas', tileset.panorama_name, at)
      add('Graphics/Fogs', tileset.fog_name, at)
      add('Graphics/Battlebacks', tileset.battleback_name, at)
    end
  when 'Troops.rxdata'
    each_item(value) do |troop|
      (troop.pages || []).each_with_index { |troop_page, index| commands(troop_page.list, "#{base} troop #{troop.id} page #{index + 1}") }
    end
  when 'CommonEvents.rxdata'
    each_item(value) { |event| commands(event.list, "#{base} common event #{event.id}") }
  when 'System.rxdata'
    add('Graphics/Windowskins', value.windowskin_name, base)
    add('Graphics/Titles', value.title_name, base)
    add('Graphics/Gameovers', value.gameover_name, base)
    add('Graphics/Transitions', value.battle_transition, base)
    add('Graphics/Battlebacks', value.battleback_name, base)
    add('Graphics/Battlers', value.battler_name, base)
    audio('BGM', value.title_bgm, base)
    audio('BGM', value.battle_bgm, base)
    audio('ME', value.battle_end_me, base)
    audio('ME', value.gameover_me, base)
    %w[cursor decision cancel buzzer equip shop save load battle_start escape actor_collapse enemy_collapse].each do |name|
      audio('SE', value.public_send("#{name}_se"), "#{base} #{name}_se")
    end
  when /\AMap\d+\.rxdata\z/
    audio('BGM', value.bgm, "#{base} autoplay") if value.autoplay_bgm
    audio('BGS', value.bgs, "#{base} autoplay") if value.autoplay_bgs
    (value.events || {}).sort_by { |id, _| id }.each do |id, event|
      (event.pages || []).each_with_index { |event_page, index| page(event_page, "#{base} event #{id} page #{index + 1}") }
    end
  end
end

# VX Ace: other command codes, two battlebacks and titles, faces, parallaxes, vehicles and movies.
module VXA
  AUDIO = {132 => 'BGM', 133 => 'ME', 241 => 'BGM', 245 => 'BGS', 249 => 'ME', 250 => 'SE'}.freeze

  module_function

  def commands(list, where)
    (list || []).each_with_index do |command, index|
      at = "#{where} command #{index + 1}"
      parameters = command.parameters || []
      case command.code
      when 101 then add('Graphics/Faces', parameters[0], at)
      when 205 then move_route(parameters[1], at)
      when 231 then add('Graphics/Pictures', parameters[1], at)
      when 261 then add('Movies', parameters[0], at)
      when 283 then battlebacks(parameters[0], parameters[1], at)
      when 284 then add('Graphics/Parallaxes', parameters[0], at)
      when 322
        add('Graphics/Characters', parameters[1], at)
        add('Graphics/Faces', parameters[3], at)
      when 323 then add('Graphics/Characters', parameters[1], at)
      else
        audio(AUDIO[command.code], parameters[0], at) if AUDIO[command.code]
      end
    end
  end

  def battlebacks(floor, wall, where)
    add('Graphics/Battlebacks1', floor, where)
    add('Graphics/Battlebacks2', wall, where)
  end

  def scan(file, value)
    base = File.basename(file)
    case base
    when 'Actors.rvdata2'
      each_item(value) do |actor|
        add('Graphics/Characters', actor.character_name, "#{base} actor #{actor.id}")
        add('Graphics/Faces', actor.face_name, "#{base} actor #{actor.id}")
      end
    when 'Enemies.rvdata2'
      each_item(value) { |enemy| add('Graphics/Battlers', enemy.battler_name, "#{base} enemy #{enemy.id}") }
    when 'Animations.rvdata2'
      each_item(value) do |animation|
        add('Graphics/Animations', animation.animation1_name, "#{base} #{animation.id}")
        add('Graphics/Animations', animation.animation2_name, "#{base} #{animation.id}")
        (animation.timings || []).each { |timing| audio('SE', timing.se, "#{base} #{animation.id} frame #{timing.frame}") }
      end
    when 'Tilesets.rvdata2'
      each_item(value) { |tileset| (tileset.tileset_names || []).each { |name| add('Graphics/Tilesets', name, "#{base} #{tileset.id}") } }
    when 'Troops.rvdata2'
      each_item(value) do |troop|
        (troop.pages || []).each_with_index { |page, index| commands(page.list, "#{base} troop #{troop.id} page #{index + 1}") }
      end
    when 'CommonEvents.rvdata2'
      each_item(value) { |event| commands(event.list, "#{base} common event #{event.id}") }
    when 'System.rvdata2'
      add('Graphics/Titles1', value.title1_name, base)
      add('Graphics/Titles2', value.title2_name, base)
      # The battleback and battler of the editor's battle test are never shown to players.
      audio('BGM', value.title_bgm, base)
      audio('BGM', value.battle_bgm, base)
      audio('ME', value.battle_end_me, base)
      audio('ME', value.gameover_me, base)
      (value.sounds || []).each_with_index { |sound, index| audio('SE', sound, "#{base} sound #{index + 1}") }
      %w[boat ship airship].each do |name|
        next unless (vehicle = value.public_send(name))
        add('Graphics/Characters', vehicle.character_name, "#{base} #{name}")
        audio('BGM', vehicle.bgm, "#{base} #{name}")
      end
    when /\AMap\d+\.rvdata2\z/
      audio('BGM', value.bgm, "#{base} autoplay") if value.autoplay_bgm
      audio('BGS', value.bgs, "#{base} autoplay") if value.autoplay_bgs
      add('Graphics/Parallaxes', value.parallax_name, base)
      battlebacks(value.battleback1_name, value.battleback2_name, base) if value.specify_battleback
      (value.events || {}).sort_by { |id, _| id }.each do |id, event|
        (event.pages || []).each_with_index do |page, index|
          at = "#{base} event #{id} page #{index + 1}"
          graphic = page.graphic
          add('Graphics/Characters', graphic.character_name, "#{at} graphic") if graphic && graphic.tile_id.to_i.zero?
          move_route(page.move_route, at)
          commands(page.list, at)
        end
      end
    end
  end
end

files = Dir.glob(File.join(ARGV.fetch(0).tr('\\', '/'), '*.{rxdata,rvdata2}')).sort
files.each do |file|
  next if File.basename(file) =~ /\AScripts.*\.(rxdata|rvdata2)\z/i
  begin
    value = Marshal.load(File.binread(file))
    file.end_with?('.rvdata2') ? VXA.scan(file, value) : scan(file, RGSSXP.normalize_data(value, File.basename(file)))
  rescue StandardError => error
    raise error.class, "#{File.basename(file)}: #{error.message}"
  end
end
