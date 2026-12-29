# Static Ruby 1.8 -> Ruby 4 and Lunetile profile checks for RGSS scripts.
# Usage: rgssxp-ruby.exe --disable-gems check_scripts.rb script_compat.rb [engine:xp|engine:vxa] [profiles:widescreen+stock120] [stock:]NNN.rb ... | @LIST
# "engine:vxa" checks Ruby 1.9 scripts: the meaning changes after Ruby 1.8 do not apply. "profiles:" limits the
# widescreen and 120Hz findings to the options in use; without it both are reported.
# @LIST names a UTF-8 file with one argument per line, relative to its folder; a Windows command line
# does not hold hundreds of paths.
# A "stock:" prefix marks an edited stock script: its method definitions are not
# reported as overrides and its frame counters as 120Hz risks. Findings go to stdout as file<TAB>line<TAB>level<TAB>code<TAB>message.
load ARGV.shift
Legacy = RGSSXP::LegacySyntax
Audit = RGSSXP::ScriptAudit
Node = RubyVM::AbstractSyntaxTree::Node
VXA = !!ARGV.delete('engine:vxa')
ARGV.delete('engine:xp')
PROFILES = (selected = ARGV.find { |argument| argument.start_with?('profiles:') }) ? ARGV.delete(selected).delete_prefix('profiles:').split('+').map(&:to_sym) : %i[widescreen stock120]
PROFILE_LABELS = {widescreen: 'widescreen', stock120: '120Hz'}.freeze
REMOVED_LIBRARIES = %w[jcode kconv nkf].freeze
LEGACY_COLON = /\A\s*(?:when|if|unless|elsif|while|until)\b.*[^:\s]:(?:\s|$)/

# Methods the VX Ace compatibility layer answers itself, whatever a script defines (src/runtime/vxa_stock.rb).
VXA_REPLACED = {
  'DataManager' => %w[make_filename save_file_exists? save_game save_game_without_rescue load_game_without_rescue load_header_without_rescue delete_save_file],
  'Scene_Base' => %w[fadeout_all]
}.freeze

