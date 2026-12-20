import io,json,subprocess,sys,tempfile,unittest
from pathlib import Path
from unittest.mock import patch
from types import SimpleNamespace
sys.path.insert(0,str(Path(__file__).resolve().parents[1]/'scripts'))
import verify_ci

class CIVerificationTests(unittest.TestCase):
 def setUp(self):
  root=Path(__file__).resolve().parents[1]/'build/test-ci'
  root.mkdir(parents=True,exist_ok=True)
  self.temporary=tempfile.TemporaryDirectory(dir=root)
  self.addCleanup(self.temporary.cleanup)
  self.root=Path(self.temporary.name)
  self.output=self.root/'verification'
  gate=self.root/'build/runtime-ruby-x86/patched-4.0.7/gate.json'
  gate.parent.mkdir(parents=True)
  gate.write_text('{"passed":true}',encoding='utf-8')
  self.gate=gate

 def run_checks(self,codes,**options):
  results=iter(codes)
  def run(command,**kwargs):
   code=next(results)
   if 'scripts/test_runtime.py' in command and code==0:
    folder=self.output/'launcher-smoke';folder.mkdir()
    (folder/'skipped.json').write_text('[]')
    for name,filename,value in [('refresh','refresh-results.txt','[[60,2.0,[120,120,0,0]]]'),('timing-40','timing-comparison.txt','[8,14,8,20,6,100,80,40]'),('timing-120','timing-comparison.txt','[24,42,24,60,18,100,80,40]')]:
     (folder/name).mkdir();(folder/name/filename).write_text(value)
   if 'scripts/test_runtime_network.py' in command and code==0:
    folder=self.output/'network';folder.mkdir();(folder/'summary.json').write_text('{"passed":true,"trusted_tls_test":true}')
   return SimpleNamespace(returncode=code)
  with patch.object(verify_ci,'ROOT',self.root),patch.object(verify_ci,'inspect',return_value={'sha256':'abc'}),patch.object(verify_ci.subprocess,'check_output',return_value='commit\n'),patch.object(verify_ci.subprocess,'run',side_effect=run):
   return verify_ci.verify(self.output,**options)

 def test_success_records_scope_and_binary_identity(self):
  report=self.run_checks([0,0,0,0,0])
  self.assertTrue(report['passed'])
  self.assertEqual(report['runtime_sha256'],'abc')
  self.assertIn('no full gameplay',report['scope'])
  self.assertEqual(len(report['steps']),5)
  self.assertTrue(report['network_validation']['trusted_tls_test'])

 def test_unit_only_report_names_its_smaller_scope(self):
  report=self.run_checks([0],unit_only=True)
  self.assertTrue(report['passed']);self.assertEqual([s['name'] for s in report['steps']],['unit'])
  self.assertIn('Unit tests only',report['scope']);self.assertNotIn('network_validation',report)

 def test_only_reviewed_skips_are_accepted(self):
  allowed=verify_ci.ALLOWED_SKIPS[0]
  log=f"test_a (x.Y.test_a) ... skipped '{allowed}'\ntest_b (x.Y.test_b) ... ok\n\nOK (skipped=1)\n"
  self.assertEqual(verify_ci.check_skips(log),[allowed])
  self.assertEqual(verify_ci.check_skips('OK\n'),[])
  with self.assertRaisesRegex(RuntimeError,'not built'):verify_ci.check_skips(log.replace(allowed,'lunetile CLI not built'))
  with self.assertRaisesRegex(RuntimeError,'2 tests skipped'):verify_ci.check_skips(log.replace('skipped=1','skipped=2'))

 def test_failing_tests_are_named_on_github(self):
  (self.root/'test_sample.py').write_text("import unittest\nclass S(unittest.TestCase):\n def test_bad(self):self.assertEqual('50%',2)\n def test_worse(self):raise ValueError('second')\n def test_good(self):pass\n",encoding='utf-8')
  log=subprocess.run([sys.executable,'-B','-m','unittest','-v','test_sample'],cwd=self.root,capture_output=True,text=True).stderr
  found=verify_ci.failures(log);self.assertEqual(len(found),2)
  self.assertIn('ValueError: second',found[0]);self.assertIn('test_bad',found[1]);self.assertIn("'50%' != 2",found[1]);self.assertNotIn('Ran 3',found[1])
  self.assertEqual(verify_ci.failures('no sections\n'),['no sections'])
  for active in ('true',''):
   with patch.dict(verify_ci.os.environ,GITHUB_ACTIONS=active),patch('sys.stdout',io.StringIO()) as printed:verify_ci.show_failures('unit',log)
   notes=[line for line in printed.getvalue().splitlines() if line.startswith('::error')]
   self.assertEqual(len(notes),2 if active else 0);self.assertTrue(all('50%25' in note for note in notes[1:]))

 def test_failed_check_never_produces_passed_report(self):
  with self.assertRaises(RuntimeError):self.run_checks([1])
  self.assertFalse(json.loads((self.output/'summary.json').read_text())['passed'])

 def test_failed_ruby_gate_is_rejected(self):
  self.gate.write_text('{"passed":false}',encoding='utf-8')
  with self.assertRaises(ValueError):self.run_checks([])
  self.assertFalse(json.loads((self.output/'summary.json').read_text())['passed'])

 def test_existing_output_is_not_overwritten(self):
  self.output.mkdir()
  marker=self.output/'summary.json'
  marker.write_text('preserve',encoding='utf-8')
  with self.assertRaises(FileExistsError):self.run_checks([])
  self.assertEqual(marker.read_text(),'preserve')
