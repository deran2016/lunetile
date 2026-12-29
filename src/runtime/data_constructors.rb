class RPG::AudioFile
  def initialize(name = '', volume = 100, pitch = 100)
    @name, @volume, @pitch = name, volume, pitch
  end
end

class RPG::EventCommand
  def initialize(code = 0, indent = 0, parameters = [])
    @code, @indent, @parameters = code, indent, parameters
  end
end

class RPG::MoveCommand
  def initialize(code = 0, parameters = [])
    @code, @parameters = code, parameters
  end
end

class RPG::MoveRoute
  def initialize
    @repeat, @skippable, @list = true, false, [RPG::MoveCommand.new]
  end
end

class RPG::Map
  def initialize(width, height)
    @tileset_id, @width, @height = 1, width, height
    @autoplay_bgm = @autoplay_bgs = false
    @bgm, @bgs = RPG::AudioFile.new, RPG::AudioFile.new('',80)
    @encounter_list, @encounter_step, @events = [], 30, {}
    @data = Table.new(width, height, 3)
  end
end
class RPG::MapInfo
  def initialize
    @name, @parent_id, @order, @expanded, @scroll_x, @scroll_y = '', 0, 0, false, 0, 0
  end
end
class RPG::Event
  def initialize(x, y)
    @id, @name, @x, @y, @pages = 0, '', x, y, [RPG::Event::Page.new]
  end
end
class RPG::Event::Page
  def initialize
    @condition, @graphic = Condition.new, Graphic.new
    @move_type, @move_speed, @move_frequency, @move_route = 0, 3, 3, RPG::MoveRoute.new
    @walk_anime, @step_anime, @direction_fix, @through, @always_on_top = true, false, false, false, false
    @trigger, @list = 0, [RPG::EventCommand.new]
  end
end
class RPG::Event::Page::Condition
  def initialize
    @switch1_valid = @switch2_valid = @variable_valid = @self_switch_valid = false
    @switch1_id = @switch2_id = @variable_id = 1
    @variable_value, @self_switch_ch = 0, 'A'
  end
end
class RPG::Event::Page::Graphic
  def initialize
    @tile_id, @character_name, @character_hue, @direction, @pattern, @opacity, @blend_type = 0, '', 0, 2, 0, 255, 0
  end
end
class RPG::CommonEvent
  def initialize
    @id, @name, @trigger, @switch_id, @list = 0, '', 0, 1, [RPG::EventCommand.new]
  end
end

