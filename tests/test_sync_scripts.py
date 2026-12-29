"""`lunetile sync export|import`: Scripts.rxdata <-> folder of .rb files."""
import json,shutil,tempfile,unittest,zlib
from pathlib import Path
from lunetile_cli import AVAILABLE,ROOT,SKIP_REASON,run
import sys
sys.path.insert(0,str(ROOT/'scripts'))
from rxdata import read,integer,string

INDEX='_scripts.json'

def archive(scripts):
 raw=b'\x04\x08['+integer(len(scripts))
 for ident,name,body in scripts:raw+=b'['+integer(3)+b'i'+integer(ident)+string(name)+string(zlib.compress(body,9))
 return raw

@unittest.skipUnless(AVAILABLE,SKIP_REASON)
class SyncScriptsTests(unittest.TestCase):
 def setUp(self):
  self.dir=Path(tempfile.mkdtemp());self.addCleanup(shutil.rmtree,self.dir)
  self.project=self.dir/'project';(self.project/'Data').mkdir(parents=True)
  self.rx=self.project/'Data/Scripts.rxdata'
  self.rx.write_bytes(archive([(11,b'Game_Temp',b'class Game_Temp\r\nend\r\n'),(22,b'Main',b'begin\r\nend\r\n')]))
  self.out=self.dir/'scripts'
 def index(self):return json.loads((self.out/INDEX).read_text(encoding='utf-8'))
 def sync(self,*arguments,running=False):
  return run('sync',*arguments,env={'LUNETILE_EDITOR_RUNNING':'1' if running else '0'})
 def ok(self,*arguments):
  result=self.sync(*arguments);self.assertEqual(result.returncode,0,result.stderr);return result.stdout
 def refused(self,message,*arguments,running=False):
  result=self.sync(*arguments,running=running)
  self.assertEqual(result.returncode,1,result.stdout);self.assertRegex(result.stderr,message)
 def export(self,*options):return self.ok('export',self.project,self.out,*options)
 def import_(self,*options):return self.ok('import',self.out,self.project,*options)

 def test_noop_round_trip_is_byte_identical(self):
  before=self.rx.read_bytes();self.export()
  self.assertEqual((self.out/'000_Game_Temp.rb').read_bytes(),b'class Game_Temp\r\nend\r\n')
  self.assertIn('unchanged in',self.import_())
  self.assertEqual(self.rx.read_bytes(),before);self.assertFalse(self.rx.with_name('Scripts.rxdata.bak').exists())
 def test_template_round_trip_is_byte_identical(self):
  source=ROOT/'template-xp/Data/Scripts.rxdata'
  if not source.is_file():self.skipTest('template-xp not present')
  shutil.copy2(source,self.rx);before=self.rx.read_bytes()
  self.ok('export',self.rx,self.out);self.ok('import',self.out,self.rx)
  self.assertEqual(self.rx.read_bytes(),before)
 def test_vxa_archive_keeps_the_editor_format(self):
  project=self.dir/'vxa';(project/'Data').mkdir(parents=True);path=project/'Data/Scripts.rvdata2'
  original=(ROOT/'template-vxa/Data/Scripts.rvdata2').read_bytes();path.write_bytes(original);out=self.dir/'vxa-scripts'
  self.ok('export',project,out);self.ok('import',out,project);self.assertEqual(path.read_bytes(),original)
  main=next(item for item in out.glob('*_Main.rb'));main.write_bytes(main.read_bytes()+b'# edit\r\n')
  running=self.sync('import',out,project,running=True)
  self.assertNotEqual(running.returncode,0);self.assertIn('RPGVXAce.exe is running; it overwrites Scripts.rvdata2',running.stderr)
  self.ok('import',out,project)
  before,after=read(original),read(path.read_bytes())
  self.assertEqual([(entry.id,entry.name) for entry in before],[(entry.id,entry.name) for entry in after])
  # Every string stays marked as UTF-8, and untouched entries keep their bytes.
  self.assertEqual([entry.name for old,entry in zip(before,after) if old.raw!=entry.raw],[b'Main'])
 def test_edit_add_remove_reorder_rename(self):
  original=self.rx.read_bytes();self.export()
  (self.out/'000_Game_Temp.rb').write_bytes(b'class Game_Temp\r\n  X = 1\r\nend\r\n')
  (self.out/'new.rb').write_text('# added\n',encoding='utf-8')
  index=self.index();temp,main=index['scripts']
  index['scripts']=[{'name':'Added','file':'new.rb'},dict(temp,name='Temp renamed'),main]
  (self.out/INDEX).write_text(json.dumps(index),encoding='utf-8')
  self.assertIn('written to',self.import_())
  entries=read(self.rx.read_bytes())
  self.assertEqual([e.name for e in entries],[b'Added',b'Temp renamed',b'Main'])
  self.assertEqual(entries[1].id,11);self.assertEqual(entries[2].id,22)
  self.assertEqual(entries[1].source(),b'class Game_Temp\r\n  X = 1\r\nend\r\n')
  self.assertEqual(entries[2].compressed,read(original)[1].compressed)
  self.assertNotIn(entries[0].id,(11,22))
  self.assertEqual(self.rx.with_name('Scripts.rxdata.bak').read_bytes(),original)
  self.assertEqual(self.index()['scripts'][0]['id'],entries[0].id)
  self.assertIn('unchanged in',self.import_())
 def test_import_refuses_archive_changed_in_editor(self):
  self.export();self.rx.write_bytes(archive([(11,b'Game_Temp',b'edited in RPGXP')]))
  self.refused('changed since export','import',self.out,self.project)
  self.import_('--force')
  self.assertEqual([e.name for e in read(self.rx.read_bytes())],[b'Game_Temp',b'Main'])
 def test_import_refuses_while_editor_runs(self):
  self.export()
  self.refused('RPGXP.exe is running','import',self.out,self.project,running=True)
 def test_export_refuses_to_drop_unimported_edits(self):
  self.export();(self.out/'001_Main.rb').write_bytes(b'edited')
  self.refused('not imported','export',self.project,self.out)
  self.export('--force')
  self.assertEqual((self.out/'001_Main.rb').read_bytes(),b'begin\r\nend\r\n')
 def test_export_refuses_foreign_folder(self):
  self.out.mkdir();(self.out/'notes.txt').write_text('x')
  self.refused('not empty','export',self.project,self.out)
 def test_cp949_names_and_bodies_are_converted(self):
  self.rx.write_bytes(archive([(5,'전투'.encode('cp949'),'# 한글\n'.encode('cp949'))]))
  self.refused('--encoding','export',self.project,self.out)
  self.export('--encoding','CP949')
  self.assertEqual((self.out/'000_전투.rb').read_text(encoding='utf-8'),'# 한글\n')
  (self.out/'000_전투.rb').write_bytes('# 수정\n'.encode())
  self.import_()
  entry=read(self.rx.read_bytes())[0]
  self.assertEqual((entry.name,entry.source()),('전투'.encode('cp949'),'# 수정\n'.encode('cp949')))
 def test_cp949_rejects_unrepresentable_text(self):
  self.rx.write_bytes(archive([(5,b'A',b'x')]));self.export('--encoding','CP949')
  (self.out/'000_A.rb').write_text('# \U0001F600\n',encoding='utf-8')
  self.refused('not representable','import',self.out,self.project)
 def test_index_cannot_point_outside_folder_or_duplicate(self):
  self.export()
  for scripts,message in ([{'name':'x','file':'../evil.rb'}],'export folder'),([{'name':'a','file':'001_Main.rb'},{'name':'b','file':'001_main.rb'}],'twice'),([{'id':22,'name':'a','file':'000_Game_Temp.rb'},{'id':22,'name':'b','file':'001_Main.rb'}],'duplicate script id'):
   index=self.index();index['scripts']=scripts;(self.out/INDEX).write_text(json.dumps(index),encoding='utf-8')
   self.refused(message,'import',self.out,self.project)
 def test_game_ini_scripts_key_is_followed(self):
  converted=self.project/'Data/Scripts-RGSSXP.rxdata';converted.write_bytes(archive([(7,b'Only',b'x')]))
  (self.project/'Game.ini').write_text('[Game]\r\nScripts=Data\\Scripts-RGSSXP.rxdata\r\n',encoding='ascii')
  self.export();self.assertEqual(self.index()['scripts'][0]['name'],'Only')
  (self.project/'Game.ini').write_text('[Game]\r\nScripts=..\\outside.rxdata\r\n',encoding='ascii')
  self.refused('leaves the project','export',self.project,self.dir/'other')

if __name__=='__main__':unittest.main()
