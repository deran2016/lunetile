"""`lunetile check`: script problems before migration."""
import hashlib,json,shutil,sys,tempfile,unittest,zlib
from pathlib import Path
from lunetile_cli import AVAILABLE,ROOT,SKIP_REASON,run
sys.path.insert(0,str(ROOT/'scripts'))
from rxdata import build,read

STOCK=read((ROOT/'template-xp/Data/Scripts.rxdata').read_bytes())

def file_name(position,name):return f'{position:03d}_{name}.rb'

def check(project,ruby=True):
 result=run('check',project,'--json',*([] if ruby else ['--no-ruby']))
 if result.returncode not in (0,1):raise AssertionError(result.stderr)
 return json.loads(result.stdout)

@unittest.skipUnless(AVAILABLE,SKIP_REASON)
class CheckScriptsBase(unittest.TestCase):
 def setUp(self):
  self.dir=Path(tempfile.mkdtemp());self.addCleanup(shutil.rmtree,self.dir)
  (self.dir/'Data').mkdir()
 def project(self,custom=(),edits=None,below_main=False):
  """Stock template with custom (name, source) entries above Main (or below it)."""
  items=[(entry.id,entry.name,entry.compressed) for entry in STOCK]
  for index,source in (edits or {}).items():items[index]=(items[index][0],items[index][1],zlib.compress(source))
  extra=[(1000+offset,name.encode(),zlib.compress(source)) for offset,(name,source) in enumerate(custom)]
  items=items+extra if below_main else items[:-1]+extra+items[-1:]
  (self.dir/'Data/Scripts.rxdata').write_bytes(build(items))
  return self.dir
 def codes(self,report,index=None):
  return [(row['line'],row['level'],row['code']) for row in report['findings'] if index is None or row['index']==index]

class ClassificationTests(CheckScriptsBase):
 def test_stock_template_is_clean(self):
  report=check(self.project(),ruby=False)
  self.assertEqual(report['counts'],{'stock':90,'custom':0,'edited-stock':0,'editor-fix':0})
  self.assertEqual(report['findings'],[])
  self.assertEqual(report['migration'],'accepted by lunetile migrate as is')
 def test_custom_scripts_need_the_custom_option(self):
  report=check(self.project([('My Menu',b'class Foo; end\n')]),ruby=False)
  self.assertEqual(report['counts']['custom'],1)
  self.assertIn('only with --custom-scripts',report['migration'])
 def test_custom_below_main_is_rejected(self):
  report=check(self.project([('Late',b'p 1\n')],below_main=True),ruby=False)
  self.assertIn('stay above Main',report['migration'])
 def test_edited_stock_is_reported_with_export_file_name(self):
  report=check(self.project(edits={3:STOCK[3].source()+b'\n# tweak\n'}),ruby=False)
  self.assertEqual(self.codes(report),[(1,'warning','edited-stock')])
  self.assertEqual(report['findings'][0]['file'],file_name(3,'Game_Variables'))
  self.assertIn('unreviewed source',report['migration'])
 def test_editor_fix_is_not_custom(self):
  report=check(self.project([('Lunetile fix',b'# Lunetile XP editor fix: x\n')]),ruby=False)
  self.assertEqual(report['counts']['editor-fix'],1);self.assertEqual(report['counts']['custom'],0)
 def test_converted_project_accepts_its_manifest_hashes(self):
  source=STOCK[3].source()+b'\n# adapted\n'
  project=self.project(edits={3:source})
  (project/'migration').mkdir()
  (project/'migration/manifest.json').write_text(json.dumps({'scripts':[{'name':'Game_Variables','source_sha256_after':hashlib.sha256(source).hexdigest()}]}))
  report=check(project,ruby=False)
  self.assertTrue(report['converted']);self.assertIsNone(report['migration'])
  self.assertEqual(report['counts']['edited-stock'],0)
 def test_project_is_not_modified(self):
  project=self.project([('Mine',b'p 1\n')]);before=(project/'Data/Scripts.rxdata').read_bytes()
  check(project,ruby=False)
  self.assertEqual((project/'Data/Scripts.rxdata').read_bytes(),before)
  self.assertEqual(sorted(path.name for path in project.rglob('*')),['Data','Scripts.rxdata'])

