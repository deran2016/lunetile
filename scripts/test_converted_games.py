"""Convert template copies that hold a user script and event Ruby, then run the converted games."""
import argparse,json,os,subprocess,sys,time
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]
sys.path.insert(0,str(ROOT/'tests'))
from converted_game import DLL,RUBY,RUNTIME_BIN,project
from migrate_project import migrate
from runtime_validation import record_process

SIZES={'xp':{False:'640x480',True:'1280x720'},'vxa':{False:'544x416',True:'1280x720'}}

def play(game,expected,timeout=60):
 """Run a converted game whose user script checks itself and ends it."""
 environment=dict(os.environ,LUNETILE_TEST_BACKGROUND='1')
 process=subprocess.Popen([str(game/'Game.exe')],cwd=game,env=environment)
 try:
  deadline=time.monotonic()+timeout
  while process.poll() is None:
   if time.monotonic()>deadline:raise TimeoutError(f'Converted game did not end: {game}')
   time.sleep(.05)
 finally:
  if process.poll() is None:process.terminate();process.wait()
  record_process(game,process.pid)
 log=(game/'rgssxp.log').read_text(encoding='utf-8',errors='replace')
 result=game/'runtime-complete.txt'
 assert process.returncode==0 and result.is_file() and result.read_text()==expected and 'Ruby finalized' in log,(game,process.returncode,log[-2000:])
 return log

def main():
 ap=argparse.ArgumentParser(description=__doc__);ap.add_argument('output',type=Path);ap.add_argument('--engine',choices=('xp','vxa'),action='append')
 ap.add_argument('--runtime',type=Path,default=RUNTIME_BIN);a=ap.parse_args();out=a.output.resolve();out.mkdir(parents=True,exist_ok=False)
 reports=[]
 for engine in a.engine or DLL:
  source=project(out/f'{engine}-source',engine,[('Fixture',(ROOT/f'tests/runtime_converted_{engine}.rb').read_bytes())],events=True)
  for wide in (False,True):
   game=out/f"{engine}-{'wide-120' if wide else 'plain'}"
   migrate(source,game,a.runtime/DLL[engine],RUBY,engine=engine,widescreen=wide,high_refresh=wide,custom_scripts=True,event_scripts=True)
   log=play(game,'converted '+SIZES[engine][wide])
   reports.append({'engine':engine,'wide_120':wide,'log':log})
 (out/'summary.json').write_text(json.dumps(reports,indent=2),encoding='utf-8')
 print('Converted games with user scripts and event Ruby PASS')

if __name__=='__main__':main()
