"""Conversion of projects with Ruby code in event commands and with user scripts, for both engines."""
import json,shutil,tempfile,unittest
from pathlib import Path
from converted_game import DLL,READY,ROOT,RUBY,RUNTIME_BIN,SCRIPTS,items,project
from migrate_project import MigrationError,migrate
import migrate_vxa
from rxdata import build,read

PLACES={'xp':['Map001.rxdata event 7 page 1 command 1 (Script)','Map001.rxdata event 7 page 1 command 3 (Conditional Branch: Script)','Map001.rxdata event 7 page 1 command 4 (Script)','Map001.rxdata event 7 page 1 move route command 1 (Move Route: Script)']}
PLACES['vxa']=[row.replace('.rxdata','.rvdata2') for row in PLACES['xp'][:3]]+['Map001.rvdata2 event 7 page 1 command 7 (Control Variables: Script)','Map001.rvdata2 event 7 page 1 move route command 1 (Move Route: Script)']

@unittest.skipUnless(READY,'Built runtime is required')
class EventScriptTests(unittest.TestCase):
 def setUp(self):
  (ROOT/'build').mkdir(exist_ok=True)
  self.dir=Path(tempfile.mkdtemp(dir=ROOT/'build'));self.addCleanup(shutil.rmtree,self.dir)
 def convert(self,source,engine,name='out',**options):
  output=self.dir/name
  migrate(source,output,RUNTIME_BIN/DLL[engine],RUBY,engine=engine,**options)
  return output,json.loads((output/'migration/manifest.json').read_text(encoding='utf-8'))
 def test_event_code_is_refused_with_places_unless_allowed(self):
  for engine in DLL:
   with self.subTest(engine=engine):
    source=project(self.dir/engine,engine,events=True)
    with self.assertRaises(MigrationError) as raised:self.convert(source,engine,'refused')
    lines=str(raised.exception).strip().splitlines()
    self.assertTrue(lines[0].endswith(f'{len(PLACES[engine])} event commands contain unreviewed Ruby code:'),lines[0])
    self.assertEqual(sorted(lines[1:]),sorted(PLACES[engine]))
    self.assertFalse((self.dir/'refused').exists())
 def test_allowed_event_code_is_checked_and_kept(self):
  for engine in DLL:
   with self.subTest(engine=engine):
    source=project(self.dir/engine,engine,events=True)
    output,manifest=self.convert(source,engine,engine+'-out',event_scripts=True)
    self.assertEqual(manifest['event_scripts'],len(PLACES[engine]))
    for path in (source/'Data').iterdir():
     if path.name!=Path(SCRIPTS[engine]).name:self.assertEqual((output/'Data'/path.name).read_bytes(),path.read_bytes(),path.name)
    # Only XP needs Ruby 1.8 call syntax repaired while the game runs.
    changed=[row['name'] for row in manifest['scripts'] if any(edit.get('reason')=='event-script-syntax' for edit in row['changes'])]
    self.assertEqual(changed,['Game_Character 2','Interpreter 3','Interpreter 7'] if engine=='xp' else [])
    self.assertTrue((output/'migration/script-report.txt').is_file())
 def test_broken_event_code_stops_with_its_place(self):
  for engine in DLL:
   with self.subTest(engine=engine):
    source=project(self.dir/engine,engine,events=True,first='if true then (')
    with self.assertRaises(MigrationError) as raised:self.convert(source,engine,'broken',event_scripts=True)
    self.assertIn('1 event scripts cannot run on Ruby 4',str(raised.exception));self.assertIn(PLACES[engine][0],str(raised.exception))
    self.assertFalse((self.dir/'broken').exists())
 def test_event_code_is_never_run_by_the_conversion(self):
  for engine in DLL:
   with self.subTest(engine=engine):
    marker=self.dir/f'{engine}-ran.txt'
    source=project(self.dir/engine,engine,events=True,first=f"File.write('{marker.as_posix()}', 'x')")
    self.convert(source,engine,engine+'-out',event_scripts=True)
    self.assertFalse(marker.exists())
 def test_user_scripts_with_wide_and_high_refresh_are_reported(self):
  code={'xp':b'class Window_Help\n  def initialize\n    super(0, 0, 640, 64)\n  end\nend\nLIMIT = Graphics.frame_rate * 5\n','vxa':b'module DataManager\n  def self.save_game(index)\n    true\n  end\nend\nLIMIT = Graphics.frame_rate * 5\n'}
  for engine,first in (('xp','overrides-adapted'),('vxa','replaced-by-lunetile')):
   with self.subTest(engine=engine):
    source=project(self.dir/engine,engine,[('My Script',code[engine])])
    output,manifest=self.convert(source,engine,engine+'-out',custom_scripts=True,widescreen=True,high_refresh=True)
    self.assertEqual([(row['name'],row['code']) for row in manifest['custom_script_findings']],[('My Script',first),('My Script','frame-counter')])
    self.assertIn(first,(output/'migration/script-report.txt').read_text(encoding='utf-8'))
    _,plain=self.convert(source,engine,engine+'-plain',custom_scripts=True)
    self.assertEqual([row['code'] for row in plain['custom_script_findings']],['replaced-by-lunetile'] if engine=='vxa' else [])
    kept=[entry for entry in read((output/SCRIPTS[engine]).read_bytes()) if entry.name==b'My Script']
    self.assertEqual([entry.source() for entry in kept],[code[engine]])
 def test_default_output_has_no_new_records(self):
  for engine in DLL:
   with self.subTest(engine=engine):
    output,manifest=self.convert(ROOT/f'template-{engine}',engine,engine+'-out')
    self.assertFalse({'event_scripts','event_script_findings','custom_script_findings'}&set(manifest))
    self.assertFalse((output/'migration/script-report.txt').exists())

class VXACollectionTests(unittest.TestCase):
 def entries(self,edit):
  rows=items('vxa');edit(rows);return read(build(rows))
 def names(self,rows):return [row[1].decode() for row in rows]
 def test_user_scripts_between_materials_and_main_process(self):
  extra=(5,b'Mine',items('vxa')[2][2])
  def add(rows):rows.insert(self.names(rows).index('▼ Main Process'),extra)
  with self.assertRaisesRegex(MigrationError,'--custom-scripts'):migrate_vxa.transform(self.entries(add))
  replacements,mapping=migrate_vxa.transform(self.entries(add),custom_scripts=True)
  self.assertEqual([row['name'] for row in mapping if row.get('kind')=='custom'],['Mine'])
  self.assertEqual(list(replacements),[125])
 def test_deleted_placeholder_and_empty_entries_are_accepted(self):
  def edit(rows):
   place=self.names(rows).index('( Insert here )');rows[place:place+1]=[(7,b'',rows[0][2]),(8,'메모'.encode(),rows[0][2])]
  _,mapping=migrate_vxa.transform(self.entries(edit))
  self.assertFalse([row for row in mapping if row.get('kind')=='custom'])
 def test_edited_moved_or_missing_stock_is_refused(self):
  def edited(rows):rows[2]=(rows[2][0],rows[2][1],rows[3][2])
  def early(rows):rows.insert(4,(5,b'Mine',rows[2][2]))
  def missing(rows):del rows[10]
  def late(rows):rows.append((5,b'Mine',rows[2][2]))
  for edit,message in ((edited,'edited stock script'),(early,'belong in Materials'),(missing,'identity or order'),(late,'identity or order')):
   with self.subTest(edit=edit.__name__):
    with self.assertRaisesRegex(MigrationError,message):migrate_vxa.transform(self.entries(edit),custom_scripts=True)

if __name__=='__main__':unittest.main()
