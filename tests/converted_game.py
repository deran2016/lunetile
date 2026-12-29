"""Copies of the template projects with a user script and event Ruby, for conversion tests."""
import shutil,subprocess,sys,zlib
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]
sys.path.insert(0,str(ROOT/'scripts'))
import migrate_vxa
from rxdata import build,read
from migrate_project import RUNTIME_BIN,rpg_declarations

RUBY=RUNTIME_BIN/'rgssxp-ruby.exe'
DLL={'xp':'Lunetile.dll','vxa':'LunetileVXA.dll'}
SCRIPTS={'xp':'Data/Scripts.rxdata','vxa':'Data/Scripts.rvdata2'}
READY=RUBY.is_file() and all((RUNTIME_BIN/name).is_file() for name in DLL.values())

def items(engine):
 return [(entry.id,entry.name,entry.compressed) for entry in read((ROOT/f'template-{engine}'/SCRIPTS[engine]).read_bytes())]

def project(folder,engine,scripts=(),events=False,first=None):
 """Copy a template; scripts are (name, source) user scripts at the place each editor offers for them."""
 shutil.copytree(ROOT/f'template-{engine}',folder)
 if scripts:
  rows=items(engine)
  place=next(index for index,row in enumerate(rows) if row[1]==('▼ Main Process'.encode() if engine=='vxa' else b'Main'))
  extra=[(1000+index,name.encode(),zlib.compress(source)) for index,(name,source) in enumerate(scripts)]
  (folder/SCRIPTS[engine]).write_bytes(build(rows[:place]+extra+rows[place:]))
 if events:
  helper=folder.with_name(folder.name+'-events.rb')
  helper.write_text((migrate_vxa.declarations() if engine=='vxa' else rpg_declarations())+'\n'+(ROOT/'tests/event_script_fixture.rb').read_text(encoding='utf-8'),encoding='utf-8')
  subprocess.run([str(RUBY),'--disable-gems',str(helper),str(folder/'Data'),*([first] if first else [])],check=True,capture_output=True)
  helper.unlink()
 return folder
