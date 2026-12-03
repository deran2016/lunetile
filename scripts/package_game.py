"""Package a converted XP project into a ZIP for players, with license notices and an asset report.

Read-only for the project. Only game files are packed (launcher, Lunetile.dll, Game.ini,
Game.rgssad, Data, Graphics, Audio, Fonts); saves, logs, backups, migration records and
editor files stay out. Every graphic and sound the data and scripts name is looked up in
the project and in the RTPs Game.ini requires, so files players would miss show up before
release. The same input gives a byte-identical ZIP.
"""
import argparse,hashlib,json,os,re,subprocess,sys,tempfile,time,zipfile
from pathlib import Path
from migrate_project import ROOT,RUNTIME_BIN,ORIGINAL_DLL,ORIGINAL_EXE,MigrationError,check_ruby,detect_engine,read_project_ini,rpg_declarations,sha
from inspect_runtime import inspect
from rgssad import Archive
from rxdata import read

GRAPHICS=('.png','.jpg','.jpeg','.bmp')
AUDIO=('.ogg','.wav','.mp3','.wma','.mid','.midi')
# Folder -> extensions packed from it (any depth). Matches the runtime's lookup lists in graphics.rb/audio.rb.
FOLDERS={'data':('.rxdata',),'graphics':GRAPHICS,'audio':AUDIO,'fonts':('.ttf','.otf','.ttc')}
ROOT_FILES=('game.exe','game.ini','lunetile.dll','game.rgssad')
CACHE_FOLDERS={'animation':'Animations','autotile':'Autotiles','battleback':'Battlebacks','battler':'Battlers','character':'Characters','fog':'Fogs','gameover':'Gameovers','icon':'Icons','panorama':'Panoramas','picture':'Pictures','tileset':'Tilesets','title':'Titles','transition':'Transitions','windowskin':'Windowskins'}
CACHE_CALL=re.compile(r'RPG::Cache\.('+'|'.join(CACHE_FOLDERS)+r')\(\s*["\']([^"\'#{}]+)["\']')
PATH_LITERAL=re.compile(r'["\']((?:Graphics|Audio)/[^"\'#{}]+)["\']',re.I)
class PackageError(ValueError):pass

def file_sha(path):
 digest=hashlib.sha256()
 with path.open('rb') as stream:
  while chunk:=stream.read(1<<20):digest.update(chunk)
 return digest.hexdigest()

def exclusion_reason(relative):
 parts=[part.lower() for part in relative.parts];name=parts[-1]
 if parts[0]=='saves':return 'player saves and settings'
 if parts[0]=='migration':return 'migration record'
 if parts[0]=='.git':return 'version control'
 if name=='rgssxp.log':return 'runtime log'
 if re.search(r'\.bak\d*$',name):return 'backup'
 if '.tmp-' in name:return 'temporary save file'
 if name=='game.rxproj':return 'editor project file'
 if name in ('rgss104e.dll','rgss103j.dll','rgss102e.dll','rgss100j.dll'):return 'original engine DLL'
 return 'not a game file (add it with --include)'

def packed(relative):
 parts=[part.lower() for part in relative.parts]
 if len(parts)==1:return parts[0] in ROOT_FILES
 return parts[0] in FOLDERS and relative.suffix.lower() in FOLDERS[parts[0]] and (parts[0]!='data' or len(parts)==2)

def collect(project,includes):
 """(included relative paths, excluded [(path, reason)]). Links are refused, as in migration."""
 included=[];excluded=[];extra=set()
 for item in includes:
  path=(project/item).resolve()
  if not path.is_relative_to(project) or not path.exists():raise PackageError(f'--include {item}: not a path inside the project')
  extra.update(path.rglob('*') if path.is_dir() else [path])
 for item in sorted(project.rglob('*')):
  if item.is_symlink() or item.is_junction():raise PackageError(f'Project links require explicit review: {item.relative_to(project)}')
  if not item.is_file():continue
  relative=item.relative_to(project)
  if packed(relative) or item in extra:included.append(relative)
  else:excluded.append({'path':relative.as_posix(),'reason':exclusion_reason(relative)})
 return included,excluded

