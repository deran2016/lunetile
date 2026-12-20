"""`lunetile migrate` (tools/studio) must produce the same bytes as scripts/migrate_project.py.

migrate_project.py stays as the reference: the VX Ace path and the runtime verification
scripts still use it. Build the CLI first; see tests/lunetile_cli.py.
"""
import os,shutil,subprocess,sys,tempfile,unittest,zlib
from pathlib import Path
from lunetile_cli import AVAILABLE,CLI,ROOT
from rgssad_fixture import pack
sys.path.insert(0,str(ROOT/'scripts'))
from rxdata import build,read
from migrate_project import RUNTIME_BIN,rpg_declarations

TEMPLATE=ROOT/'template-xp'
RUBY=RUNTIME_BIN/'rgssxp-ruby.exe'
# Adds Script commands to a map event, a move route and a common event; ARGV[0] is the Data folder.
EVENT_SCRIPTS=r'''
%w[Table Color Tone Rect].each { |name| Object.const_set(name, Class.new { def self._load(raw); value = allocate; value.instance_variable_set(:@raw, raw); value; end; def _dump(_); @raw; end }) }
def command(code, parameters); c = RPG::EventCommand.new; c.code = code; c.indent = 0; c.parameters = parameters; c; end
def edit(name); value = Marshal.load(File.binread("#{ARGV[0]}/#{name}")); yield value; File.binwrite("#{ARGV[0]}/#{name}", Marshal.dump(value)); end
route = RPG::MoveRoute.new; move = RPG::MoveCommand.new; move.code = 45; move.parameters = ['turn']; route.list = [move]; route.repeat = false; route.skippable = false
edit('Map001.rxdata') do |map|
  page = RPG::Event::Page.new; page.move_route = route
  page.list = [command(101, ["\xC0\xCC".b]), command(355, ['p 1']), command(655, ['p 2']), command(111, [12, 'true']), command(0, [])]
  event = RPG::Event.new; event.id = 7; event.name = 'E'; event.pages = [page]; map.events[7] = event
end
edit('CommonEvents.rxdata') { |events| events[1].list.unshift(command(355, ['p 3'])) }
'''
READY=AVAILABLE and (RUNTIME_BIN/'Lunetile.dll').is_file() and (TEMPLATE/'Data/Scripts.rxdata').is_file()

def tree(root):
 return {path.relative_to(root).as_posix():path.read_bytes() for path in sorted(root.rglob('*')) if path.is_file()}

