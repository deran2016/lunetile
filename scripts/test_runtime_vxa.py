"""Run VX Ace's Unicode launcher against the independent DLL in disposable copies."""
import argparse,hashlib,json,os,shutil,subprocess,time
from pathlib import Path
import psutil
from inspect_runtime import inspect
from test_runtime import device,near,scripts,viewport_blend
from rxdata import read
from runtime_validation import record_process

ROOT=Path(__file__).resolve().parents[1]

def run(output,source,*,dll=None,high=False,rate=60,wide=False,rtp=False,timeout=90,saves=None,data=None,on_start=None):
 output=output.resolve();output.mkdir(parents=True,exist_ok=False)
 dll=dll or ROOT/'build/runtime-native/bin/Release/LunetileVXA.dll'
 artifact=inspect(dll,engine='vxa')
 shutil.copy2(ROOT/'template-vxa/Game.exe',output/'Game.exe')
 shutil.copy2(dll,output/'LunetileVXA.dll')
 (output/'Scripts.rvdata2').write_bytes(scripts(source))
 ini='[Game]\nLibrary=LunetileVXA.dll\nScripts=Scripts.rvdata2\nTitle=Lunetile VX Ace verification\nRTP='+('RPGVXAce' if rtp else '')+'\n[Lunetile]\n'
 if high:ini+=f'TimingProfile=stock120\nRenderRate={rate}\n'
 if wide:ini+='Width=1280\nHeight=720\n'
 (output/'Game.ini').write_text(ini,encoding='utf-8')
 if data or rtp:shutil.copytree(data or ROOT/'template-vxa/Data',output/'Data')
 if saves:shutil.copytree(saves,output/'Saves')
 environment=os.environ.copy();environment['LUNETILE_TEST_BACKGROUND']='1'
 process=subprocess.Popen([str(output/'Game.exe')],cwd=output,env=environment)
 modules=set();deadline=time.monotonic()+timeout
 try:
  if on_start:on_start(process,output)
  while process.poll() is None:
   if time.monotonic()>deadline:raise TimeoutError(f'VX Ace runtime timed out: {output}')
   try:modules.update(str(Path(m.path).resolve()) for m in psutil.Process(process.pid).memory_maps())
   except (psutil.NoSuchProcess,psutil.AccessDenied):pass
   time.sleep(.02)
 finally:
  if process.poll() is None:process.terminate();process.wait()
  record_process(output,process.pid)
 log=(output/'rgssxp.log').read_text(encoding='utf-8',errors='replace') if (output/'rgssxp.log').exists() else ''
 report={'exit_code':process.returncode,'runtime_sha256':artifact['sha256'],'modules':sorted(modules),'log':log,'completed':(output/'runtime-complete.txt').exists()}
 (output/'result.json').write_text(json.dumps(report,indent=2),encoding='utf-8')
 assert hashlib.sha256((output/'LunetileVXA.dll').read_bytes()).hexdigest()==artifact['sha256'],'VXA DLL changed during execution'
 assert not any(Path(p).name.lower().startswith('rgss30') for p in modules),report
 assert str((output/'LunetileVXA.dll').resolve()) in modules,report
 assert report['completed'] and 'Ruby finalized' in log,report
 return report

