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

ENCODING_ERRORS = []

def inspect_graph(value, location, seen, explicit_encoding, list = nil, index = nil)
  return if value.nil? || value.is_a?(Numeric) || value == true || value == false || value.is_a?(RGSSXPOpaquePayload)
  return if seen[value.object_id]
  seen[value.object_id] = true
  if value.is_a?(String)
    return if value.ascii_only?
    ENCODING_ERRORS << "#{location}: non-ASCII text requires explicit --data-encoding UTF-8, CP949 or CP932" if !explicit_encoding && ENCODING_ERRORS.empty?
  elsif value.is_a?(Array)
    value.each_with_index { |child, i| inspect_graph(child, "#{location}[#{i}]", seen, explicit_encoding, value, i) }
  elsif value.is_a?(Hash)
    value.each do |key, child|
      inspect_graph(key, "#{location}.key", seen, explicit_encoding)
      inspect_graph(child, "#{location}[#{key.inspect}]", seen, explicit_encoding)
    end
  else
    find_event_script(value, location, list, index)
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
refuse_event_scripts(ARGV[3])
raise EncodingError, ENCODING_ERRORS[0] unless ENCODING_ERRORS.empty?
changes = []
per_file.call { |file| RGSSXP.normalize_data(loaded[file], File.basename(file), {}, changes) }
File.binwrite(ARGV.fetch(2),Marshal.dump(changes))
write_event_scripts(ARGV[3])
events = ARGV[3] ? "#{EVENT_SCRIPTS.size} event scripts kept" : 'no unreviewed event Ruby'
puts "#{files.size} project data files inspected: #{events}; text encoding explicit or ASCII"
