# Adds event 7 with Ruby code to Map001 of a copied XP or VX Ace project; runs after the converter's data-class declarations.
# Usage: declarations + this file, ARGV = Data folder [, first Script line]
unless Object.const_defined?(:Table)
  %w[Table Color Tone Rect].each { |name| Object.const_set(name, Class.new { def self._load(raw); value = allocate; value.instance_variable_set(:@raw, raw); value; end; def _dump(_); @raw; end }) }
end
FOLDER, FIRST = ARGV
VXA = File.file?("#{FOLDER}/Map001.rvdata2")
MAP = "#{FOLDER}/Map001.#{VXA ? 'rvdata2' : 'rxdata'}"
def command(code, parameters, indent = 0)
  value = RPG::EventCommand.new
  value.code, value.parameters, value.indent = code, parameters, indent
  value
end
def move(code, parameters = [])
  value = RPG::MoveCommand.new
  value.code, value.parameters = code, parameters
  value
end
route = RPG::MoveRoute.new
route.list = [move(45, [VXA ? '$game_variables[4] = @x + 40' : '$game_variables[4] = fixture_sum (@x, 40)']), move(0)]
route.repeat, route.skippable = false, false
page = RPG::Event::Page.new
page.move_route = route
page.list = [
  command(355, [FIRST || '$game_variables[1] = [3, 4].max']),
  command(655, [VXA ? '$game_variables[2] = fixture_sum(5, 6)' : '$game_variables[2] = fixture_sum (5, 6)']),
  command(111, [12, VXA ? 'fixture_sum(1, 2) == 3' : 'fixture_sum (1, 2) == 3']),
  command(355, ['$game_variables[3] = 1'], 1),
  command(0, [], 1),
  command(412, [])
]
page.list << command(122, [5, 5, 0, 4, '6 * 7']) if VXA
page.list << command(0, [])
map = Marshal.load(File.binread(MAP))
event = RPG::Event.new
event.id, event.name, event.x, event.y, event.pages = 7, 'Ruby', 0, 0, [page]
map.events[7] = event
File.binwrite(MAP, Marshal.dump(map))
