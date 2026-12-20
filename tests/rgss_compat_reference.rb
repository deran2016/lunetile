# Script-facing behaviour recorded from the original RGSS104E.dll; must stay Ruby 1.8 compatible.
$reference = File.open('compat-reference.txt', 'w')
def rec(name)
  value = begin
    yield.inspect
  rescue Exception
    $!.class.to_s
  end
  $reference.puts(name + "\t" + value)
end
rec('win32_a_suffix') { Win32API.new('kernel32', 'lstrlen', 'p', 'i').call('abcd') }
rec('win32_pointer_nil') { Win32API.new('kernel32', 'GetModuleHandleA', 'p', 'l').call(nil) != 0 }
pointer = Win32API.new('kernel32', 'GetCommandLineA', '', 'l').call
rec('win32_pointer_integer') { Win32API.new('kernel32', 'lstrlenA', 'p', 'i').call(pointer) > 0 }
rec('win32_pointer_true') { Win32API.new('kernel32', 'GetModuleHandleA', 'p', 'l').call(true) }
rec('win32_number') { Win32API.new('kernel32', 'MulDiv', 'nnn', 'n').call(-6, 2, 3) }
rec('win32_number_nil') { Win32API.new('kernel32', 'MulDiv', 'lll', 'l').call(nil, 2, 3) }
rec('win32_unknown_argument') { Win32API.new('kernel32', 'MulDiv', 'lllx', 'l').call(6, 2, 3) }
rec('win32_unknown_result') { Win32API.new('kernel32', 'MulDiv', 'lll', 'x').call(6, 2, 3) }
rec('win32_nil_result') { Win32API.new('kernel32', 'MulDiv', 'lll', nil).call(6, 2, 3) }
rec('win32_nil_arguments') { Win32API.new('kernel32', 'GetCurrentProcessId', nil, 'l').call > 0 }
rec('win32_long_names') { Win32API.new('kernel32', 'MulDiv', ['long', 'long', 'long'], 'long').call(6, 2, 3) }
rec('win32_capital_call') { Win32API.new('kernel32', 'MulDiv', 'lll', 'l').Call(6, 2, 3) }
missing = 'No Such Font 123'
rec('font_exist') { [Font.exist?('Arial'), Font.exist?(missing)] }
rec('font_array') { font = Font.new([missing, 'Arial'], 20); [font.name, font.size] }
rec('font_array_set') { font = Font.new; font.name = [missing, 'Arial']; font.name }
rec('font_array_default') { old = Font.default_name; Font.default_name = [missing, 'Arial']; value = Font.new.name; Font.default_name = old; value }
rec('font_array_empty') { Font.new([]).name }
rec('font_array_width') do
  bitmap = Bitmap.new(200, 40)
  bitmap.font = Font.new([missing, 'Courier New'], 22)
  width = bitmap.text_size('iiii').width
  bitmap.font = Font.new('Courier New', 22)
  width == bitmap.text_size('iiii').width
end
rec('window_viewport') { viewport = Viewport.new(10, 20, 100, 100); window = Window.new(viewport); [window.viewport.equal?(viewport), window.x, window.z] }
rec('window_nil') { Window.new(nil).viewport }
rec('window_invalid') { Window.new(3) }
table_class = defined?(RGSSXP::IntegerMap) ? RGSSXP::IntegerMap : Hash
table = table_class.new
table[1] = :a
table[2] = :b
rec('each_one') { rows = []; table.each { |pair| rows << pair }; rows }
rec('each_two') { rows = []; table.each { |key, value| rows << value }; rows }
rec('each_pair_one') { rows = []; table.each_pair { |pair| rows << pair }; rows }
rec('each_splat') { rows = []; table.each { |*all| rows << all }; rows }
rec('map_one') { table.map { |pair| pair } }
rec('delete_if_self') { copy = table.dup; copy.delete_if { |key, value| value == :a }.equal?(copy) && copy.keys }
rec('reject_none') { table.dup.reject! { |key, value| false } }
rec('shift_empty') { table_class.new.shift }
fill = proc { |from, to| result = table_class.new; (from..to).each { |i| result[i] = i }; result }
[10, 57, 70, 300].each do |count|
  rec("order_delete_if_#{count}") { map = fill.call(1, count); map.delete_if { |key, value| key % 3 == 0 }; map.keys }
  rec("order_refill_#{count}") { map = fill.call(1, count); map.delete_if { |key, value| key % 3 == 0 }; (1..count).each { |i| map[i] = i if i % 3 == 0 }; map.keys }
  rec("order_reject_#{count}") { map = fill.call(1, count); map.reject! { |key, value| key % 4 == 1 }; map.keys }
  rec("order_reject_copy_#{count}") { fill.call(1, count).reject { |key, value| key % 4 == 1 }.keys }
  rec("order_merge_#{count}") { map = fill.call(1, count); map.merge!(fill.call(count - 3, count + 40)); map.keys }
  rec("order_merge_copy_#{count}") { fill.call(1, count).merge(fill.call(count - 3, count + 40)).keys }
  rec("order_shift_#{count}") { map = fill.call(1, count); pairs = [map.shift, map.shift, map.shift]; [pairs, map.keys] }
end
rec('merge_block') { map = fill.call(1, 4); map.merge!(fill.call(3, 5)) { |key, old, new| old + new }; map.values }
rec('file_exists') { [File.exists?('Game.ini'), FileTest.exists?('Game.ini'), File.exists?('missing')] }
rec('hash_index') { {1=>:a, 2=>:b}.index(:b) }
rec('array_nitems') { [1, nil, false, 2].nitems }
rec('string_each') { rows = []; "a\nb".each { |line| rows << line }; rows }
rec('string_each_separator') { rows = []; 'a,b'.each(',') { |part| rows << part }; rows }
rec('fixnum') { [1.is_a?(Fixnum), (1 << 40).is_a?(Bignum)] }
rec('constants') { [TRUE, FALSE, NIL] }
$reference.close
