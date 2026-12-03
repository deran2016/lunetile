"""Export an XP Scripts.rxdata to editable .rb files and import them back.

export writes one file per script plus _scripts.json (order, ids, names, hashes).
import rebuilds the script array from _scripts.json: entries may be edited, added,
removed, reordered or renamed. Both directions refuse to overwrite changes the
other side made since the last sync, unless --force is given.
"""
import argparse,hashlib,json,os,random,re,subprocess,sys,tempfile,zlib
from pathlib import Path
from rxdata import read,integer,string
from migrate_project import read_project_ini

INDEX='_scripts.json'
FORMAT='Lunetile scripts 1'
ENCODINGS=('UTF-8','CP949','CP932')
class SyncError(ValueError):pass
def sha(data):return hashlib.sha256(data).hexdigest()

def scripts_path(target,ini_encoding=None):
 """Accept the .rxdata file itself or a project folder (Game.ini Scripts= key)."""
 target=Path(target)
 if target.is_file():return target
 if not target.is_dir():raise SyncError(f'Not a project folder or script file: {target}')
 if (target/'Game.ini').is_file():
  ini,_=read_project_ini(target/'Game.ini',ini_encoding)
  section=next((name for name in ini.sections() if name.casefold()=='game'),None)
  value=ini.get(section,'Scripts',fallback=None) if section else None
  if value:
   path=(target/value.replace('\\','/')).resolve()
   if not path.is_relative_to(target.resolve()):raise SyncError('Game.ini Scripts path leaves the project folder')
   if path.is_file():return path
   raise SyncError(f'Game.ini Scripts file is missing: {value}')
 path=target/'Data/Scripts.rxdata'
 if not path.is_file():raise SyncError(f'No Data/Scripts.rxdata in {target}')
 return path

def file_name(position,name):
 # Windows-reserved characters and trailing dots/spaces are replaced; order prefix keeps names unique.
 safe=re.sub(r'[<>:"/\\|?*\x00-\x1f]','_',name).rstrip(' .') or 'untitled'
 return f'{position:03d}_{safe[:80]}.rb'

def decode(data,encoding,what):
 try:return data.decode(encoding)
 except UnicodeDecodeError as error:raise SyncError(f'{what}: invalid {encoding} bytes at offset {error.start}; pass --encoding') from error

def encode(text,encoding,what):
 try:return text.encode(encoding)
 except UnicodeEncodeError as error:raise SyncError(f'{what}: character {text[error.start]!r} is not representable in {encoding}') from error

def load_index(folder):
 path=folder/INDEX
 try:index=json.loads(path.read_text(encoding='utf-8'))
 except FileNotFoundError:raise SyncError(f'{path} not found; run export first') from None
 except json.JSONDecodeError as error:raise SyncError(f'{path}: {error}') from error
 if index.get('format')!=FORMAT:raise SyncError(f'{path}: unsupported format {index.get("format")!r}')
 if index.get('encoding') not in ENCODINGS:raise SyncError(f'{path}: unsupported encoding')
 if not isinstance(index.get('scripts'),list):raise SyncError(f'{path}: scripts must be a list')
 return index

def save_index(folder,index):
 (folder/INDEX).write_text(json.dumps(index,ensure_ascii=False,indent=1)+'\n',encoding='utf-8')

def edited_files(folder,index):
 """Script files whose bytes differ from the hash recorded at the last sync."""
 changed=[]
 for item in index['scripts']:
  path=folder/item['file']
  if not path.is_file() or sha(path.read_bytes())!=item.get('sha256'):changed.append(item['file'])
 return changed

def atomic_write(path,data):
 with tempfile.NamedTemporaryFile(dir=path.parent,prefix=path.name+'.',delete=False) as stream:
  stream.write(data);temporary=Path(stream.name)
 os.replace(temporary,path)

def export(target,folder,encoding='UTF-8',force=False,ini_encoding=None):
 if encoding not in ENCODINGS:raise SyncError('Unsupported encoding')
 source=scripts_path(target,ini_encoding);raw=source.read_bytes();entries=read(raw)
 folder=Path(folder)
 if folder.exists():
  if not folder.is_dir():raise SyncError(f'{folder} is not a folder')
  if (folder/INDEX).exists():
   old=load_index(folder);changed=edited_files(folder,old)
   if changed and not force:raise SyncError(f'{len(changed)} exported file(s) were edited and not imported, e.g. {changed[0]}; import first or pass --force')
   for item in old['scripts']:(folder/item['file']).unlink(missing_ok=True)
  elif any(folder.iterdir()):raise SyncError(f'{folder} is not empty and has no {INDEX}; refusing to mix files')
 folder.mkdir(parents=True,exist_ok=True)
 scripts=[]
 for position,entry in enumerate(entries):
  name=decode(entry.name,encoding,f'Script {position} name')
  body=entry.source();decode(body,encoding,f'Script {position} ({name})')
  # Bodies are written byte-for-byte when already UTF-8; other encodings are converted for editors.
  data=body if encoding=='UTF-8' else body.decode(encoding).encode('utf-8')
  path=folder/file_name(position,name);path.write_bytes(data)
  scripts.append({'id':entry.id,'name':name,'file':path.name,'sha256':sha(data)})
 index={'format':FORMAT,'encoding':encoding,'source':str(source.resolve()),'source_sha256':sha(raw),'scripts':scripts}
 save_index(folder,index)
 return index

