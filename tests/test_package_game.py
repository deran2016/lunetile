"""`lunetile package`: player ZIP and asset report for a converted XP project."""
import hashlib,json,shutil,subprocess,sys,tempfile,unittest,zipfile,zlib
from pathlib import Path
from lunetile_cli import AVAILABLE,ROOT,SKIP_REASON,run
sys.path.insert(0,str(ROOT/'scripts'))
from migrate_project import RUNTIME_BIN,rpg_declarations
from rxdata import build

DLL=RUNTIME_BIN/'Lunetile.dll'
RUBY=RUNTIME_BIN/'rgssxp-ruby.exe'

# Writes Data/*.rxdata with known asset references; ARGV[0] is the Data folder.
DATA_FIXTURE=r'''
def audio(name); a = RPG::AudioFile.new; a.name = name; a.volume = 100; a.pitch = 100; a; end
def command(code, parameters); c = RPG::EventCommand.new; c.code = code; c.indent = 0; c.parameters = parameters; c; end
dir = ARGV[0]
system = RPG::System.new
system.title_name = 'title'; system.windowskin_name = 'skin'; system.gameover_name = ''; system.battle_transition = ''
system.battleback_name = ''; system.battler_name = ''
system.title_bgm = audio(''); system.battle_bgm = audio(''); system.battle_end_me = audio(''); system.gameover_me = audio('')
%w[cursor decision cancel buzzer equip shop save load battle_start escape actor_collapse enemy_collapse].each { |n| system.instance_variable_set("@#{n}_se", audio('')) }
File.binwrite("#{dir}/System.rxdata", Marshal.dump(system))
actor = RPG::Actor.new; actor.id = 1; actor.character_name = 'hero'; actor.battler_name = "\xBF\xEB\xBB\xE7".b
File.binwrite("#{dir}/Actors.rxdata", Marshal.dump([nil, actor]))
route = RPG::MoveRoute.new; move = RPG::MoveCommand.new; move.code = 41; move.parameters = ['ghost', 0, 0, 0]; end_move = RPG::MoveCommand.new; end_move.code = 0; end_move.parameters = []
route.list = [move, end_move]; route.repeat = false; route.skippable = false
graphic = RPG::Event::Page::Graphic.new; graphic.tile_id = 0; graphic.character_name = 'npc'
page = RPG::Event::Page.new; page.graphic = graphic; page.move_route = RPG::MoveRoute.new; page.move_route.list = []
page.list = [command(231, [1, 'sign', 0, 0, 0, 0, 100, 100, 255, 0]), command(241, [audio('theme')]), command(209, [0, route]), command(0, [])]
event = RPG::Event.new; event.id = 4; event.pages = [page]
map = RPG::Map.new; map.autoplay_bgm = false; map.bgm = audio('not_played'); map.autoplay_bgs = false; map.bgs = audio(''); map.events = {4 => event}
File.binwrite("#{dir}/Map001.rxdata", Marshal.dump(map))
'''

class PackageError(Exception):pass

def package(project,output,includes=(),name=None,ruby=True,rtp=None):
 """Run the CLI; returns the report or raises PackageError with its message."""
 arguments=['package',project,output]
 for item in includes:arguments+=['--include',item]
 if name:arguments+=['--name',name]
 if not ruby:arguments.append('--no-assets')
 result=run(*arguments,env={'LUNETILE_RTP_PATHS':';'.join(f'{key}={value}' for key,value in (rtp or {}).items())})
 if result.returncode:raise PackageError(result.stderr)
 return json.loads(Path(str(output)+'.report.json').read_text(encoding='utf-8'))