class Checker
  def initialize
    # Class name => stock method names aliased so far, in script order (wrapper detection).
    @aliases = Hash.new { |hash, key| hash[key] = [] }
  end

  def report(line, level, code, message)
    puts [@file, line, level, code, message.gsub(/\s+/, ' ')].join("\t")
  end

  def check(path, stock)
    @file = File.basename(path)
    @stock = stock
    source = File.binread(path).force_encoding(Encoding::UTF_8)
    source = syntax(source) or return
    @lines = source.split(/(?<=\n)/)
    walk(RubyVM::AbstractSyntaxTree.parse(source), nil, true)
  end

  # Returns the source the runtime will run, or nil when it does not compile.
  def syntax(source)
    error = Legacy.compile(source, @file) or return source
    if (result = Legacy.repair(source, @file, error))
      result[1].each do |edit|
        report(edit[:line], 'info', 'legacy-call', "Ruby 1.8 call syntax; the runtime removes the space before '(' when it loads this script")
      end
      return result[0]
    end
    lines = source.split(/(?<=\n)/)
    numbers = error.message.scan(/^>\s*(\d+) \|/).flatten.map(&:to_i).uniq
    texts = error.message.scan(/^\s*\|\s*\^+ (.+)$/).flatten.uniq.first(2)
    texts = [error.message.lines.first.to_s.strip] if texts.empty?
    hint = if numbers.any? { |number| lines[number - 1].to_s =~ LEGACY_COLON }
      "Ruby 1.8 'when x:' / 'if x:' form; replace ':' with 'then'"
    elsif numbers.any? { |number| lines[number - 1].to_s =~ /\bretry\b/ }
      "'retry' outside 'rescue' was removed in Ruby 1.9; restart the loop explicitly"
    end
    report(numbers.first || 1, 'error', 'syntax', "Ruby 4 cannot parse this script: #{texts.join('; ')}#{hint ? " -- #{hint}" : ''}")
    nil
  end

  def const_name(node)
    return nil unless node.is_a?(Node)
    case node.type
    when :COLON2 then node.children[0].nil? ? node.children[1].to_s : nil
    when :COLON3 then node.children[0].to_s
    end
  end

  def symbol(node)
    return nil unless node.is_a?(Node)
    case node.type
    when :SYM, :LIT then node.children[0].to_s
    when :STR then node.children[0].to_s
    end
  end

  def args(node)
    node.is_a?(Node) && node.type == :LIST ? node.children.compact : []
  end

  def integer?(node)
    node.is_a?(Node) && node.type == :INTEGER
  end

  # recv[INTEGER]
  def string_index?(node)
    node.is_a?(Node) && node.type == :CALL && node.children[1] == :[] && (list = args(node.children[2])).size == 1 && integer?(list[0])
  end

  # klass is the top-level class being defined (nil inside modules, singleton classes and methods).
  def walk(node, klass, top)
    return unless node.is_a?(Node)
    case node.type
    when :CLASS
      name = const_name(node.children[0])
      return walk(node.children[2], top && name ? name : nil, false)
    when :MODULE, :SCLASS
      # Names the owner of module-level methods, which only VX Ace replaces.
      @module = const_name(node.children[0]) if VXA && node.type == :MODULE && top
      walk(node.children.last, nil, false)
      @module = nil if node.type == :MODULE
      return
    when :DEFN
      override(node.first_lineno, klass, node.children[0].to_s) if klass && !@stock
      replaced(node.first_lineno, klass || @module, node.children[0].to_s)
      return walk(node.children[1], nil, false)
    when :DEFS
      replaced(node.first_lineno, @module, node.children[1].to_s)
      return walk(node.children[2], nil, false)
    when :ALIAS
      old = symbol(node.children[1])
      @aliases[klass] << old if klass && old
    when :FCALL
      list = args(node.children[1])
      case node.children[0]
      when :alias_method
        old = symbol(list[1])
        @aliases[klass] << old if klass && old
      when :require
        if (library = symbol(list[0]))
          if REMOVED_LIBRARIES.include?(library)
            report(node.first_lineno, 'error', 'removed-library', "require '#{library}' fails: the library was removed after Ruby 1.8")
          else
            report(node.first_lineno, 'info', 'require', "requires '#{library}'; check that it is available to the Lunetile runtime")
          end
        end
      end
    when :CONST, :COLON3
      name = node.children.last
      if %i[Fixnum Bignum].include?(name)
        report(node.first_lineno, 'info', 'removed-constant', "#{name} was removed in Ruby 3.2; the Lunetile runtime keeps it as another name for Integer")
      end
    when :GVAR, :GASGN
      if node.children[0] == :$KCODE && !VXA
        report(node.first_lineno, 'warning', 'kcode', '$KCODE has no effect after Ruby 1.8; script text is UTF-8')
      end
    when :STR
      if !VXA && @lines[node.first_lineno - 1].to_s.byteslice(node.first_column, 1) == '?'
        report(node.first_lineno, 'warning', 'char-literal', "?x is a one-character String in Ruby 1.9+, an Integer in 1.8; byte comparisons and arithmetic with it change meaning")
      end
    when :CALL, :OPCALL, :ATTRASGN
      receiver, method, arguments = node.children
      if !VXA && method == :chr && string_index?(receiver)
        report(node.first_lineno, 'warning', 'string-index', "str[n] returns a String in Ruby 1.9+, not an Integer; '.chr' on it no longer converts a byte (use str[n] or str.getbyte(n).chr)")
      elsif !VXA && method == :type && receiver && arguments.nil? && node.type == :CALL
        report(node.first_lineno, 'warning', 'object-type', "Object#type was removed in Ruby 1.9; use .class unless the receiver defines its own 'type'")
      elsif !@stock && PROFILES.include?(:stock120) && receiver.is_a?(Node) && receiver.type == :CONST && receiver.children[0] == :Graphics && %i[frame_count frame_count= frame_rate frame_rate=].include?(method)
        report(node.first_lineno, 'warning', 'frame-counter', "[120Hz] Graphics.#{method.to_s.chomp('=')} counts 120 logic frames per second with --high-refresh (#{VXA ? '60 in RGSS3' : '40 in RGSS1'}); frame-based timing runs #{VXA ? 2 : 3}x fast")
      end
    end
    node.children.each { |child| walk(child, klass, top) }
  end

  def replaced(line, owner, method)
    return unless VXA && !@stock && VXA_REPLACED.fetch(owner, []).include?(method)
    report(line, 'warning', 'replaced-by-lunetile', "defines #{owner}.#{method}; Lunetile's own safe-save or fade version of it runs instead")
  end

  def override(line, klass, method)
    return if VXA
    profiles = PROFILES.select { |profile| Audit.adapted?(profile, klass, method) }
    return if profiles.empty?
    tags = profiles.map { |profile| PROFILE_LABELS.fetch(profile) }.join('+')
    if @aliases[klass].include?(method)
      report(line, 'info', 'wraps-adapted', "[#{tags}] redefines #{klass}##{method} after aliasing it; the #{tags} adaptation still runs only if the alias is called")
    else
      report(line, 'warning', 'overrides-adapted', "[#{tags}] overrides #{klass}##{method}; the #{tags} adaptation of the stock method is not applied")
    end
  end
end

checker = Checker.new
arguments = ARGV.flat_map do |argument|
  next [argument] unless argument.start_with?('@')
  list = argument.delete_prefix('@')
  File.readlines(list, chomp: true, encoding: 'UTF-8').map do |line|
    "#{'stock:' if line.start_with?('stock:')}#{File.join(File.dirname(list), line.delete_prefix('stock:'))}"
  end
end
arguments.each do |argument|
  stock = argument.start_with?('stock:')
  checker.check(stock ? argument.delete_prefix('stock:') : argument, stock)
end
