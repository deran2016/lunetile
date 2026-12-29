# Started with LUNETILE_TEST_NO_GPU=1: a PC without usable graphics hardware still runs the game.
sprite = Sprite.new
sprite.bitmap = Bitmap.new(32, 32)
sprite.bitmap.fill_rect(0, 0, 32, 32, Color.new(30, 60, 90))
30.times { Graphics.update; Input.update }
raise 'Software renderer pixels' unless Graphics.__scene_pixel(8, 8) == [30, 60, 90, 255]
raise 'Software renderer was not logged' unless File.read('rgssxp.log', encoding: 'UTF-8').include?('using the slower software renderer')
File.write('runtime-complete.txt', 'software,false,false')