@unittest.skipUnless(AVAILABLE,SKIP_REASON)
class PackageBase(unittest.TestCase):
 def setUp(self):
  if not DLL.is_file():self.skipTest('runtime DLL not built')
  self.dir=Path(tempfile.mkdtemp());self.addCleanup(shutil.rmtree,self.dir)
  self.project=self.dir/'Game';(self.project/'Data').mkdir(parents=True)
  shutil.copy2(ROOT/'template-xp/Game.exe',self.project/'Game.exe');shutil.copy2(DLL,self.project/'Lunetile.dll')
  self.ini('Lunetile.dll')
  (self.project/'Data/Scripts.rxdata').write_bytes(build([(1,b'Main',zlib.compress(b'RPG::Cache.picture("from_script")\n'))]))
 def ini(self,library,encoding='UTF-8'):
  (self.project/'Game.ini').write_text(f'[Game]\nLibrary={library}\nScripts=Data\\Scripts.rxdata\nTitle=Test\nRTP1=Standard\nRTP2=\nRTP3=\n[RGSSXP]\nDataEncoding={encoding}\n',encoding='utf-16')
 def touch(self,*names):
  for name in names:
   path=self.project/name;path.parent.mkdir(parents=True,exist_ok=True);path.write_bytes(name.encode())
 def snapshot(self):return {path:hashlib.sha256(path.read_bytes()).hexdigest() for path in self.project.rglob('*') if path.is_file()}

class PackagingTests(PackageBase):
 def test_game_files_in_private_files_out(self):
  self.touch('Graphics/Pictures/a.png','Audio/SE/s.ogg','Fonts/f.ttf','Saves/RGSSXP/Save1.rxdata','Saves/Lunetile/display.ini','rgssxp.log','migration/manifest.json','Data/Scripts.rxdata.bak','Graphics/Pictures/a.png.bak1','Save1.rxdata.tmp-1-2','Game.rxproj','notes.txt','Graphics/Pictures/thumbs.db')
  before=self.snapshot()
  report=package(self.project,self.dir/'out.zip',ruby=False)
  with zipfile.ZipFile(self.dir/'out.zip') as archive:names=archive.namelist()
  self.assertTrue(all(name.startswith('out/') for name in names))
  names={name[4:] for name in names}
  for name in ('Game.exe','Game.ini','Lunetile.dll','Data/Scripts.rxdata','Graphics/Pictures/a.png','Audio/SE/s.ogg','Fonts/f.ttf','LICENSE','README.txt','licenses/Ruby-COPYING','licenses/zlib-LICENSE'):self.assertIn(name,names)
  self.assertEqual({path.name for path in (ROOT/'licenses').iterdir()},{name[9:] for name in names if name.startswith('licenses/')})
  reasons={row['path']:row['reason'] for row in report['excluded']}
  self.assertEqual(reasons,{'Saves/RGSSXP/Save1.rxdata':'player saves and settings','Saves/Lunetile/display.ini':'player saves and settings','rgssxp.log':'runtime log','migration/manifest.json':'migration record','Data/Scripts.rxdata.bak':'backup','Graphics/Pictures/a.png.bak1':'backup','Save1.rxdata.tmp-1-2':'temporary save file','Game.rxproj':'editor project file','notes.txt':'not a game file (add it with --include)','Graphics/Pictures/thumbs.db':'not a game file (add it with --include)'})
  self.assertEqual(self.snapshot(),before)
  self.assertTrue((self.dir/'out.zip.report.json').is_file());self.assertIsNone(report['assets'])
 def test_include_and_name(self):
  self.touch('manual/guide.txt')
  package(self.project,self.dir/'out.zip',['manual'],name='My Game',ruby=False)
  with zipfile.ZipFile(self.dir/'out.zip') as archive:self.assertIn('My Game/manual/guide.txt',archive.namelist())
  with self.assertRaisesRegex(PackageError,'inside the project'):package(self.project,self.dir/'x.zip',['..'],ruby=False)
 def test_zip_is_reproducible(self):
  self.touch('Graphics/Pictures/a.png')
  package(self.project,self.dir/'one.zip',name='Game',ruby=False);package(self.project,self.dir/'two.zip',name='Game',ruby=False)
  self.assertEqual((self.dir/'one.zip').read_bytes(),(self.dir/'two.zip').read_bytes())
  with zipfile.ZipFile(self.dir/'one.zip') as archive:
   self.assertEqual(archive.namelist(),sorted(archive.namelist()))
   self.assertEqual({info.date_time for info in archive.infolist()},{(1980,1,1,0,0,0)})
 def test_refusals(self):
  package(self.project,self.dir/'out.zip',ruby=False)
  with self.assertRaisesRegex(PackageError,'refusing to overwrite'):package(self.project,self.dir/'out.zip',ruby=False)
  with self.assertRaisesRegex(PackageError,'outside the project'):package(self.project,self.project/'in.zip',ruby=False)
  self.ini('RGSS104E.dll')
  with self.assertRaisesRegex(PackageError,'lunetile migrate first'):package(self.project,self.dir/'y.zip',ruby=False)
  self.assertFalse((self.dir/'y.zip').exists())

