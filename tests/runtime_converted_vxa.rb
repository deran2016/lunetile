# User script of a converted VX Ace project (tests/converted_game.py): replaces the title screen with checks.
class Object
  def fixture_sum(a, b)
    a + b
  end
end
class Window_Help
  alias fixture_initialize initialize
  def initialize(line_number = 2)
    fixture_initialize(line_number)
    @fixture = true
  end
end
class Scene_Title
  def main
    $fixture_runs = ($fixture_runs || 0) + 1
    raise RGSSReset if $fixture_runs == 1
    check = proc { |value, text| raise "Converted game: #{text}" unless value }
    DataManager.create_game_objects
    page = load_data('Data/Map001.rvdata2').events[7].pages[0]
    interpreter = Game_Interpreter.new
    interpreter.setup(page.list)
    20.times { interpreter.update }
    check.call(!interpreter.running?, 'event finished')
    check.call([1, 2, 3, 5].map { |id| $game_variables[id] } == [4, 11, 1, 42], 'event scripts, script condition and script operand')
    $game_player.force_move_route(page.move_route)
    $game_player.update_routine_move
    check.call($game_variables[4] == 40, 'move route script')
    help = Window_Help.new
    help.set_text('Lunetile')
    Graphics.transition(0)
    5.times { Graphics.update }
    check.call(help.width == Graphics.width, 'window under a user wrapper')
    help.dispose
    check.call(DataManager.save_game(0), 'save')
    $game_variables[1] = 0
    _, contents = LunetileVXA.read(0)
    DataManager.extract_save_contents(contents)
    check.call($game_variables[1] == 4, 'load')
    File.open('runtime-complete.txt', 'w') { |file| file.write("converted #{Graphics.width}x#{Graphics.height}") }
    SceneManager.exit
  end
end
