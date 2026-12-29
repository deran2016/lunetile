# User script of a converted XP project (tests/converted_game.py): replaces the title screen with checks.
class Reset < Exception; end unless defined?(Reset)
class Object
  def fixture_sum(a, b)
    a + b
  end
end
class Window_Help
  alias fixture_initialize initialize
  def initialize
    fixture_initialize
    @fixture = true
  end
end
class Scene_Title
  def main
    $fixture_runs = ($fixture_runs || 0) + 1
    raise Reset if $fixture_runs == 1
    check = proc { |value, text| raise "Converted game: #{text}" unless value }
    $data_actors = load_data('Data/Actors.rxdata')
    $data_classes = load_data('Data/Classes.rxdata')
    $data_system = load_data('Data/System.rxdata')
    $data_common_events = load_data('Data/CommonEvents.rxdata')
    $data_tilesets = load_data('Data/Tilesets.rxdata')
    $game_temp = Game_Temp.new
    $game_system = Game_System.new
    $game_switches = Game_Switches.new
    $game_variables = Game_Variables.new
    $game_self_switches = Game_SelfSwitches.new
    $game_screen = Game_Screen.new
    $game_actors = Game_Actors.new
    $game_party = Game_Party.new
    $game_troop = Game_Troop.new
    $game_map = Game_Map.new
    $game_player = Game_Player.new
    page = load_data('Data/Map001.rxdata').events[7].pages[0]
    interpreter = Interpreter.new
    interpreter.setup(page.list, 0)
    20.times { interpreter.update }
    check.call(!interpreter.running?, 'event finished')
    check.call([1, 2, 3].map { |id| $game_variables[id] } == [4, 11, 1], 'event scripts and script condition')
    $game_player.force_move_route(page.move_route)
    check.call($game_variables[4] == 40, 'move route script')
    help = Window_Help.new
    help.set_text('Lunetile')
    Graphics.transition(0)
    5.times { Graphics.update }
    picture = Graphics.snap_to_bitmap rescue nil
    picture.dispose if picture
    check.call(help.width == Graphics.width, 'wide help window under a user wrapper')
    help.dispose
    File.open('fixture.rxdata', 'wb') { |file| Scene_Save.new.write_save_data(file) }
    $game_variables[1] = 0
    File.open('fixture.rxdata', 'rb') { |file| Scene_Load.new.read_save_data(file) }
    check.call($game_variables[1] == 4, 'save and load')
    File.open('runtime-complete.txt', 'w') { |file| file.write("converted #{Graphics.width}x#{Graphics.height}") }
    $scene = nil
  end
end
