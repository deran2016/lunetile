# Migration inspection only. Native Marshal values remain opaque; no engine API is emulated.
class RGSSXPOpaquePayload
  def initialize(bytes)
    @bytes = bytes
  end
end
%w[Table Color Tone Rect].each do |name|
  value_class = Class.new
  value_class.define_singleton_method(:_load) { |bytes| RGSSXPOpaquePayload.new(bytes) }
  Object.const_set(name, value_class)
end

EVENT_SCRIPTS = []
ENCODING_ERRORS = []

# 'Map003.rxdata.@events[4].@pages[0].@list[6]' => 'Map003.rxdata event 4 page 1 command 7'
def event_place(location)
  location.sub(/\ACommonEvents\.rxdata\[(\d+)\]/) { "CommonEvents.rxdata common event #{$1}" }
          .sub(/\ATroops\.rxdata\[(\d+)\]/) { "Troops.rxdata troop #{$1}" }
          .sub(/\.@events\[(\d+)\]/) { " event #{$1}" }
          .sub(/\.@pages\[(\d+)\]/) { " page #{$1.to_i + 1}" }
          .sub('.@move_route', ' move route')
          .sub(/\.@parameters\[\d+\]\.@list\[(\d+)\]/) { " move #{$1.to_i + 1}" }
          .sub(/\.@list\[(\d+)\]/) { " command #{$1.to_i + 1}" }
end

def inspect_graph(value, location, seen, explicit_encoding)
  return if value.nil? || value.is_a?(Numeric) || value == true || value == false || value.is_a?(RGSSXPOpaquePayload)
  return if seen[value.object_id]
  seen[value.object_id] = true
  if value.is_a?(String)
    return if value.ascii_only?
    ENCODING_ERRORS << "#{location}: non-ASCII text requires explicit --data-encoding UTF-8, CP949 or CP932" if !explicit_encoding && ENCODING_ERRORS.empty?
  elsif value.is_a?(Array)
    value.each_with_index { |child, i| inspect_graph(child, "#{location}[#{i}]", seen, explicit_encoding) }
  elsif value.is_a?(Hash)
    value.each do |key, child|
      inspect_graph(key, "#{location}.key", seen, explicit_encoding)
      inspect_graph(child, "#{location}[#{key.inspect}]", seen, explicit_encoding)
    end
  else
    # Command 655 only continues the Script command (355) above it.
    if value.is_a?(RPG::EventCommand) && (value.code == 355 || (value.code == 111 && value.parameters[0] == 12))
      EVENT_SCRIPTS << "#{event_place(location)} (#{value.code == 355 ? 'Script' : 'Conditional Branch: Script'})"
    elsif value.is_a?(RPG::MoveCommand) && value.code == 45
      EVENT_SCRIPTS << "#{event_place(location)} (Move Route: Script)"
    end
    raise TypeError, "#{location}: unsupported data class #{value.class}" unless value.class.name.start_with?('RPG::')
    value.instance_variables.each do |field|
      inspect_graph(value.instance_variable_get(field), "#{location}.#{field}", seen, explicit_encoding)
    end
  end
end

files = Dir.glob(File.join(ARGV.fetch(0).tr('\\', '/'), '*.rxdata')).sort
raise ArgumentError, 'No project data files were inspected' if files.empty?
per_file = lambda do |&block|
  files.each do |file|
    block.call(file)
  rescue StandardError => error
    raise error.class, "#{File.basename(file)}: #{error.message}"
  end
end
loaded = {}
per_file.call do |file|
  loaded[file] = Marshal.load(File.binread(file))
  inspect_graph(loaded[file], File.basename(file), {}, ARGV[1] != 'ASCII')
end
# Event scripts stop the conversion whatever the text encoding is, so they are reported first.
unless EVENT_SCRIPTS.empty?
  rest = EVENT_SCRIPTS.size - 100
  abort ["#{EVENT_SCRIPTS.size} event commands contain unreviewed Ruby code:", *EVENT_SCRIPTS.first(100), *(["... and #{rest} more"] if rest > 0)].join("\n")
end
raise EncodingError, ENCODING_ERRORS[0] unless ENCODING_ERRORS.empty?
changes = []
per_file.call { |file| RGSSXP.normalize_data(loaded[file], File.basename(file), {}, changes) }
File.binwrite(ARGV.fetch(2),Marshal.dump(changes))
puts "#{files.size} project data files inspected: no unreviewed event Ruby; text encoding explicit or ASCII"