def check_project(project,ini_encoding):
 if detect_engine(project,'auto',ini_encoding)!='xp':raise PackageError('Only converted XP projects are supported')
 ini,_=read_project_ini(project/'Game.ini',ini_encoding)
 section=next((name for name in ini.sections() if name.casefold()=='game'),None)
 if not section or ini.get(section,'Library',fallback='').lower()!='lunetile.dll':raise PackageError('Game.ini does not select Lunetile.dll; convert the project with migrate_project.py first')
 if sha((project/'Game.exe').read_bytes())!=ORIGINAL_EXE:raise PackageError('Game.exe does not match the verified original launcher')
 dll=project/'Lunetile.dll'
 if not dll.is_file() or sha(dll.read_bytes())==ORIGINAL_DLL:raise PackageError('Lunetile.dll is missing or is the original RGSS DLL')
 inspect(dll)
 encoding=next((ini.get(name,'DataEncoding',fallback=None) for name in ini.sections() if name.casefold()=='rgssxp'),None) or 'UTF-8'
 scripts=ini.get(section,'Scripts',fallback='Data/Scripts.rxdata').replace('\\','/')
 rtp=[ini.get(section,key,fallback='').strip() for key in ('RTP1','RTP2','RTP3')]
 return {'encoding':encoding,'scripts':scripts,'rtp':[name for name in rtp if name]}

def rtp_path(name):
 if os.name!='nt':return None
 import winreg
 try:
  with winreg.OpenKey(winreg.HKEY_LOCAL_MACHINE,r'SOFTWARE\Enterbrain\RGSS\RTP',0,winreg.KEY_READ|winreg.KEY_WOW64_32KEY) as key:
   value,kind=winreg.QueryValueEx(key,name)
 except OSError:return None
 return Path(value) if kind in (winreg.REG_SZ,winreg.REG_EXPAND_SZ) and Path(value).is_dir() else None

def data_references(project,archive,settings,ruby):
 """[(folder, name, where)] from Data/*.rxdata (or the archive's data) via list_game_assets.rb."""
 check_ruby(ruby)
 with tempfile.TemporaryDirectory(prefix='lunetile-assets-') as directory:
  directory=Path(directory);data=directory/'data';data.mkdir()
  for path in (project/'Data').glob('*.rxdata') if (project/'Data').is_dir() else []:(data/path.name).write_bytes(path.read_bytes())
  # The runtime reads the archive before loose files, so archive data wins.
  if archive:
   for name in archive.entries:
    if name.startswith(b'data/') and name.endswith(b'.rxdata') and name.count(b'/')==1:(data/name[5:].decode('utf-8')).write_bytes(archive.read(name))
  helper=directory/'list-assets.rb'
  setup=f"module RGSSXP; DATA_ENCODING = {json.dumps(settings['encoding'])}; end\n"
  helper.write_text(rpg_declarations()+setup+(ROOT/'src/runtime/text.rb').read_text(encoding='utf-8')+'\n'+(ROOT/'scripts/list_game_assets.rb').read_text(encoding='utf-8'),encoding='utf-8')
  result=subprocess.run([str(ruby),'--disable-gems',str(helper),str(data)],capture_output=True,text=True,encoding='utf-8',errors='replace')
 if result.returncode:raise PackageError('Project data could not be read: '+result.stderr.strip())
 rows=[line.split('\t') for line in result.stdout.splitlines()]
 if any(len(row)!=3 for row in rows):raise PackageError('Unexpected asset list output')
 return [tuple(row) for row in rows]

def script_references(project,archive,settings):
 """Static asset paths in script string literals; computed paths cannot be seen."""
 path=project/settings['scripts']
 raw=path.read_bytes() if path.is_file() else archive.read(settings['scripts']) if archive and Archive.normalize(settings['scripts']) in archive.entries else None
 if raw is None:return []
 rows=[]
 for entry in read(raw):
  text=entry.source().decode('utf-8','replace');name=entry.name.decode('utf-8','replace')
  for number,line in enumerate(text.splitlines(),1):
   for kind,asset in CACHE_CALL.findall(line):rows.append(('Graphics/'+CACHE_FOLDERS[kind],asset,f'script {name} line {number}'))
   for literal in PATH_LITERAL.findall(line):
    folder,_,asset=literal.rpartition('/')
    if folder.count('/')==1 and asset:rows.append((folder,asset,f'script {name} line {number}'))
 return rows