class RubyAnalysisTests(CheckScriptsBase):
 def analyze(self,source,name='Mine'):
  report=check(self.project([(name,source)]),ruby=True)
  return self.codes(report,len(STOCK)-1),report
 def test_ruby_18_constructs(self):
  codes,_=self.analyze(b'x = Fixnum\n$KCODE = "u"\na = ?a\nb = s[0].chr\nc = obj.type\nrequire "jcode"\nrequire "zlib"\n')
  self.assertEqual(codes,[(1,'info','removed-constant'),(2,'warning','kcode'),(3,'warning','char-literal'),(4,'warning','string-index'),(5,'warning','object-type'),(6,'error','removed-library'),(7,'info','require')])
 def test_patterns_in_strings_comments_and_arrays_are_ignored(self):
  codes,_=self.analyze(b'puts "Fixnum ?a s[0].chr" # Fixnum ?a\nif @parameters[2] == 0\nend\n')
  self.assertEqual(codes,[])
 def test_legacy_syntax(self):
  codes,_=self.analyze(b'unless $game_map.valid? (x, y)\nend\n')
  self.assertEqual(codes,[(1,'info','legacy-call')])
  codes,report=self.analyze(b'case 1\nwhen 1: p 2\nend\n')
  self.assertEqual(codes,[(2,'error','syntax')])
  self.assertIn("replace ':' with 'then'",report['findings'][0]['message'])
 def test_adapted_method_overrides(self):
  codes,report=self.analyze(b'class Window_Help < Window_Base\n  def initialize\n  end\nend\nclass Window_Message\n  alias old_update update\n  def update\n  end\nend\nmodule Foo\n  class Window_Help\n    def initialize; end\n  end\nend\nx = Graphics.frame_count\n')
  self.assertEqual(codes,[(2,'warning','overrides-adapted'),(7,'info','wraps-adapted'),(15,'warning','frame-counter')])
  self.assertIn('[widescreen]',report['findings'][0]['message'])
  self.assertIn('[120Hz]',report['findings'][1]['message'])
 def test_edited_stock_skips_override_and_frame_checks(self):
  source=STOCK[29].source()+b'\nx = Graphics.frame_count\nclass Window_Help\n  def initialize; end\nend\ny = Fixnum\n'
  report=check(self.project(edits={29:source}),ruby=True)
  self.assertEqual([code for _,_,code in self.codes(report,29)],['edited-stock','removed-constant'])
 def test_non_utf8_script(self):
  codes,_=self.analyze('p 1\n# 한글\n'.encode('cp949'))
  self.assertEqual(codes,[(2,'error','encoding')])
 def test_cli_exit_codes_and_json(self):
  project=self.project([('Mine',b'require "jcode"\n')])
  result=run('check',project,'--json')
  self.assertEqual(result.returncode,1,result.stderr)
  report=json.loads(result.stdout)
  self.assertEqual(report['totals'],{'error':1,'warning':0,'info':0})
  self.assertEqual(report['findings'][0]['file'],file_name(len(STOCK)-1,'Mine'))
  clean=run('check',ROOT/'template-xp')
  self.assertEqual(clean.returncode,0,clean.stderr);self.assertIn('0 errors, 0 warnings, 0 notes',clean.stdout)

class VXATests(CheckScriptsBase):
 def vxa(self,scripts=(),edit=None):
  from converted_game import SCRIPTS,project
  folder=project(self.dir/'vxa','vxa',scripts)
  if edit:
   items=[(entry.id,entry.name,zlib.compress(edit[1]) if entry.name==edit[0] else entry.compressed) for entry in read((folder/SCRIPTS['vxa']).read_bytes())]
   (folder/SCRIPTS['vxa']).write_bytes(build(items))
  return folder
 def test_stock_custom_and_edited(self):
  report=check(ROOT/'template-vxa')
  self.assertEqual(report['counts'],{'stock':126,'custom':0,'edited-stock':0,'editor-fix':0});self.assertEqual(report['findings'],[])
  self.assertEqual(report['migration'],'accepted by lunetile migrate as is')
  report=check(self.vxa([('Mine',b'class Mine; end\n'),('Vocab',b'module Vocab; X = 1; end\n'),('',b'p 1\n')]),ruby=False)
  self.assertEqual((report['counts']['custom'],report['counts']['edited-stock']),(3,0));self.assertIn('only with --custom-scripts',report['migration'])
 def test_edited_stock_is_refused(self):
  report=check(self.vxa(edit=(b'Vocab',b'module Vocab; end\n')),ruby=False)
  self.assertEqual(report['counts']['edited-stock'],1);self.assertIn('edited stock script',report['migration'])
 def test_ruby_19_meaning_is_not_questioned(self):
  report=check(self.vxa([('Mine',b"a = ?a\nb = s[0].chr\nclass Window_Help\n  def initialize(n = 2)\n  end\nend\nif Graphics.frame_count % 60 == 0\nend\n")]))
  self.assertEqual([(row['line'],row['code']) for row in report['findings']],[(7,'frame-counter')])

if __name__=='__main__':unittest.main()
