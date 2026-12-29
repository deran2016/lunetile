"""Run the original launcher with only the independently built replacement DLL."""
import argparse,ast,hashlib,json,re,shutil,subprocess,time,zlib
from pathlib import Path
import psutil
from runtime_validation import record_process

ROOT=Path(__file__).resolve().parents[1]
ORIGINAL_EXE='0ed9b5139edb0ad0f0f4b5b88dd0265ddbf56d36d6f173d6a22f3b23e8212e22'
ORIGINAL_DLL='7b6acb5e2c245b8cfda77fced2cc0e94108384cd1b9ffc8510e7304fcb9feb6c'
MODULE_HASHES={}

def sha(path):return hashlib.sha256(path.read_bytes()).hexdigest()

def integer(n):
 if n==0:return b'i\0'
 if 0<n<123:return b'i'+bytes([n+5])
 raw=n.to_bytes((n.bit_length()+7)//8,'little')
 return b'i'+bytes([len(raw)])+raw

def string(data):return b'"'+integer(len(data))[1:]+data

def scripts(source):
 return b'\x04\x08['+integer(1)[1:]+b'['+integer(3)[1:]+integer(1)+string(b'Runtime smoke')+string(zlib.compress(source))

def run(exe,dll,out,mode,source,expect_error=False,data=None,import_save=None,archive=None,script_path=None,data_encoding=None,timeout=20,screen_size=None,timing_profile=None,render_rate=60,rtp=False,on_start=None,saves=None):
 if data_encoding not in (None,'UTF-8','CP949','CP932'):raise ValueError('Unsupported test data encoding')
 if data_encoding:source=("raise 'Configured project encoding was not read' unless RGSSXP::DATA_ENCODING == "+repr(data_encoding)+"\n").encode()+source
 out.mkdir(parents=True,exist_ok=False)
 shutil.copy2(exe,out/'Game.exe');shutil.copy2(dll,out/'Lunetile.dll')
 runtime_hash=sha(out/'Lunetile.dll')
 if data:shutil.copytree(data,out/'Data',ignore=shutil.ignore_patterns('Scripts.rxdata'))
 if saves:shutil.copytree(saves,out/'Saves')
 if import_save:
  (out/'Saves/Import').mkdir(parents=True)
  shutil.copy2(import_save,out/'Saves/Import/Save1.rxdata')
 (out/'Scripts.rxdata').write_bytes(scripts(source))
 if script_path is None:script_path='Data/Scripts.rxdata' if archive else 'Scripts.rxdata'
 if archive:(out/'Game.rgssad').write_bytes(archive)
 ini=f'[Game]\nLibrary=Lunetile.dll\nScripts={script_path}\nTitle=RGSSXP Runtime Test\nRTP1=\nRTP2=\nRTP3=\n'
 if rtp:ini=ini.replace('RTP1=\n','RTP1=Standard\n')
 if screen_size or timing_profile:
  ini+='[Lunetile]\n'
  if screen_size:ini+='Width='+str(screen_size[0])+'\nHeight='+str(screen_size[1])+'\n'
  if timing_profile:ini+='TimingProfile='+timing_profile+'\nRenderRate='+str(render_rate)+'\n'
 if data_encoding:ini+='[RGSSXP]\nDataEncoding='+data_encoding+'\n'
 (out/'Game.ini').write_text(ini)
 import os
 environment=os.environ.copy();environment['LUNETILE_TEST_BACKGROUND']='1'
 p=subprocess.Popen([str(out/'Game.exe')]+([mode] if mode else []),cwd=out,env=environment)
 if timeout>20:print(f'Foreground rendering case PID={p.pid} path={out}',flush=True)
 modules={};all_modules={}
 hash_count=0
 try:
  if on_start:on_start(p,out)
  deadline=time.monotonic()+timeout
  while p.poll() is None:
   if time.monotonic()>deadline:raise TimeoutError('Runtime did not terminate')
   try:
    for entry in psutil.Process(p.pid).memory_maps():
     path=Path(entry.path)
     if path.suffix.lower() in ('.dll','.exe') and path.is_file():
      signature=(str(path),path.stat().st_mtime_ns,path.stat().st_size)
      if signature not in MODULE_HASHES:MODULE_HASHES[signature]=sha(path);hash_count+=1
      all_modules[str(path)]=MODULE_HASHES[signature]
     if path.name.lower() in ('lunetile.dll','rgss104e.dll','rgssframepacing.dll'):
      modules[str(path)]=all_modules[str(path)]
   except psutil.NoSuchProcess:pass
   time.sleep(.05)
 finally:
  if p.poll() is None:p.terminate();p.wait()
  record_process(out,p.pid,hash_count)
 result={'pid':p.pid,'exit_code':p.returncode,'modules':modules,'all_image_hashes':all_modules,'runtime_sha256':runtime_hash,'complete':(out/'runtime-complete.txt').read_text() if (out/'runtime-complete.txt').exists() else None,'log':(out/'rgssxp.log').read_text(encoding='utf-8',errors='replace') if (out/'rgssxp.log').exists() else ''}
 (out/'result.json').write_text(json.dumps(result,indent=2))
 assert sha(out/'Lunetile.dll')==runtime_hash
 assert modules and all(value==runtime_hash and value!=ORIGINAL_DLL for value in modules.values()),result
 assert {Path(name).name.lower() for name in modules}=={'lunetile.dll'},result
 assert ORIGINAL_DLL not in all_modules.values(),'Original RGSS found under a different filename'
 assert not any(Path(name).name.lower()=='rgssframepacing.dll' for name in modules),result
 assert 'Ruby finalized' in result['log'],result
 if expect_error:
  assert p.returncode!=0 and 'ZeroDivisionError' in result['log'],result
 else:
  assert p.returncode==0 and result['complete'],result
  flags={'':'false,false','debug':'true,false','btest':'true,true'}[mode]
  assert result['complete'].endswith(flags),result
 return result

def compat(exe,dll,out,reports):
 """Recorded original behaviour, dialogs, safe saves and audio that must not stop a game."""
 source=(ROOT/'tests/rgss_compat_reference.rb').read_bytes()
 reports.append(run(exe,dll,out/'reference','',source+b"\nFile.write('runtime-complete.txt','compat,false,false')"))
 assert (out/'reference/compat-reference.txt').read_text()==(ROOT/'tests/runtime_compat_expected.txt').read_text()
 for name,probe in (('constructors','rgss_constructor_reference'),('sprite_interface','rgss_sprite_interface_reference')):
  source=(ROOT/f'tests/{probe}.rb').read_bytes()
  reports.append(run(exe,dll,out/name,'',source+b"\nsleep 0.5\nFile.write('runtime-complete.txt','compat,false,false')"))
  assert (out/name/'types-reference.txt').read_text()==(ROOT/f'tests/runtime_{name}_expected.txt').read_text(),name
 reports.append(run(exe,dll,out/'behaviour','',(ROOT/'tests/runtime_compat.rb').read_bytes()))
 reports.append(run(exe,dll,out/'audio','',(ROOT/'tests/runtime_audio_tolerance.rb').read_bytes()))

def near(path,expected,tolerance):
 """Recorded colours of the original runtime; it truncates where the GPU rounds, so a few steps may differ."""
 def numbers(text):return [[int(value) for value in re.findall(r'(?<![\w-])-?\d+',line.split('\t',1)[1])] for line in text.splitlines()]
 actual,wanted=path.read_text(),(ROOT/'tests'/expected).read_text()
 assert [line.split('\t')[0] for line in actual.splitlines()]==[line.split('\t')[0] for line in wanted.splitlines()],path
 for name,a,b in zip(wanted.splitlines(),numbers(actual),numbers(wanted)):
  assert len(a)==len(b) and all(abs(x-y)<=tolerance for x,y in zip(a,b)),(path,name.split('\t')[0],a,b)

def viewport_blend(launch,out,reports):
 """Blending through viewports and the reach of their color and tone, as measured in both original runtimes."""
 reports.append(launch(out,(ROOT/'tests/rgss_viewport_blend_reference.rb').read_bytes()+b'\n'+(ROOT/'tests/runtime_viewport_blend.rb').read_bytes()))
 near(out/'types-reference.txt','runtime_viewport_blend_expected.txt',3)

def device(launch,out,reports):
 """Lost graphics devices and a PC without graphics hardware; launch(folder,source,**options) starts one engine."""
 import os
 source=(ROOT/'tests/runtime_device_loss.rb').read_bytes()
 reports.append(launch(out/'loss',source,timeout=90))
 reports.append(launch(out/'loss-120',source,timeout=90,high=True))
 os.environ['LUNETILE_TEST_NO_GPU']='1'
 try:reports.append(launch(out/'software',(ROOT/'tests/runtime_software_renderer.rb').read_bytes(),timeout=60))
 finally:del os.environ['LUNETILE_TEST_NO_GPU']

def main():
 ap=argparse.ArgumentParser();ap.add_argument('exe',type=Path);ap.add_argument('dll',type=Path);ap.add_argument('output',type=Path)
 args=ap.parse_args();exe,dll,out=args.exe.resolve(),args.dll.resolve(),args.output.resolve()
 assert sha(exe)==ORIGINAL_EXE
 assert sha(dll)!=ORIGINAL_DLL
 source=(ROOT/'tests/runtime_smoke.rb').read_bytes()
 reports=[]
 for mode in ('','debug','btest'):
  reports.append(run(exe,dll,out/(mode or 'normal'),mode,source))
  assert (out/(mode or 'normal')/'runtime-finalized.txt').read_text()=='at_exit completed'
 type_source=(ROOT/'tests/rgss_types_reference.rb').read_bytes()+(ROOT/'tests/runtime_types.rb').read_bytes()+source
 reports.append(run(exe,dll,out/'types','',type_source))
 reports.append(run(exe,dll,out/'saves','',(ROOT/'tests/runtime_saves.rb').read_bytes()+source))
 skipped=[]
 try:str(out/'한글-경로').encode('mbcs',errors='strict')
 except UnicodeEncodeError:
  skipped.append({'case':'Korean project path','reason':'Original ANSI launcher cannot represent this path in the system code page'})
 else:reports.append(run(exe,dll,out/'한글-경로','',(ROOT/'tests/runtime_saves.rb').read_bytes()+source))
 reports.append(run(exe,dll,out/'wide-config','',b"raise 'INI resolution ignored' unless [Graphics.width,Graphics.height]==[1280,720]\nGraphics.update\nFile.write('runtime-complete.txt','config,false,false')",screen_size=(1280,720),timeout=40))
 reports.append(run(exe,dll,out/'resolution','',(ROOT/'tests/runtime_resolution.rb').read_bytes(),timeout=40))
 reports.append(run(exe,dll,out/'refresh','',(ROOT/'tests/runtime_refresh.rb').read_bytes(),timeout=60,timing_profile='stock120'))
 for rate in (40,60,120):
  reports.append(run(exe,dll,out/f'render-timing-{rate}','',(ROOT/'tests/runtime_render_timing.rb').read_bytes(),timing_profile='stock120',render_rate=rate))
 reports.append(run(exe,dll,out/'xp-tile-cache','',(ROOT/'tests/fixtures/xp_tilemap_reference.rb').read_bytes()+b'\n'+(ROOT/'tests/runtime_xp_tile_cache.rb').read_bytes(),timeout=180))
 reports.append(run(exe,dll,out/'xp-d3d','',(ROOT/'tests/runtime_xp_d3d.rb').read_bytes(),timeout=180))
 reports.append(run(exe,dll,out/'plane-transparency','',(ROOT/'tests/runtime_plane_transparency.rb').read_bytes()))
 for name in ('display_commands','text_cache','text_reset','tile_parser_gc','xp_tile_reset'):
  reports.append(run(exe,dll,out/name.replace('_','-'),'',(ROOT/f'tests/runtime_{name}.rb').read_bytes(),timeout=180))
 from migrate_project import transform
 from rxdata import read
 entries=read((ROOT/'template-xp/Data/Scripts.rxdata').read_bytes())
 for high in (False,True):
  replacements,_=transform(entries,high_refresh=high)
  definitions=b'\n'.join(replacements.get(i,e.source()) for i,e in enumerate(entries) if e.name!=b'Main')
  helper=(ROOT/'src/runtime/stock_timing.rb').read_bytes() if high else b''
  timing_source=definitions+b'\n'+helper+b'\n'+(ROOT/'tests/runtime_timing_compare.rb').read_bytes()
  reports.append(run(exe,dll,out/('timing-120' if high else 'timing-40'),'',timing_source,data=ROOT/'template-xp/Data',timeout=40,timing_profile='stock120' if high else None))
 reports.append(run(exe,dll,out/'input-errors','',(ROOT/'tests/runtime_input_errors.rb').read_bytes()))
 for encoding in ('UTF-8','CP949','CP932'):
  reports.append(run(exe,dll,out/('text-'+encoding),'',(ROOT/'tests/runtime_text.rb').read_bytes()+source,data_encoding=encoding))
 reports.append(run(exe,dll,out/'win32','',(ROOT/'tests/rgss_win32_reference.rb').read_bytes()+(ROOT/'tests/runtime_win32.rb').read_bytes()))
 assert (out/'win32/types-reference.txt').read_text()==(ROOT/'tests/runtime_win32_expected.txt').read_text()
 records={}
 for line in (out/'types/types-reference.txt').read_text().splitlines():
  name,value=line.split('\t',1)
  records[name]=ast.literal_eval(value.replace('nil','None').replace('false','False').replace('true','True'))
 expected=json.loads((ROOT/'tests/runtime_types_expected.json').read_text())
 assert records==expected,{'expected':expected,'actual':records}
 compat(exe,dll,out/'compat',reports)
 device(lambda folder,source,high=False,**options:run(exe,dll,folder,'',source,timing_profile='stock120' if high else None,**options),out/'device',reports)
 viewport_blend(lambda folder,source:run(exe,dll,folder,'',source),out/'viewport-blend',reports)
 reports.append(run(exe,dll,out/'ruby-error','',b'sleep 0.25; 1/0',True))
 reports.append(run(exe,dll,out/'ruby-exit','',b"at_exit { File.write('runtime-complete.txt','exit,false,false') }; sleep 0.25; exit"))
 (out/'summary.json').write_text(json.dumps(reports,indent=2))
 (out/'skipped.json').write_text(json.dumps(skipped,indent=2)+'\n')
 print('Original launcher + independent Ruby 4 x86 DLL: normal/debug/btest/types/saves/error PASS')

if __name__=='__main__':main()