def check_assets(project,files,archive,settings,references):
 """Resolve references like RGSSXP.resolve_file: project (and archive) first, then each RTP."""
 local={path.as_posix().lower():path for path in files}
 entries={name.decode('utf-8','replace'):None for name in archive.entries} if archive else {}
 rtps=[(name,rtp_path(name)) for name in settings['rtp']]
 used=set();found={}
 for folder,name,where in references:
  key=(folder,name)
  if key in found:found[key]['count']+=1;continue
  extensions=GRAPHICS if folder.lower().startswith('graphics') else AUDIO
  candidates=[f'{folder}/{name}'.replace('\\','/')]
  candidates+=[candidates[0]+extension for extension in extensions]
  status='missing';location=None
  for candidate in candidates:
   lower=candidate.lower()
   if lower in local:status='project';location=local[lower].as_posix();used.add(lower);break
   if lower in entries:status='project';location='Game.rgssad:'+candidate;break
  else:
   for rtp_name,base in rtps:
    hit=next((candidate for candidate in candidates if base and (base/candidate).is_file()),None)
    if hit:status='rtp';location=f'RTP {rtp_name}:{hit}';break
  found[key]={'folder':folder,'name':name,'status':status,'file':location,'first_use':where,'count':1}
 unused=[path.as_posix() for path in files if path.parts[0].lower() in ('graphics','audio') and path.as_posix().lower() not in used]
 return {'rtp':[{'name':name,'installed':str(base) if base else None} for name,base in rtps],
  'missing':[row for row in found.values() if row['status']=='missing'],
  'rtp_only':[row for row in found.values() if row['status']=='rtp'],
  'unused':unused,'referenced':len(found)}

def readme(project,assets):
 lines=[f'{project.name}','','Run Game.exe to play.','',
  'This game runs on Lunetile, an RPG Maker XP compatible runtime (Lunetile.dll).',
  'Lunetile is MIT licensed (LICENSE). Bundled third-party components keep their own licenses; see licenses/.',
  'The game\'s own data, graphics, audio and Game.exe are not covered by those licenses.']
 if assets and assets['rtp_only']:
  lines+=['','This game needs the RPG Maker XP RTP ('+', '.join(row['name'] for row in assets['rtp'])+') installed on this PC.']
 return ('\r\n'.join(lines)+'\r\n').encode('utf-8')

def zip_time():
 value=os.environ.get('SOURCE_DATE_EPOCH')
 stamp=time.gmtime(max(int(value),315532800)) if value else None
 return tuple(stamp[:6]) if stamp else (1980,1,1,0,0,0)

def write_zip(path,top,items):
 """items: [(archive name, Path or bytes)]. Sorted names, fixed times and attributes; verified after writing."""
 stamp=zip_time();hashes={}
 temporary=path.with_name(path.name+'.partial')
 if temporary.exists():raise PackageError(f'{temporary} exists; remove it first')
 try:
  with zipfile.ZipFile(temporary,'x') as output:
   for name,source in sorted(items,key=lambda item:item[0]):
    info=zipfile.ZipInfo(f'{top}/{name}',stamp);info.compress_type=zipfile.ZIP_DEFLATED;info.create_system=0;info.external_attr=0
    digest=hashlib.sha256()
    size=len(source) if isinstance(source,bytes) else source.stat().st_size
    with output.open(info,'w',force_zip64=size>=2**31) as stream:
     if isinstance(source,bytes):stream.write(source);digest.update(source)
     else:
      with source.open('rb') as reader:
       while chunk:=reader.read(1<<20):stream.write(chunk);digest.update(chunk)
    hashes[name]=digest.hexdigest()
  with zipfile.ZipFile(temporary) as result:
   if result.testzip():raise PackageError('ZIP checksum validation failed')
   for name,expected in hashes.items():
    digest=hashlib.sha256()
    with result.open(f'{top}/{name}') as stream:
     while chunk:=stream.read(1<<20):digest.update(chunk)
    if digest.hexdigest()!=expected:raise PackageError(f'ZIP content mismatch: {name}')
  os.replace(temporary,path)
 except BaseException:
  temporary.unlink(missing_ok=True);raise
 return hashes