# Defaults recorded from the original classes (tests/rgss_constructor_reference.rb); arrays, tables and strings are new for every object.
module RGSSXP
  def self.define_defaults(klass, zero: '', one: '', hundred: '', off: '', text: '', lists: '', &extra)
    values = {}
    {0 => zero, 1 => one, 100 => hundred, false => off}.each { |value, names| names.split.each { |name| values[:"@#{name}"] = value } }
    texts, arrays = [text, lists].map { |names| names.split.map { |name| :"@#{name}" } }
    klass.define_method(:initialize) do
      values.each { |name, value| instance_variable_set(name, value) }
      texts.each { |name| instance_variable_set(name, +'') }
      arrays.each { |name| instance_variable_set(name, []) }
      instance_exec(&extra) if extra
    end
  end
  define_defaults(RPG::Actor, zero: 'id character_hue battler_hue weapon_id armor1_id armor2_id armor3_id armor4_id', one: 'class_id initial_level',
                  off: 'weapon_fix armor1_fix armor2_fix armor3_fix armor4_fix', text: 'name character_name battler_name') do
    @final_level, @exp_basis, @exp_inflation = 99, 30, 30
    @parameters = Table.new(6, 100)
    (1..99).each { |level| 6.times { |kind| @parameters[kind, level] = kind < 2 ? 500 + level * 50 : 50 + level * 5 } }
  end
  define_defaults(RPG::Class, zero: 'id position', text: 'name', lists: 'weapon_set armor_set learnings') do
    @element_ranks, @state_ranks = Table.new(1), Table.new(1)
  end
  define_defaults(RPG::Class::Learning, one: 'level skill_id')
  define_defaults(RPG::Skill, zero: 'id animation1_id animation2_id common_event_id sp_cost power atk_f eva_f str_f dex_f agi_f pdef_f scope', one: 'occasion',
                  hundred: 'hit int_f mdef_f', text: 'name icon_name description', lists: 'element_set plus_state_set minus_state_set') do
    @variance, @menu_se = 15, RPG::AudioFile.new('', 80)
  end
  define_defaults(RPG::Item, zero: 'id scope occasion animation1_id animation2_id common_event_id price parameter_type parameter_points recover_hp_rate recover_hp recover_sp_rate recover_sp pdef_f mdef_f variance',
                  hundred: 'hit', text: 'name icon_name description', lists: 'element_set plus_state_set minus_state_set') do
    @consumable, @menu_se = true, RPG::AudioFile.new('', 80)
  end
  define_defaults(RPG::Weapon, zero: 'id animation1_id animation2_id price atk pdef mdef str_plus dex_plus agi_plus int_plus',
                  text: 'name icon_name description', lists: 'element_set plus_state_set minus_state_set')
  define_defaults(RPG::Armor, zero: 'id kind auto_state_id price pdef mdef eva str_plus dex_plus agi_plus int_plus',
                  text: 'name icon_name description', lists: 'guard_element_set guard_state_set')
  define_defaults(RPG::Enemy::Action, zero: 'kind basic condition_turn_a condition_switch_id', one: 'skill_id condition_turn_b condition_level', hundred: 'condition_hp') { @rating = 5 }
  define_defaults(RPG::Enemy, zero: 'id battler_hue eva animation1_id animation2_id exp gold item_id weapon_id armor_id', hundred: 'atk pdef mdef treasure_prob', text: 'name battler_name') do
    @maxhp = @maxsp = 500
    @str = @dex = @agi = @int = 50
    @element_ranks, @state_ranks = Table.new(1), Table.new(1)
    @actions = [RPG::Enemy::Action.new]
  end
  define_defaults(RPG::Troop::Member, zero: 'x y', one: 'enemy_id', off: 'hidden immortal')
  define_defaults(RPG::Troop::Page::Condition, zero: 'turn_a turn_b enemy_index', one: 'actor_id switch_id', off: 'turn_valid enemy_valid actor_valid switch_valid') { @enemy_hp = @actor_hp = 50 }
  define_defaults(RPG::Troop::Page, zero: 'span') { @condition, @list = RPG::Troop::Page::Condition.new, [RPG::EventCommand.new] }
  define_defaults(RPG::Troop, zero: 'id', text: 'name', lists: 'members') { @pages = [RPG::Troop::Page.new] }
  define_defaults(RPG::State, zero: 'id animation_id restriction eva hold_turn auto_release_prob shock_release_prob',
                  hundred: 'hit_rate maxhp_rate maxsp_rate str_rate dex_rate agi_rate int_rate atk_rate pdef_rate mdef_rate',
                  off: 'nonresistance zero_hp cant_get_exp cant_evade slip_damage', text: 'name', lists: 'guard_element_set plus_state_set minus_state_set') do
    @rating, @battle_only = 5, true
  end
  define_defaults(RPG::Animation::Frame, zero: 'cell_max') { @cell_data = Table.new(0, 0) }
  define_defaults(RPG::Animation::Timing, zero: 'frame condition flash_scope') do
    @flash_duration, @flash_color, @se = 5, Color.new(255, 255, 255, 255), RPG::AudioFile.new('', 80)
  end
  define_defaults(RPG::Animation, zero: 'id animation_hue', one: 'position frame_max', text: 'name animation_name', lists: 'timings') { @frames = [RPG::Animation::Frame.new] }
  define_defaults(RPG::Tileset, zero: 'id panorama_hue fog_hue fog_blend_type fog_sx fog_sy', text: 'name tileset_name panorama_name fog_name battleback_name') do
    @autotile_names = Array.new(7) { +'' }
    @fog_opacity, @fog_zoom = 64, 200
    @passages, @priorities, @terrain_tags = Array.new(3) { Table.new(384) }
    @priorities[0] = 5
  end
  define_defaults(RPG::System::Words, text: 'gold hp sp str dex agi int atk pdef mdef weapon armor1 armor2 armor3 armor4 attack skill guard item equip')
  define_defaults(RPG::System::TestBattler, zero: 'weapon_id armor1_id armor2_id armor3_id armor4_id', one: 'actor_id level')
  define_defaults(RPG::System, zero: 'magic_number start_x start_y battler_hue', one: 'start_map_id test_troop_id edit_map_id',
                  text: 'windowskin_name title_name gameover_name battle_transition battleback_name battler_name', lists: 'test_battlers') do
    @party_members = [1]
    @elements, @switches, @variables = Array.new(3) { [nil, +''] }
    @title_bgm, @battle_bgm, @battle_end_me, @gameover_me = Array.new(4) { RPG::AudioFile.new }
    @cursor_se, @decision_se, @cancel_se, @buzzer_se, @equip_se, @shop_se, @save_se, @load_se,
      @battle_start_se, @escape_se, @actor_collapse_se, @enemy_collapse_se = Array.new(12) { RPG::AudioFile.new('', 80) }
    @words = RPG::System::Words.new
  end
end
