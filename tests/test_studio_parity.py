"""`lunetile migrate` (tools/studio) must produce the same bytes as scripts/migrate_project.py.

migrate_project.py stays as the reference: the VX Ace path and the runtime verification
scripts still use it. Build the CLI first; see tests/lunetile_cli.py.
"""
import os,shutil,subprocess,sys,tempfile,unittest,zlib
from pathlib import Path
from lunetile_cli import AVAILABLE,CLI,ROOT
sys.path.insert(0,str(ROOT/'scripts'))
from rxdata import build,read
from migrate_project import RUNTIME_BIN

TEMPLATE=ROOT/'template-xp'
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