@unittest.skipUnless(READY,'lunetile CLI, runtime build or template-xp missing')
class StudioParityTests(unittest.TestCase):
 def setUp(self):
  self.dir=Path(tempfile.mkdtemp());self.addCleanup(shutil.rmtree,self.dir)
  self.env=dict(os.environ,LUNETILE_TOOLKIT_DIR=str(self.dir/'toolkit'))
 def python(self,script,*arguments):
  return subprocess.run([sys.executable,'-X','utf8','-B',str(ROOT/'scripts'/script),*map(str,arguments)],capture_output=True,text=True,encoding='utf-8',errors='replace')
 def rust(self,*arguments):
  return subprocess.run([str(CLI),*map(str,arguments)],capture_output=True,text=True,encoding='utf-8',errors='replace',env=self.env)
 def assertSameTree(self,left,right):
  a,b=tree(left),tree(right)
  self.assertEqual(sorted(a),sorted(b))
  for name in a:self.assertEqual(a[name],b[name],name)
 def custom_project(self,below_main=False):
  project=self.dir/'custom';shutil.copytree(TEMPLATE,project)
  entries=read((project/'Data/Scripts.rxdata').read_bytes())
  items=[(entry.id,entry.name,entry.compressed) for entry in entries]
  extra=[(4242,'내 메뉴'.encode(),zlib.compress('class Window_Mine; end\n# 한글\n'.encode()))]
  items=items+extra if below_main else items[:-1]+extra+items[-1:]
  (project/'Data/Scripts.rxdata').write_bytes(build(items))
  return project

 def test_migrate_outputs_are_identical(self):
  for options in ([],['--widescreen'],['--high-refresh'],['--widescreen','--high-refresh']):
   with self.subTest(options=options):
    name='-'.join(option.strip('-') for option in options) or 'plain'
    py,rs=self.dir/f'py-{name}',self.dir/f'rs-{name}'
    result=self.python('migrate_project.py',TEMPLATE,py,*options);self.assertEqual(result.returncode,0,result.stderr)
    result=self.rust('migrate',TEMPLATE,rs,*options);self.assertEqual(result.returncode,0,result.stderr)
    self.assertSameTree(py,rs)

 def test_migrate_custom_scripts_is_identical(self):
  project=self.custom_project()
  result=self.python('migrate_project.py',project,self.dir/'py','--custom-scripts');self.assertEqual(result.returncode,0,result.stderr)
  result=self.rust('migrate',project,self.dir/'rs','--custom-scripts');self.assertEqual(result.returncode,0,result.stderr)
  self.assertSameTree(self.dir/'py',self.dir/'rs')

 def migrated_alike(self,project,*options):
  result=self.python('migrate_project.py',project,self.dir/'py',*options);self.assertEqual(result.returncode,0,result.stderr)
  result=self.rust('migrate',project,self.dir/'rs',*options);self.assertEqual(result.returncode,0,result.stderr)
  self.assertSameTree(self.dir/'py',self.dir/'rs')

 def test_more_scripts_than_a_command_line_holds(self):
  project=self.dir/'many';shutil.copytree(TEMPLATE,project)
  entries=read((project/'Data/Scripts.rxdata').read_bytes())
  items=[(entry.id,entry.name,entry.compressed) for entry in entries]
  extra=[(100000+index,b'Extra',zlib.compress(b'class Extra%d; end\n'%index)) for index in range(950)]
  (project/'Data/Scripts.rxdata').write_bytes(build(items[:-1]+extra+items[-1:]))
  result=self.rust('check',project);self.assertEqual(result.returncode,0,result.stdout+result.stderr);self.assertIn('950 custom',result.stdout)
  self.migrated_alike(project,'--custom-scripts')
  self.assertIn('1040 scripts compile',(self.dir/'rs/migration/syntax-check.txt').read_text(encoding='utf-8'))

 def test_script_backups_are_not_game_data(self):
  project=self.dir/'backup';shutil.copytree(TEMPLATE,project)
  (project/'Data/Scripts_backup.rxdata').write_bytes((project/'Data/Scripts.rxdata').read_bytes())
  self.migrated_alike(project)

 def test_encrypted_projects_are_checked_and_converted(self):
  project=self.dir/'encrypted';shutil.copytree(TEMPLATE,project)
  files=sorted((project/'Data').glob('*.rxdata'))
  (project/'Game.rgssad').write_bytes(pack([(f'Data\\{path.name}'.encode(),path.read_bytes()) for path in files]))
  for path in files:path.unlink()
  result=self.rust('check',project);self.assertEqual(result.returncode,0,result.stdout+result.stderr)
  self.assertIn('Game.rgssad:Data/Scripts.rxdata',result.stdout);self.assertIn('accepted by lunetile migrate as is',result.stdout)
  self.migrated_alike(project)

 def test_event_scripts_are_all_located_whatever_the_encoding(self):
  project=self.dir/'events';shutil.copytree(TEMPLATE,project)
  helper=self.dir/'events.rb';helper.write_text(rpg_declarations()+EVENT_SCRIPTS,encoding='utf-8')
  result=subprocess.run([str(RUBY),'--disable-gems',str(helper),str(project/'Data')],capture_output=True,text=True);self.assertEqual(result.returncode,0,result.stderr)
  expected=['4 event commands contain unreviewed Ruby code:','CommonEvents.rxdata common event 1 command 1 (Script)','Map001.rxdata event 7 page 1 command 2 (Script)','Map001.rxdata event 7 page 1 command 4 (Conditional Branch: Script)','Map001.rxdata event 7 page 1 move route command 1 (Move Route: Script)']
  for options in ([],['--data-encoding','CP949']):
   for run,script in ((self.python,['migrate_project.py']),(self.rust,['migrate'])):
    result=run(*script,project,self.dir/'refused',*options)
    self.assertNotEqual(result.returncode,0)
    lines=result.stderr.strip().splitlines();self.assertTrue(lines[0].endswith(expected[0]),lines[0])
    self.assertEqual(sorted(lines[1:]),sorted(expected[1:]))
    self.assertFalse((self.dir/'refused').exists())

 def test_update_replaces_only_the_runtime(self):
  result=self.rust('migrate',TEMPLATE,self.dir/'game');self.assertEqual(result.returncode,0,result.stderr)
  game=self.dir/'game';before=tree(game);(game/'Lunetile.dll').write_bytes(b'older build')
  result=self.rust('update',game);self.assertEqual(result.returncode,0,result.stderr);self.assertIn('Lunetile.dll updated',result.stdout)
  after=tree(game);changed={name for name in after if after[name]!=before.get(name)}
  self.assertEqual(changed,{'migration/manifest.json',*(name for name in after if name.startswith('migration/runtime-backup/'))})
  self.assertIn('already current',self.rust('update',game).stdout)
  refused=self.rust('update',TEMPLATE);self.assertEqual(refused.returncode,1);self.assertIn('not converted',refused.stderr)

 def test_migrate_refusals_match(self):
  below=self.custom_project(below_main=True)
  saves=self.dir/'saves';shutil.copytree(TEMPLATE,saves);(saves/'Saves').mkdir();(saves/'Saves/x.txt').write_text('x')
  (self.dir/'exists').mkdir()
  cases=[(TEMPLATE,self.dir/'exists',[]),(below,self.dir/'o1',['--custom-scripts']),(below,self.dir/'o2',[]),(saves,self.dir/'o3',[]),(TEMPLATE,self.dir/'o4',['--custom-scripts','--widescreen'])]
  for source,output,options in cases:
   with self.subTest(source=source.name,options=options):
    py=self.python('migrate_project.py',source,output,*options);rs=self.rust('migrate',source,output,*options)
    self.assertNotEqual(py.returncode,0);self.assertNotEqual(rs.returncode,0)
    self.assertEqual(rs.stderr.strip(),py.stderr.strip().splitlines()[-1])
    self.assertEqual(output.exists(),output.name=='exists')

if __name__=='__main__':unittest.main()