@unittest.skipUnless(RUBY.is_file(),'runtime Ruby helper not built')
class AssetTests(PackageBase):
 def test_references_are_resolved_in_project_and_rtp(self):
  self.ini('Lunetile.dll','CP949')
  helper=self.dir/'fixture.rb';helper.write_text(rpg_declarations()+DATA_FIXTURE,encoding='utf-8')
  result=subprocess.run([str(RUBY),'--disable-gems',str(helper),str(self.project/'Data')],capture_output=True,text=True)
  self.assertEqual(result.returncode,0,result.stderr)
  self.touch('Graphics/Titles/title.png','Graphics/Characters/hero.png','Graphics/Pictures/SIGN.PNG','Graphics/Pictures/extra.png','Audio/BGM/theme.mid','Graphics/Battlers/용사.png')
  rtp=self.dir/'rtp';(rtp/'Graphics/Windowskins').mkdir(parents=True);(rtp/'Graphics/Windowskins/skin.png').write_bytes(b'x')
  assets=package(self.project,self.dir/'out.zip',rtp={'Standard':rtp})['assets']
  self.assertEqual(sorted((row['folder'],row['name']) for row in assets['missing']),[('Graphics/Characters','ghost'),('Graphics/Characters','npc'),('Graphics/Pictures','from_script')])
  self.assertEqual([(row['folder'],row['name']) for row in assets['rtp_only']],[('Graphics/Windowskins','skin')])
  self.assertEqual(assets['unused'],['Graphics/Pictures/extra.png'])
  first={row['name']:row['first_use'] for row in assets['missing']}
  self.assertEqual(first['npc'],'Map001.rxdata event 4 page 1 graphic')
  self.assertEqual(first['ghost'],'Map001.rxdata event 4 page 1 command 3 move 1')
  self.assertEqual(first['from_script'],'script Main line 1')
  readme=zipfile.ZipFile(self.dir/'out.zip').read('out/README.txt').decode()
  self.assertIn('needs the RPG Maker XP RTP (Standard)',readme)
 def test_cli_strict_exit_code(self):
  relaxed=run('package',self.project,self.dir/'a.zip',env={'LUNETILE_RTP_PATHS':''})
  strict=run('package',self.project,self.dir/'b.zip','--strict',env={'LUNETILE_RTP_PATHS':''})
  self.assertEqual(relaxed.returncode,0,relaxed.stderr);self.assertIn('from_script not found',relaxed.stdout)
  self.assertEqual(strict.returncode,1,strict.stderr)

