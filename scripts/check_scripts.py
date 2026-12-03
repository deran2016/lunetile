"""Report Ruby 4 and Lunetile profile problems in an XP project's scripts before migration.

Read-only: the project and its script archive are never changed. Stock scripts are
identified by name and reviewed source hash; every other script is checked by
scripts/check_scripts.rb under the runtime's own Ruby 4. Report paths match the
files written by sync_scripts.py export.
"""
import argparse,json,subprocess,sys,tempfile
from pathlib import Path
from rxdata import read
from migrate_project import ROOT,RUNTIME_BIN,MigrationError,check_ruby,sha,strip_legacy_pacing,transform
from sync_scripts import SyncError,file_name,scripts_path

ANALYZER=Path(__file__).with_name('check_scripts.rb')
COMPAT=ROOT/'src/runtime/script_compat.rb'
EDITOR_FIX=b'# Lunetile XP editor fix:'
LEVELS=('error','warning','info')

def stock_hashes(project):
 """Accepted source hashes per stock name: reviewed originals plus this project's own migration output."""
 baseline=json.loads((ROOT/'src/runtime/stock_scripts.json').read_text(encoding='utf-8'))['scripts']
 accepted={row['name']:{row['source_sha256']} for row in baseline}
 manifest=project/'migration/manifest.json'
 if manifest.is_file():
  for row in json.loads(manifest.read_text(encoding='utf-8')).get('scripts',[]):
   if row.get('name') in accepted and row.get('kind')!='custom':accepted[row['name']].add(row.get('source_sha256_after'))
 return accepted,manifest.is_file()

def classify(entries,accepted):
 """stock, edited-stock, custom or editor-fix per entry."""
 legacy=json.loads((ROOT/'src/runtime/legacy_pacing.json').read_text(encoding='utf-8'))
 kinds=[]
 for entry in entries:
  source=entry.source();name=entry.name.decode('utf-8','replace')
  if source.startswith(EDITOR_FIX):kinds.append('editor-fix')
  elif name not in accepted:kinds.append('custom')
  elif sha(source) in accepted[name]:kinds.append('stock')
  elif name=='Main' and any(strip_legacy_pacing(source.decode('utf-8','replace'),known,legacy,separate) for known in accepted[name] for separate in (False,True)):kinds.append('stock')
  else:kinds.append('edited-stock')
 return kinds

def migration_verdict(entries):
 try:transform(entries);return 'accepted by migrate_project.py as is'
 except MigrationError as default:
  try:transform(entries,custom_scripts=True)
  except MigrationError as error:return f'rejected by migrate_project.py: {error}'
  return 'accepted by migrate_project.py only with --custom-scripts (not combinable with --widescreen/--high-refresh)'

def analyze(entries,kinds,ruby):
 """Findings from the Ruby 4 analyzer for custom and edited stock scripts."""
 findings=[]
 with tempfile.TemporaryDirectory(prefix='lunetile-check-') as directory:
  arguments=[]
  for index,(entry,kind) in enumerate(zip(entries,kinds)):
   if kind not in ('custom','edited-stock'):continue
   source=entry.source()
   try:source.decode('utf-8')
   except UnicodeDecodeError as error:
    findings.append({'index':index,'line':source[:error.start].count(b'\n')+1,'level':'error','code':'encoding','message':'Script text is not UTF-8; the runtime refuses to load it (re-save the text as UTF-8)'})
    continue
   path=Path(directory)/f'{index:03d}.rb';path.write_bytes(source)
   arguments.append(('stock:' if kind=='edited-stock' else '')+str(path))
  if not arguments:return findings
  check_ruby(ruby)
  result=subprocess.run([str(ruby),'--disable-gems',str(ANALYZER),str(COMPAT),*arguments],capture_output=True,text=True,encoding='utf-8',errors='replace')
  if result.returncode:raise MigrationError('Ruby script analyzer failed: '+(result.stderr or result.stdout).strip())
 for row in result.stdout.splitlines():
  parts=row.split('\t')
  if len(parts)!=5 or parts[2] not in LEVELS:raise MigrationError('Unexpected analyzer output: '+row)
  findings.append({'index':int(parts[0].removesuffix('.rb')),'line':int(parts[1]),'level':parts[2],'code':parts[3],'message':parts[4]})
 return findings

def check(target,ruby=None,ini_encoding=None):
 path=scripts_path(target,ini_encoding)
 project=Path(target) if Path(target).is_dir() else path.parent.parent
 entries=read(path.read_bytes())
 accepted,converted=stock_hashes(project)
 kinds=classify(entries,accepted)
 names=[entry.name.decode('utf-8','replace') for entry in entries]
 findings=[]
 for index,kind in enumerate(kinds):
  if kind=='edited-stock':findings.append({'index':index,'line':1,'level':'warning','code':'edited-stock','message':'Stock script differs from the reviewed source; migration refuses edited stock scripts (move changes into a custom script above Main)'})
 findings+=[] if ruby is False else analyze(entries,kinds,ruby or RUNTIME_BIN/'rgssxp-ruby.exe')
 for finding in findings:
  finding['script']=names[finding['index']];finding['file']=file_name(finding['index'],names[finding['index']])
 findings.sort(key=lambda row:(row['index'],row['line'],LEVELS.index(row['level'])))
 counts={kind:kinds.count(kind) for kind in ('stock','custom','edited-stock','editor-fix')}
 return {'scripts_path':str(path),'converted':converted,'counts':counts,'migration':None if converted else migration_verdict(entries),'ruby_checked':ruby is not False,'findings':findings}

def main():
 ap=argparse.ArgumentParser(description=__doc__,formatter_class=argparse.RawDescriptionHelpFormatter)
 ap.add_argument('project',type=Path,help='Project folder or .rxdata script archive')
 ap.add_argument('--ruby',type=Path,help='Ruby 4.0.7 x86 helper (default: the runtime build rgssxp-ruby.exe)')
 ap.add_argument('--no-ruby',action='store_true',help='Skip the Ruby 4 analysis; only identify stock, edited and custom scripts')
 ap.add_argument('--ini-encoding',choices=('UTF-8','CP949','CP932'),help='Encoding of a BOM-less non-ASCII Game.ini')
 ap.add_argument('--json',action='store_true',help='Print the report as JSON')
 a=ap.parse_args()
 try:report=check(a.project,False if a.no_ruby else a.ruby,a.ini_encoding)
 except (SyncError,MigrationError,OSError,ValueError) as error:ap.exit(2,f'Script check stopped: {error}\n')
 totals={level:sum(row['level']==level for row in report['findings']) for level in LEVELS}
 if a.json:print(json.dumps(report|{'totals':totals},ensure_ascii=False,indent=1))
 else:
  counts=report['counts']
  print(f"{report['scripts_path']}: {sum(counts.values())} scripts ({counts['stock']} stock, {counts['custom']} custom, {counts['edited-stock']} edited stock{', converted project' if report['converted'] else ''})")
  for row in report['findings']:print(f"{row['file']}:{row['line']}: {row['level']} [{row['code']}] {row['message']}")
  if report['migration']:print('Migration: '+report['migration'])
  if not report['ruby_checked']:print('Ruby 4 analysis skipped (--no-ruby)')
  print(f"{totals['error']} errors, {totals['warning']} warnings, {totals['info']} notes")
 sys.exit(1 if totals['error'] else 0)

if __name__=='__main__':main()
