"""Release assets, crate notices and the runtime download helper."""
import hashlib,http.server,json,os,re,shutil,subprocess,sys,tempfile,threading,unittest
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]
sys.path.insert(0,str(ROOT/'scripts'))
import collect_rust_notices,reuse_ci

WORKFLOW=(ROOT/'.github/workflows/release.yml').read_text(encoding='utf-8')

class ReleaseAssetTests(unittest.TestCase):
 def test_one_asset_list_drives_build_reuse_and_publish(self):
  names=json.loads((ROOT/'scripts/release_assets.json').read_text(encoding='utf-8'))
  self.assertEqual(len(names),len(set(names)))
  self.assertEqual(reuse_ci.ASSETS,set(names))
  self.assertEqual(WORKFLOW.count('scripts/release_assets.json'),2)
  # Every asset must be produced by the packaging step.
  for name in names:self.assertRegex(WORKFLOW,r'(dist|build)/'+re.escape(name))

 def test_notes_come_from_the_tagged_file(self):
  self.assertIn('docs/releases/$GITHUB_REF_NAME.md',WORKFLOW)
  self.assertIn('docs/releases/$RELEASE_TAG.md',WORKFLOW)
  self.assertIsNone(re.search(r'alpha\.\d',WORKFLOW))

class WorkflowTests(unittest.TestCase):
 FILES={path.name:path.read_text(encoding='utf-8') for path in (ROOT/'.github/workflows').glob('*.yml')}

 def test_actions_are_pinned_to_one_commit_each(self):
  pins={}
  for name,text in self.FILES.items():
   for action,ref in re.findall(r'uses: (actions/[\w-]+)[\w/-]*@(.+)',text):
    self.assertRegex(ref,r'^[0-9a-f]{40} # v\d+\.\d+\.\d+$',name);pins.setdefault(action,set()).add(ref)
  for action,refs in pins.items():self.assertEqual(len(refs),1,action)

 def test_pull_requests_get_no_secrets_or_write_access(self):
  for name,text in self.FILES.items():
   self.assertNotIn('pull_request_target',text)
   if 'pull_request:' in text:
    self.assertNotIn('secrets.',text);self.assertNotIn(': write',text)
    self.assertIn('permissions:\n  contents: read\n',text)

 def test_release_builds_never_restore_a_cache(self):
  self.assertIn('actions/cache/save@',WORKFLOW)
  self.assertIsNone(re.search(r'actions/cache(/restore)?@',WORKFLOW))

 def test_workflows_use_the_pinned_rust_toolchain(self):
  channel=re.search(r'channel = "([\d.]+)"',(ROOT/'tools/studio/rust-toolchain.toml').read_text()).group(1)
  for name in ('release.yml','checks.yml'):self.assertIn('RUSTUP_TOOLCHAIN: '+channel+'\n',self.FILES[name])

class RustNoticeTests(unittest.TestCase):
 def package(self,folder,license,**extra):return dict(name='sample',version='1.0.0',license=license,manifest_path=str(folder/'Cargo.toml'),source='registry',authors=['A'],**extra)

 def test_missing_text_uses_an_offered_standard_license_or_fails(self):
  with tempfile.TemporaryDirectory() as tmp:
   folder=Path(tmp)
   self.assertIn('Apache License',collect_rust_notices.notices(self.package(folder,'MIT OR Apache-2.0'))[0])
   with self.assertRaises(ValueError):collect_rust_notices.notices(self.package(folder,'MIT'))
   (folder/'LICENSE-MIT').write_text('Permission',encoding='utf-8')
   self.assertEqual(collect_rust_notices.notices(self.package(folder,'MIT')),['Permission'])

 @unittest.skipUnless(shutil.which('cargo'),'cargo is not installed')
 def test_committed_notices_match_the_lock_file(self):
  result=subprocess.run([sys.executable,'-X','utf8','-B',str(ROOT/'scripts/collect_rust_notices.py'),'--check'],capture_output=True,text=True,encoding='utf-8')
  self.assertEqual(result.returncode,0,result.stderr)

class Handler(http.server.BaseHTTPRequestHandler):
 def do_GET(self):
  self.server.hits.append(self.path)
  codes=self.server.codes;code=codes.pop(0) if codes else 200
  self.send_response(code);self.send_header('Content-Length',str(len(self.server.body)));self.end_headers();self.wfile.write(self.server.body)
 def log_message(self,*args):pass