# Writes one known VX Ace asset reference per kind; ARGV[0] is the Data folder.
VXA_FIXTURE=r'''
%w[Table Color Tone Rect].each { |name| Object.const_set(name, Class.new { def self._load(raw); value = allocate; value.instance_variable_set(:@raw, raw); value; end; def _dump(_); @raw; end }) }
def edit(name); path = "#{ARGV[0]}/#{name}.rvdata2"; value = Marshal.load(File.binread(path)); yield value; File.binwrite(path, Marshal.dump(value)); end
def audio(kind, name); a = kind.new; a.name = name; a.volume = 100; a.pitch = 100; a; end
def command(code, parameters); c = RPG::EventCommand.new; c.code = code; c.indent = 0; c.parameters = parameters; c; end
route = RPG::MoveRoute.new; move = RPG::MoveCommand.new; move.code = 41; move.parameters = ['ghost', 0]; route.list = [move]; route.repeat = false; route.skippable = false
page = RPG::Event::Page.new; page.graphic = RPG::Event::Page::Graphic.new; page.graphic.tile_id = 0; page.graphic.character_name = 'npc'; page.move_route = route
page.list = [command(101, ['a face', 0, 0, 2]), command(231, [1, 'sign']), command(241, [audio(RPG::BGM, 'a theme')]), command(261, ['opening']), command(283, ['floor', 'wall']), command(284, ['sky', false, false, 0, 0]), command(322, [1, 'hero', 0, 'hero face', 0]), command(0, [])]
event = RPG::Event.new; event.id = 7; event.name = 'E'; event.pages = [page]
edit('Map001') { |map| map.events[7] = event; map.parallax_name = 'clouds'; map.specify_battleback = true; map.battleback1_name = 'grass'; map.battleback2_name = 'forest' }
'''

@unittest.skipUnless(RUBY.is_file() and (RUNTIME_BIN/'LunetileVXA.dll').is_file(),'runtime not built')
class VXAPackageTests(unittest.TestCase):
 def setUp(self):self.dir=Path(tempfile.mkdtemp());self.addCleanup(shutil.rmtree,self.dir)
 def test_vxa_project(self):
  from migrate_vxa import declarations
  if not AVAILABLE:self.skipTest(SKIP_REASON)
  project=self.dir/'Game';result=run('migrate',ROOT/'template-vxa',project);self.assertEqual(result.returncode,0,result.stderr)
  helper=self.dir/'fixture.rb';helper.write_text(declarations()+VXA_FIXTURE,encoding='utf-8')
  result=subprocess.run([str(RUBY),'--disable-gems',str(helper),str(project/'Data')],capture_output=True,text=True);self.assertEqual(result.returncode,0,result.stderr)
  for name in ('Movies/opening.ogv','Graphics/Pictures/sign.png','System/RGSS301.dll','Movies/notes.txt'):
   (project/name).parent.mkdir(parents=True,exist_ok=True);(project/name).write_bytes(b'x')
  rtp=self.dir/'rtp';(rtp/'Graphics/System').mkdir(parents=True);(rtp/'Graphics/System/Window.png').write_bytes(b'x')
  report=package(project,self.dir/'out.zip',rtp={'RPGVXAce':rtp});included={row['path'] for row in report['included']}
  for name in ('LunetileVXA.dll','Game.exe','Game.ini','Data/Map001.rvdata2','Movies/opening.ogv'):self.assertIn(name,included)
  reasons={row['path']:row['reason'] for row in report['excluded']}
  self.assertEqual((reasons['System/RGSS301.dll'],reasons['Game.rvproj2'],reasons['Movies/notes.txt']),('original engine DLL','editor project file','not a game file (add it with --include)'))
  missing={(row['folder'],row['name']):row['first_use'] for row in report['assets']['missing']}
  for key in [('Graphics/Faces','a face'),('Audio/BGM','a theme'),('Graphics/Battlebacks1','floor'),('Graphics/Battlebacks2','wall'),('Graphics/Battlebacks1','grass'),('Graphics/Battlebacks2','forest'),('Graphics/Parallaxes','sky'),('Graphics/Parallaxes','clouds'),('Graphics/Characters','hero'),('Graphics/Faces','hero face'),('Graphics/Characters','npc')]:self.assertIn(key,missing)
  self.assertEqual(missing[('Graphics/Characters','ghost')],'Map001.rvdata2 event 7 page 1 move 1')
  self.assertNotIn(('Movies','opening'),missing);self.assertNotIn(('Graphics/Pictures','sign'),missing)
  self.assertIn(('Graphics/System','Window'),{(row['folder'],row['name']) for row in report['assets']['rtp_only']})
  self.assertIn('needs the RPG Maker VX Ace RTP (RPGVXAce)',zipfile.ZipFile(self.dir/'out.zip').read('out/README.txt').decode())

if __name__=='__main__':unittest.main()