def build(entries):
 """Fresh Marshal 4.8 Array of [Integer, String, String] with no shared references."""
 parts=[b'\x04\x08[',integer(len(entries))]
 for ident,name,compressed in entries:parts.append(b'['+integer(3)+b'i'+integer(ident)+string(name)+string(compressed))
 return b''.join(parts)

def editor_running():
 if os.name!='nt':return False
 try:output=subprocess.run(['tasklist','/FI','IMAGENAME eq RPGXP.exe','/NH'],capture_output=True,text=True,timeout=10).stdout
 except (OSError,subprocess.SubprocessError):return False
 return 'rpgxp.exe' in output.lower()

def import_(folder,target,force=False,ini_encoding=None,backup=True):
 folder=Path(folder);index=load_index(folder);encoding=index['encoding']
 destination=scripts_path(target,ini_encoding);raw=destination.read_bytes();entries=read(raw)
 if not force:
  if editor_running():raise SyncError('RPGXP.exe is running; it overwrites Scripts.rxdata on save. Close the editor first or pass --force')
  if sha(raw)!=index.get('source_sha256'):raise SyncError(f'{destination.name} changed since export (edited in RPG Maker?); export again or pass --force')
 old={entry.id:entry for entry in entries}
 used={item['id'] for item in index['scripts'] if isinstance(item.get('id'),int)}
 result=[];files=set();scripts=[]
 for position,item in enumerate(index['scripts']):
  if not isinstance(item,dict) or not isinstance(item.get('file'),str) or not isinstance(item.get('name'),str):raise SyncError(f'{INDEX} entry {position}: needs "file" and "name"')
  path=(folder/item['file'])
  if path.parent.resolve()!=folder.resolve():raise SyncError(f'{INDEX} entry {position}: file must sit in the export folder')
  if item['file'].casefold() in files:raise SyncError(f'{INDEX} entry {position}: {item["file"]} listed twice')
  files.add(item['file'].casefold())
  if not path.is_file():raise SyncError(f'{INDEX} entry {position}: {item["file"]} is missing')
  data=path.read_bytes()
  if data.startswith(b'\xef\xbb\xbf'):data=data[3:]
  text=decode(data,'utf-8',item['file'])
  body=data if encoding=='UTF-8' else encode(text,encoding,item['file'])
  ident=item.get('id')
  if ident is None:
   ident=random.randrange(100000000)
   while ident in used:ident=random.randrange(100000000)
   used.add(ident)
  elif not isinstance(ident,int) or isinstance(ident,bool) or not -0x80000000<=ident<=0x7fffffff:raise SyncError(f'{INDEX} entry {position}: id must be an int32')
  name=encode(item['name'],encoding,f'{INDEX} entry {position} name')
  previous=old.get(ident)
  # Unchanged bodies keep their original zlib stream so a no-op import is byte-identical.
  compressed=previous.compressed if previous and previous.source()==body else zlib.compress(body)
  result.append((ident,name,compressed))
  scripts.append({'id':ident,'name':item['name'],'file':item['file'],'sha256':sha(path.read_bytes())})
 if len({ident for ident,_,_ in result})!=len(result):raise SyncError(f'{INDEX}: duplicate script id')
 unchanged=[(entry.id,entry.name,entry.source()) for entry in entries]==[(i,n,zlib.decompress(c)) for i,n,c in result]
 data=raw if unchanged else build(result)
 parsed=read(data)
 if [(e.id,e.name,e.source()) for e in parsed]!=[(i,n,zlib.decompress(c)) for i,n,c in result]:raise SyncError('Rebuilt script archive does not read back identically')
 if not unchanged:
  if backup:(destination.with_name(destination.name+'.bak')).write_bytes(raw)
  atomic_write(destination,data)
 index.update(source=str(destination.resolve()),source_sha256=sha(data),scripts=scripts)
 save_index(folder,index)
 return {'changed':not unchanged,'count':len(result),'path':destination}

def main():
 ap=argparse.ArgumentParser(description=__doc__,formatter_class=argparse.RawDescriptionHelpFormatter)
 sub=ap.add_subparsers(dest='command',required=True)
 ex=sub.add_parser('export',help='Scripts.rxdata -> folder of .rb files')
 ex.add_argument('project',type=Path,help='Project folder or .rxdata file');ex.add_argument('folder',type=Path)
 ex.add_argument('--encoding',choices=ENCODINGS,default='UTF-8',help='Text encoding stored in the script archive (files are always written as UTF-8)')
 im=sub.add_parser('import',help='folder of .rb files -> Scripts.rxdata')
 im.add_argument('folder',type=Path);im.add_argument('project',type=Path,help='Project folder or .rxdata file')
 im.add_argument('--no-backup',action='store_true',help='Do not keep the previous archive as <name>.bak')
 for parser in (ex,im):
  parser.add_argument('--force',action='store_true',help='Overwrite changes the other side made since the last sync')
  parser.add_argument('--ini-encoding',choices=ENCODINGS,help='Encoding of a BOM-less non-ASCII Game.ini')
 a=ap.parse_args()
 try:
  if a.command=='export':
   index=export(a.project,a.folder,a.encoding,a.force,a.ini_encoding)
   print(f"{len(index['scripts'])} scripts exported to {a.folder}")
  else:
   result=import_(a.folder,a.project,a.force,a.ini_encoding,not a.no_backup)
   print(f"{result['count']} scripts {'written to' if result['changed'] else 'unchanged in'} {result['path']}")
 except (SyncError,OSError,ValueError) as error:ap.exit(1,f'Script sync stopped: {error}\n')

if __name__=='__main__':main()
