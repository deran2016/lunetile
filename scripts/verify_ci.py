"""Verify build outputs and the supplied template launcher."""
import argparse,ast,json,re,subprocess,sys
from pathlib import Path
from inspect_runtime import inspect

ROOT=Path(__file__).resolve().parents[1]

# A CI build has every tool and binary, so only inputs that are deliberately not in Git may be missing.
ALLOWED_SKIPS=('Local MMO JSON database is excluded from Git','Local MMO particle database is excluded from Git','Local MMO skill database is excluded from Git')

def check_skips(log):
 """Reasons of skipped unit tests; raises when one is not on the allowed list."""
 reasons=[match.group(2) for match in re.finditer(r"\bskipped (['\"])(.*)\1\s*$",log,re.M)]
 count=sum(int(value) for value in re.findall(r'\bskipped=(\d+)',log))
 unexpected=sorted({reason for reason in reasons if reason not in ALLOWED_SKIPS})
 if unexpected:raise RuntimeError('Tests skipped in CI: '+'; '.join(unexpected))
 if count>len(reasons):raise RuntimeError(f'{count} tests skipped but only {len(reasons)} reasons found')
 return reasons

def verify(output,unit_only=False):
 output.mkdir(parents=True,exist_ok=False)
 report={'passed':False,'scope':'CI build and launcher checks; no full gameplay, rendering or audio acceptance','steps':[]}
 try:
  gate=json.loads((ROOT/'build/runtime-ruby-x86/patched-4.0.7/gate.json').read_text(encoding='utf-8-sig'))
  if gate.get('passed') is not True:raise ValueError('Ruby build gate did not pass')
  artifact=inspect(ROOT/'build/runtime-native/bin/Release/Lunetile.dll')
  report['runtime_sha256']=artifact['sha256']
  report['source_commit']=subprocess.check_output(['git','rev-parse','HEAD'],cwd=ROOT,text=True).strip()
  steps=[
   ('unit',[sys.executable,'-X','utf8','-B','-m','unittest','discover','-s','tests','-v']),
   ('interpreter',[str(ROOT/'build/runtime-native/bin/Release/rgssxp-ruby.exe'),'--disable-gems','tests/runtime_ruby.rb']),
   ('display-geometry',[str(ROOT/'build/runtime-native/bin/Release/display_geometry_test.exe')]),
   ('launcher',[sys.executable,'-X','utf8','-B','scripts/test_runtime.py','template-xp/Game.exe',str(ROOT/'build/runtime-native/bin/Release/Lunetile.dll'),str(output/'launcher-smoke')]),
   ('network',[sys.executable,'-X','utf8','-B','scripts/test_runtime_network.py',str(output/'network')]),
  ]
  if unit_only:
   steps=steps[:1];report['scope']='Unit tests only; no launcher, network, gameplay, rendering or audio checks'
  for name,command in steps:
   with (output/(name+'.log')).open('w',encoding='utf-8') as log:
    result=subprocess.run(command,cwd=ROOT,stdout=log,stderr=subprocess.STDOUT,timeout=480 if name=='network' else 300)
   report['steps'].append({'name':name,'exit_code':result.returncode})
   if result.returncode:raise RuntimeError(name+' failed; see '+str(output/(name+'.log')))
   if name=='unit':report['skipped_tests']=check_skips((output/'unit.log').read_text(encoding='utf-8',errors='replace'))
  if unit_only:
   report['passed']=True;return report
  report['launcher_skipped']=json.loads((output/'launcher-smoke/skipped.json').read_text(encoding='utf-8'))
  report['network_validation']=json.loads((output/'network/summary.json').read_text(encoding='utf-8'))
  if report['network_validation'].get('passed') is not True:raise RuntimeError('Network verification did not pass')
  report['refresh_validation']={'logic_rate':120,'scope':'Automated background rendering; successful DXGI submissions, not physical monitor scanout','samples':ast.literal_eval((output/'launcher-smoke/refresh/refresh-results.txt').read_text()),'timing_40':ast.literal_eval((output/'launcher-smoke/timing-40/timing-comparison.txt').read_text()),'timing_120':ast.literal_eval((output/'launcher-smoke/timing-120/timing-comparison.txt').read_text())}
  (output/'artifact.json').write_text(json.dumps(artifact,indent=2)+'\n',encoding='utf-8')
  report['passed']=True
 finally:
  (output/'summary.json').write_text(json.dumps(report,indent=2)+'\n',encoding='utf-8')
 return report

if __name__=='__main__':
 parser=argparse.ArgumentParser(description=__doc__)
 parser.add_argument('output',type=Path)
 parser.add_argument('--unit-only',action='store_true',help='pull request checks: unit tests against the built files')
 args=parser.parse_args()
 report=verify(args.output.resolve(),args.unit_only)
 print('CI checks PASS: '+report['scope'])