def package(project,output,includes=(),name=None,ruby=None,ini_encoding=None):
 project=Path(project).resolve();output=Path(output).resolve()
 if not project.is_dir():raise PackageError('Project folder does not exist')
 if output.exists():raise PackageError('Output already exists; refusing to overwrite')
 if output.is_relative_to(project):raise PackageError('Write the ZIP outside the project folder')
 if output.suffix.lower()!='.zip':raise PackageError('Output must be a .zip file')
 settings=check_project(project,ini_encoding)
 files,excluded=collect(project,includes)
 before={path:file_sha(project/path) for path in files}
 archive=Archive(project/'Game.rgssad') if (project/'Game.rgssad').is_file() else None
 assets=None
 if ruby is not False:
  references=data_references(project,archive,settings,ruby or RUNTIME_BIN/'rgssxp-ruby.exe')+script_references(project,archive,settings)
  assets=check_assets(project,files,archive,settings,references)
 notices=[('LICENSE',ROOT/'LICENSE')]+[(f'licenses/{path.name}',path) for path in sorted((ROOT/'licenses').iterdir()) if path.is_file()]
 taken={path.as_posix().lower() for path in files}
 for target,_ in notices+[('README.txt',None)]:
  if target.lower() in taken:raise PackageError(f'Project file {target} collides with a packaged notice')
 items=[(path.as_posix(),project/path) for path in files]+notices+[('README.txt',readme(project,assets))]
 top=name or output.stem
 if not top or '/' in top or '\\' in top:raise PackageError('Invalid top folder name')
 hashes=write_zip(output,top,items)
 if {path:file_sha(project/path) for path in files}!=before:
  output.unlink();raise PackageError('Project files changed while packaging; ZIP removed')
 report={'format':'Lunetile game package 1','zip':str(output),'zip_sha256':file_sha(output),'top_folder':top,
  'included':[{'path':name,'sha256':digest} for name,digest in sorted(hashes.items())],'excluded':excluded,'assets':assets}
 Path(str(output)+'.report.json').write_text(json.dumps(report,ensure_ascii=False,indent=1)+'\n',encoding='utf-8')
 return report

def main():
 ap=argparse.ArgumentParser(description=__doc__,formatter_class=argparse.RawDescriptionHelpFormatter)
 ap.add_argument('project',type=Path,help='Converted XP project folder');ap.add_argument('output',type=Path,help='New .zip file (outside the project)')
 ap.add_argument('--include',action='append',default=[],metavar='PATH',help='Also pack this project file or folder (repeatable)')
 ap.add_argument('--name',help='Top folder inside the ZIP (default: ZIP file name)')
 ap.add_argument('--ruby',type=Path,help='Ruby 4.0.7 x86 helper (default: the runtime build rgssxp-ruby.exe)')
 ap.add_argument('--no-assets',action='store_true',help='Skip the asset check (no Ruby needed)')
 ap.add_argument('--ini-encoding',choices=('UTF-8','CP949','CP932'),help='Encoding of a BOM-less non-ASCII Game.ini')
 ap.add_argument('--strict',action='store_true',help='Exit 1 when referenced assets are missing')
 a=ap.parse_args()
 try:report=package(a.project,a.output,a.include,a.name,False if a.no_assets else a.ruby,a.ini_encoding)
 except (PackageError,MigrationError,OSError,ValueError) as error:ap.exit(2,f'Packaging stopped: {error}\n')
 assets=report['assets']
 print(f"{report['zip']}: {len(report['included'])} files, {len(report['excluded'])} left out (see {Path(report['zip']).name}.report.json)")
 reasons={}
 for row in report['excluded']:reasons[row['reason']]=reasons.get(row['reason'],0)+1
 for reason,count in sorted(reasons.items()):print(f'  left out: {count} x {reason}')
 if assets is None:print('Asset check skipped (--no-assets)')
 else:
  for row in assets['missing']:print(f"error: {row['folder']}/{row['name']} not found (first used by {row['first_use']}, {row['count']} uses)")
  if assets['rtp_only']:print(f"warning: {len(assets['rtp_only'])} assets come only from the RTP; players need "+', '.join(row['name'] for row in assets['rtp'])+' installed')
  for row in assets['rtp']:
   if not row['installed']:print(f"warning: RTP {row['name']} is not installed here; assets only it provides are reported missing")
  if assets['unused']:print(f"note: {len(assets['unused'])} graphics/audio files are not named by data or script literals (scripts may still build their names)")
  print(f"{assets['referenced']} assets referenced: {len(assets['missing'])} missing, {len(assets['rtp_only'])} RTP only")
 sys.exit(1 if a.strict and assets and assets['missing'] else 0)

if __name__=='__main__':main()