def main():
 parser=argparse.ArgumentParser(description=__doc__);parser.add_argument('output',type=Path);parser.add_argument('--stock',action='store_true')
 parser.add_argument('--dll',type=Path,default=ROOT/'build/runtime-native/bin/Release/LunetileVXA.dll')
 args=parser.parse_args();out=args.output.resolve()
 def launch(*values,**options):return run(*values,dll=args.dll,**options)
 smoke=b"""raise 'size' unless [Graphics.width,Graphics.height]==[544,416]
raise 'rate' unless Graphics.frame_rate==60
raise 'symbols' unless Input.press?(:C)==false
Graphics.update
File.write('runtime-complete.txt','VXA ABI and renderer')
"""
 launch(out/'basic',smoke)
 for rate in (40,60,120):
  launch(out/f'wide-{rate}',b"""raise 'size' unless [Graphics.width,Graphics.height]==[1280,720]
raise 'rate' unless Graphics.frame_rate==120
raise 'scale' unless RGSSXP::Timing.scale==2
120.times { Graphics.update }
raise 'output scheduler' unless Graphics.__refresh_stats[0]==Graphics.render_rate
File.write('runtime-complete.txt','VXA wide refresh')
""",high=True,wide=True,rate=rate)
 launch(out/'한글-경로',smoke)
 launch(out/'features',(ROOT/'tests/runtime_vxa_features.rb').read_bytes())
 launch(out/'compat',(ROOT/'tests/runtime_compat.rb').read_bytes())
 launch(out/'audio-tolerance',(ROOT/'tests/runtime_audio_tolerance.rb').read_bytes())
 device(launch,out/'device',[])
 viewport_blend(launch,out/'viewport-blend',[])
 launch(out/'flash-data',(ROOT/'tests/rgss3_flash_reference.rb').read_bytes()+b"\nflash_reference\nmap=Tilemap.new;map.map_data=Table.new(20,13,4);map.flash_data=Table.new(20,13);map.flash_data[1,1]=0xF00;Graphics.update\nquad=map.instance_variable_get(:@__flash_bitmap);map.dispose;raise 'flash bitmap leaked' unless quad&.disposed?\nsleep 0.3\nFile.write('runtime-complete.txt','flash')")
 near(out/'flash-data/types-reference.txt','runtime_vxa_flash_expected.txt',1)
 launch(out/'tilemap',(ROOT/'tests/fixtures/vxa_tilemap_reference.rb').read_bytes()+b'\n'+(ROOT/'tests/runtime_vxa_tilemap.rb').read_bytes(),timeout=180)
 launch(out/'native-cache',(ROOT/'tests/fixtures/vxa_tilemap_reference.rb').read_bytes()+b'\n'+(ROOT/'tests/runtime_vxa_cache.rb').read_bytes())
 launch(out/'tile-d3d',(ROOT/'tests/runtime_vxa_d3d.rb').read_bytes(),timeout=180)
 launch(out/'text-guard',(ROOT/'tests/runtime_vxa_text_guard.rb').read_bytes())
 launch(out/'plane',(ROOT/'tests/runtime_plane_transparency.rb').read_bytes())
 for name in ('display_commands','text_cache','tile_parser_gc'):
  launch(out/name.replace('_','-'),(ROOT/f'tests/runtime_{name}.rb').read_bytes(),timeout=180)
 launch(out/'render-reset',(ROOT/'tests/runtime_vxa_render_reset.rb').read_bytes())
 for rate in (40,60,120):
  launch(out/f'render-timing-{rate}',(ROOT/'tests/runtime_render_timing.rb').read_bytes(),high=True,wide=True,rate=rate)
 if args.stock:
  entries=read((ROOT/'template-vxa/Data/Scripts.rvdata2').read_bytes())
  definitions=b'\n'.join(e.source().replace(b'\r\r\n',b'\n') for e in entries if e.name!=b'Main')
  stock=definitions+b'\n'+(ROOT/'src/runtime/vxa_entry.rb').read_bytes()+b'\n'+(ROOT/'src/runtime/vxa_stock.rb').read_bytes()+b'\n'+(ROOT/'tests/runtime_vxa_stock.rb').read_bytes()
  launch(out/'stock-60',stock,rtp=True,timeout=180)
  for rate in (40,60,120):launch(out/f'stock-120-{rate}',stock,rtp=True,wide=True,high=True,rate=rate,timeout=180)
  reload=definitions+b'\n'+(ROOT/'src/runtime/vxa_stock.rb').read_bytes()+b"""
DataManager.init
raise 'restart load' unless DataManager.load_game(15)
raise 'restart variable' unless $game_variables[1]==1977
$game_system.on_after_load
Graphics.update
File.write('runtime-complete.txt','save restored in new process')
"""
  launch(out/'restart-load',reload,rtp=True,wide=True,high=True,saves=out/'stock-120-60/Saves')
  movement=definitions+b'\n'+(ROOT/'src/runtime/vxa_stock.rb').read_bytes()+b'\n'+(ROOT/'tests/runtime_vxa_movement.rb').read_bytes()
  launch(out/'movement-60',movement,rtp=True)
  for rate in (40,60,120):launch(out/f'movement-120-{rate}',movement,rtp=True,wide=True,high=True,rate=rate)
 artifact=inspect(args.dll,engine='vxa')
 report={'passed':True,'runtime_sha256':artifact['sha256'],'scope':'Original Unicode launcher, independent DLL load, basic rendering, 544x416 and 1280x720, 120Hz logic and 40/60/120FPS output, archive and graphics API regression; no full campaign or pixel/audio parity certification','cases':['basic','wide-40','wide-60','wide-120','한글-경로','features','tilemap','plane','render-reset']}
 report['tilemap_parity']=json.loads((out/'tilemap/tilemap-result.json').read_text())
 report['native_cache']=json.loads((out/'native-cache/cache-result.json').read_text())
 report['cases'].append('native-cache')
 report['tile_d3d']=json.loads((out/'tile-d3d/d3d-result.json').read_text())
 report['cases'].append('tile-d3d')
 report['cases']+=['display-commands','text-cache','tile-parser-gc']
 report['display']=json.loads((out/'display-commands/display-result.json').read_text())
 report['text_cache']=json.loads((out/'text-cache/text-cache-result.json').read_text())
 report['parser_gc']=True
 report['text_guard']=json.loads((out/'text-guard/text-guard.json').read_text())
 report['cases'].append('text-guard')
 if args.stock:
  report['stock_scenarios']=[json.loads((out/name/'vxa-stock-result.json').read_text(encoding='utf-8')) for name in ['stock-60','stock-120-40','stock-120-60','stock-120-120']]
  report['process_restart_save_load']=True
  report['movement_timing']=[json.loads((out/name/'movement.json').read_text()) for name in ['movement-60','movement-120-40','movement-120-60','movement-120-120']]
 report['render_timing']=[json.loads((out/f'render-timing-{rate}/render-timing.json').read_text()) for rate in (40,60,120)]
 (out/'summary.json').write_text(json.dumps(report,indent=2),encoding='utf-8')
 (ROOT/'build/runtime-native/bin/Release/verification-vxa.json').write_text(json.dumps(report,indent=2),encoding='utf-8')
 print('VX Ace launcher smoke PASS')

if __name__=='__main__':main()
