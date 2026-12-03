import json,shutil,sys,tempfile,unittest,zlib
from pathlib import Path
from unittest import mock
ROOT=Path(__file__).resolve().parents[1]
sys.path.insert(0,str(ROOT/'scripts'))
import sync_scripts
from sync_scripts import export,import_,SyncError,INDEX
from rxdata import read,integer,string

def archive(scripts):
 raw=b'\x04\x08['+integer(len(scripts))
 for ident,name,body in scripts:raw+=b'['+integer(3)+b'i'+integer(ident)+string(name)+string(zlib.compress(body,9))
 return raw

class SyncScriptsTests(unittest.TestCase):
 def setUp(self):
  self.dir=Path(tempfile.mkdtemp());self.addCleanup(shutil.rmtree,self.dir)
  patcher=mock.patch.object(sync_scripts,'editor_running',return_value=False);patcher.start();self.addCleanup(patcher.stop)
  self.project=self.dir/'project';(self.project/'Data').mkdir(parents=True)
  self.rx=self.project/'Data/Scripts.rxdata'
  self.rx.write_bytes(archive([(11,b'Game_Temp',b'class Game_Temp\r\nend\r\n'),(22,b'Main',b'begin\r\nend\r\n')]))
  self.out=self.dir/'scripts'
 def index(self):return json.loads((self.out/INDEX).read_text(encoding='utf-8'))

 def test_noop_round_trip_is_byte_identical(self):
  before=self.rx.read_bytes();export(self.project,self.out)
  self.assertEqual((self.out/'000_Game_Temp.rb').read_bytes(),b'class Game_Temp\r\nend\r\n')
  self.assertFalse(import_(self.out,self.project)['changed'])
  self.assertEqual(self.rx.read_bytes(),before);self.assertFalse(self.rx.with_name('Scripts.rxdata.bak').exists())
 def test_template_round_trip_is_byte_identical(self):
  source=ROOT/'template-xp/Data/Scripts.rxdata'
  if not source.is_file():self.skipTest('template-xp not present')
  shutil.copy2(source,self.rx);before=self.rx.read_bytes()
  export(self.rx,self.out);import_(self.out,self.rx)
  self.assertEqual(self.rx.read_bytes(),before)
 def test_edit_add_remove_reorder_rename(self):
  original=self.rx.read_bytes();export(self.project,self.out)
  (self.out/'000_Game_Temp.rb').write_bytes(b'class Game_Temp\r\n  X = 1\r\nend\r\n')
  (self.out/'new.rb').write_text('# added\n',encoding='utf-8')
  index=self.index();temp,main=index['scripts']
  index['scripts']=[{'name':'Added','file':'new.rb'},dict(temp,name='Temp renamed'),main]
  (self.out/INDEX).write_text(json.dumps(index),encoding='utf-8')
  self.assertTrue(import_(self.out,self.project)['changed'])
  entries=read(self.rx.read_bytes())
  self.assertEqual([e.name for e in entries],[b'Added',b'Temp renamed',b'Main'])
  self.assertEqual(entries[1].id,11);self.assertEqual(entries[2].id,22)
  self.assertEqual(entries[1].source(),b'class Game_Temp\r\n  X = 1\r\nend\r\n')
  self.assertEqual(entries[2].compressed,read(original)[1].compressed)
  self.assertNotIn(entries[0].id,(11,22))
  self.assertEqual(self.rx.with_name('Scripts.rxdata.bak').read_bytes(),original)
  self.assertEqual(self.index()['scripts'][0]['id'],entries[0].id)
  self.assertFalse(import_(self.out,self.project)['changed'])
 def test_import_refuses_archive_changed_in_editor(self):
  export(self.project,self.out);self.rx.write_bytes(archive([(11,b'Game_Temp',b'edited in RPGXP')]))
  with self.assertRaisesRegex(SyncError,'changed since export'):import_(self.out,self.project)
  import_(self.out,self.project,force=True)
  self.assertEqual([e.name for e in read(self.rx.read_bytes())],[b'Game_Temp',b'Main'])
 def test_import_refuses_while_editor_runs(self):
  export(self.project,self.out)
  with mock.patch.object(sync_scripts,'editor_running',return_value=True):
   with self.assertRaisesRegex(SyncError,'RPGXP.exe is running'):import_(self.out,self.project)
 def test_export_refuses_to_drop_unimported_edits(self):
  export(self.project,self.out);(self.out/'001_Main.rb').write_bytes(b'edited')
  with self.assertRaisesRegex(SyncError,'not imported'):export(self.project,self.out)
  export(self.project,self.out,force=True)
  self.assertEqual((self.out/'001_Main.rb').read_bytes(),b'begin\r\nend\r\n')
 def test_export_refuses_foreign_folder(self):
  self.out.mkdir();(self.out/'notes.txt').write_text('x')
  with self.assertRaisesRegex(SyncError,'not empty'):export(self.project,self.out)
 def test_cp949_names_and_bodies_are_converted(self):
  self.rx.write_bytes(archive([(5,'전투'.encode('cp949'),'# 한글\n'.encode('cp949'))]))
  with self.assertRaisesRegex(SyncError,'--encoding'):export(self.project,self.out)
  export(self.project,self.out,'CP949')
  self.assertEqual((self.out/'000_전투.rb').read_text(encoding='utf-8'),'# 한글\n')
  (self.out/'000_전투.rb').write_bytes('# 수정\n'.encode())
  import_(self.out,self.project)
  entry=read(self.rx.read_bytes())[0]
  self.assertEqual((entry.name,entry.source()),('전투'.encode('cp949'),'# 수정\n'.encode('cp949')))
 def test_cp949_rejects_unrepresentable_text(self):
  self.rx.write_bytes(archive([(5,b'A',b'x')]));export(self.project,self.out,'CP949')
  (self.out/'000_A.rb').write_text('# \U0001F600\n',encoding='utf-8')
  with self.assertRaisesRegex(SyncError,'not representable'):import_(self.out,self.project)
 def test_index_cannot_point_outside_folder_or_duplicate(self):
  export(self.project,self.out)
  for scripts,message in ([{'name':'x','file':'../evil.rb'}],'export folder'),([{'name':'a','file':'001_Main.rb'},{'name':'b','file':'001_main.rb'}],'twice'),([{'id':22,'name':'a','file':'000_Game_Temp.rb'},{'id':22,'name':'b','file':'001_Main.rb'}],'duplicate script id'):
   index=self.index();index['scripts']=scripts;(self.out/INDEX).write_text(json.dumps(index),encoding='utf-8')
   with self.assertRaisesRegex(SyncError,message):import_(self.out,self.project)
 def test_game_ini_scripts_key_is_followed(self):
  converted=self.project/'Data/Scripts-RGSSXP.rxdata';converted.write_bytes(archive([(7,b'Only',b'x')]))
  (self.project/'Game.ini').write_text('[Game]\r\nScripts=Data\\Scripts-RGSSXP.rxdata\r\n',encoding='ascii')
  self.assertEqual(export(self.project,self.out)['scripts'][0]['name'],'Only')
  (self.project/'Game.ini').write_text('[Game]\r\nScripts=..\\outside.rxdata\r\n',encoding='ascii')
  with self.assertRaisesRegex(SyncError,'leaves the project'):sync_scripts.scripts_path(self.project)

if __name__=='__main__':unittest.main()
