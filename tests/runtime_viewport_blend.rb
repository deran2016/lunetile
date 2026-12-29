# Runs after tests/rgss_viewport_blend_reference.rb; scripts/test_runtime.py compares the cells with the original runtimes.
keep, count = viewport_blend_scene
Graphics.transition(0)
2.times { Graphics.update }
cells = count.times.map { |i| Graphics.__scene_pixel(i % 10 * 32 + 16, i / 10 * 32 + 16)[0, 3].map(&:to_i) }
File.binwrite('types-reference.txt', cells.each_with_index.map { |cell, i| "cell #{i}\t#{cell.inspect}\n" }.join)
keep.reverse_each(&:dispose)
sleep 0.3
File.write('runtime-complete.txt', 'blend,false,false')
