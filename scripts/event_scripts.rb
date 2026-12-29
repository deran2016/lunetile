# Finds the Ruby code inside event commands of a loaded project. Shared by the data checks of both engines; nothing is evaluated.
EVENT_SCRIPTS = []

# 'Map003.rxdata.@events[4].@pages[0].@list[6]' => 'Map003.rxdata event 4 page 1 command 7'
def event_place(location)
  location.sub(/\A(CommonEvents\.r[xv]data2?)\[(\d+)\]/) { "#{$1} common event #{$2}" }
          .sub(/\A(Troops\.r[xv]data2?)\[(\d+)\]/) { "#{$1} troop #{$2}" }
          .sub(/\.@events\[(\d+)\]/) { " event #{$1}" }
          .sub(/\.@pages\[(\d+)\]/) { " page #{$1.to_i + 1}" }
          .sub('.@move_route', ' move route')
          .sub(/\.@parameters\[\d+\]\.@list\[(\d+)\]/) { " move #{$1.to_i + 1}" }
          .sub(/\.@list\[(\d+)\]/) { " command #{$1.to_i + 1}" }
end

# list and index are the command list around the value, if it is part of one.
def find_event_script(value, location, list, index)
  if value.is_a?(RPG::EventCommand)
    case value.code
    when 355
      kind = 'Script'
      # Command 655 only continues the Script command above it.
      code = lambda do
        following = list ? list.drop(index + 1).take_while { |item| item.is_a?(RPG::EventCommand) && item.code == 655 } : []
        [value, *following].map { |item| "#{item.parameters[0]}\n" }.join
      end
    when 111
      return unless value.parameters[0] == 12
      kind, code = 'Conditional Branch: Script', -> { value.parameters[1].to_s }
    when 122
      return unless defined?(RPG::BaseItem::Feature) && value.parameters[3] == 4
      kind, code = 'Control Variables: Script', -> { value.parameters[4].to_s }
    end
  elsif value.is_a?(RPG::MoveCommand) && value.code == 45
    kind, code = 'Move Route: Script', -> { value.parameters[0].to_s }
  end
  EVENT_SCRIPTS << ["#{event_place(location)} (#{kind})", code] if kind
end

# Without a folder any event code stops the conversion. Reported before other problems.
def refuse_event_scripts(folder)
  return if folder || EVENT_SCRIPTS.empty?
  rest = EVENT_SCRIPTS.size - 100
  abort ["#{EVENT_SCRIPTS.size} event commands contain unreviewed Ruby code:", *EVENT_SCRIPTS.first(100).map(&:first), *(["... and #{rest} more"] if rest > 0)].join("\n")
end

# Writes each piece of code as the game will evaluate it: 000.rb, 001.rb, ... and their places.
def write_event_scripts(folder)
  return unless folder
  EVENT_SCRIPTS.each_with_index { |(_, code), index| File.binwrite(File.join(folder, format('%03d.rb', index)), code.call.encode(Encoding::UTF_8)) }
  File.binwrite(File.join(folder, 'places.txt'), EVENT_SCRIPTS.map { |place, _| "#{place}\n" }.join)
end