SHELLS=[name for name in ('powershell','pwsh') if shutil.which(name)]

@unittest.skipUnless(SHELLS,'PowerShell is not installed')
class DownloadTests(unittest.TestCase):
 def setUp(self):
  self.server=http.server.ThreadingHTTPServer(('127.0.0.1',0),Handler);self.server.body=b'archive';self.server.hits=[];self.server.codes=[]
  threading.Thread(target=self.server.serve_forever,daemon=True).start()
  self.addCleanup(self.server.server_close);self.addCleanup(self.server.shutdown)
  self.temp=tempfile.TemporaryDirectory();self.addCleanup(self.temp.cleanup);self.folder=Path(self.temp.name)

 def run_shell(self,shell,command,env=None):
  script="$ErrorActionPreference='Stop'; . '"+str(ROOT/'scripts/runtime_build_tools.ps1')+"'; "+command
  return subprocess.run([shell,'-NoProfile','-ExecutionPolicy','Bypass','-Command',script],capture_output=True,text=True,encoding='utf-8',errors='replace',cwd=self.folder,env=env,timeout=60)

 def fetch(self,shell,name,codes,digest=None):
  self.server.codes[:]=codes;self.server.hits.clear();target=self.folder/name
  digest=digest or hashlib.sha256(self.server.body).hexdigest()
  return target,self.run_shell(shell,f"Get-VerifiedArchive -Uri 'http://127.0.0.1:{self.server.server_port}/a' -Path '{target}' -Sha256 '{digest}' -Attempts 3 -DelaySeconds 0")

 def test_transport_errors_retry_but_permanent_and_hash_errors_do_not(self):
  for shell in SHELLS:
   with self.subTest(shell=shell):
    target,result=self.fetch(shell,shell+'-retry',[503,502])
    self.assertEqual(result.returncode,0,result.stderr);self.assertEqual(target.read_bytes(),b'archive');self.assertEqual(len(self.server.hits),3)
    for codes,digest,hits in ([503]*3,None,3),([404],None,1),([],'0'*64,1):
     target,result=self.fetch(shell,shell+'-fail',codes,digest)
     self.assertNotEqual(result.returncode,0);self.assertEqual(len(self.server.hits),hits)
     self.assertEqual([p.name for p in self.folder.glob(shell+'-fail*')],[])

 @unittest.skipUnless('powershell' in SHELLS,'Windows PowerShell is not installed')
 def test_hash_works_when_powershell_7_modules_come_first(self):
  # PowerShell 7 -> Python -> Windows PowerShell inherits this module path, as on GitHub runners.
  module=self.folder/'modules/Microsoft.PowerShell.Utility';module.mkdir(parents=True)
  (module/'Microsoft.PowerShell.Utility.psd1').write_text("@{ModuleVersion='7.0.0.0';GUID='1DA87E53-152B-403E-98DC-74D7B4D63D59';CompatiblePSEditions=@('Core');PowerShellVersion='3.0';CmdletsToExport=@('Get-FileHash')}",encoding='utf-8')
  (self.folder/'a [1].bin').write_bytes(b'archive')
  env=dict(os.environ,PSModulePath=str(module.parent)+os.pathsep+os.environ.get('PSModulePath',''))
  broken=self.run_shell('powershell',"Get-FileHash -LiteralPath 'a [1].bin'",env)
  self.assertNotEqual(broken.returncode,0)
  result=self.run_shell('powershell',"Get-Sha256 'a [1].bin'",env)
  self.assertEqual(result.returncode,0,result.stderr);self.assertEqual(result.stdout.strip(),hashlib.sha256(b'archive').hexdigest())

 def test_corrupt_cache_is_refused_and_kept(self):
  target=self.folder/'cached';target.write_bytes(b'other')
  _,result=self.fetch(SHELLS[0],'cached',[])
  self.assertNotEqual(result.returncode,0);self.assertEqual(target.read_bytes(),b'other');self.assertEqual(self.server.hits,[])

 def test_failed_command_prints_the_end_of_its_log(self):
  for shell in SHELLS:
   with self.subTest(shell=shell):
    (self.folder/'fail.py').write_text("print('root cause');raise SystemExit(3)",encoding='utf-8')
    result=self.run_shell(shell,f"Invoke-Logged '{sys.executable}' @('fail.py') 'step.log'")
    self.assertNotEqual(result.returncode,0);self.assertIn('root cause',result.stdout)

if __name__=='__main__':unittest.main()
