import hashlib,struct,sys,tempfile,unittest
from pathlib import Path
sys.path.insert(0,str(Path(__file__).resolve().parents[1]/'scripts'))
from inspect_runtime import check_static_crt,inspect,inspect_helper
from patch_runtime_ruby import PATCHES,WIN32_REPLACEMENTS,apply,locked,revert

ROOT=Path(__file__).resolve().parents[1]
BIN=ROOT/'build/runtime-native/bin/Release'

def pe32(imports,machine=0x14c):
 """Minimal PE32 image: one section at RVA 0x1000 holding an import table."""
 names=b'';offsets=[]
 table_size=20*(len(imports)+1)
 for name in imports:offsets.append(0x1000+table_size+len(names));names+=name.encode('ascii')+b'\0'
 section=b''.join(struct.pack('<5I',0,0,0,offset,0) for offset in offsets)+b'\0'*20+names
 section+=b'\0'*(-len(section)%0x200)
 optional=bytearray(224);struct.pack_into('<H',optional,0,0x10b)
 struct.pack_into('<II',optional,96+8,0x1000,table_size)
 header=bytearray(0x200);header[:2]=b'MZ';struct.pack_into('<I',header,0x3c,0x40)
 coff=b'PE\0\0'+struct.pack('<HHIIIHH',machine,1,0,0,0,len(optional),0x2102)
 entry=b'.idata\0\0'+struct.pack('<IIIIIIHHI',len(section),0x1000,len(section),0x200,0,0,0,0,0xc0000040)
 image=coff+bytes(optional)+entry;header[0x40:0x40+len(image)]=image
 return bytes(header)+section

class StaticCrtImportTests(unittest.TestCase):
 def test_rejects_shared_visual_cpp_runtime_dlls(self):
  for name in ('VCRUNTIME140.dll','vcruntime140_1.dll','MSVCP140.dll','msvcp140_atomic_wait.dll','api-ms-win-crt-runtime-l1-1-0.dll','API-MS-WIN-CRT-HEAP-L1-1-0.DLL'):
   with self.subTest(name=name),self.assertRaisesRegex(ValueError,'Visual C\\+\\+ runtime'):check_static_crt(['KERNEL32.dll',name])

 def test_accepts_system_dlls(self):
  check_static_crt(['KERNEL32.dll','USER32.dll','api-ms-win-core-synch-l1-2-0.dll','ucrtbase_not_a_crt_name.dll'])

 def test_helper_check_reads_the_pe_import_table(self):
  with tempfile.TemporaryDirectory() as folder:
   path=Path(folder)/'rgssxp-ruby.exe'
   path.write_bytes(pe32(['KERNEL32.dll','ADVAPI32.dll']))
   report=inspect_helper(path)
   self.assertEqual(report['imports'],['KERNEL32.dll','ADVAPI32.dll'])
   self.assertEqual(report['sha256'],hashlib.sha256(path.read_bytes()).hexdigest())
   path.write_bytes(pe32(['KERNEL32.dll','VCRUNTIME140.dll','api-ms-win-crt-stdio-l1-1-0.dll']))
   with self.assertRaisesRegex(ValueError,'VCRUNTIME140.dll, api-ms-win-crt-stdio-l1-1-0.dll'):inspect_helper(path)

 def test_helper_check_rejects_non_x86(self):
  with tempfile.TemporaryDirectory() as folder:
   path=Path(folder)/'rgssxp-ruby.exe';path.write_bytes(pe32(['KERNEL32.dll'],machine=0x8664))
   with self.assertRaisesRegex(ValueError,'x86'):inspect_helper(path)

class RubyStaticCrtPatchTests(unittest.TestCase):
 def test_lock_lists_every_patch_with_matching_original(self):
  lock=locked()
  self.assertEqual(set(lock),set(PATCHES))
  for name,(path,original,_) in PATCHES.items():
   self.assertEqual((lock[name]['path'],lock[name]['original_sha256']),(path,original))

 def test_pioinfo_patch_round_trips_and_keeps_dll_crt_path(self):
  source=b''.join(before+b'/* between */\n' for before,_ in WIN32_REPLACEMENTS)
  patched=apply(source,WIN32_REPLACEMENTS)
  self.assertIn(b'/alternatename:_rgssxp_static_pioinfo=___pioinfo',patched)
  self.assertIn(b'#if defined(_DLL) || defined(__MINGW32__)\n    char *p = (char*)get_proc_address(UCRTBASE',patched)
  self.assertIn(b'#else /* static CRT */\n    __pioinfo = rgssxp_static_pioinfo;\n#endif\n',patched)
  self.assertEqual(revert(patched,WIN32_REPLACEMENTS),source)

 def test_patch_refuses_ambiguous_context(self):
  before=WIN32_REPLACEMENTS[0][0]
  with self.assertRaisesRegex(ValueError,'not unique'):apply(before*2,WIN32_REPLACEMENTS[:1])

@unittest.skipUnless((BIN/'Lunetile.dll').is_file() and (BIN/'LunetileVXA.dll').is_file() and (BIN/'rgssxp-ruby.exe').is_file(),'Build Lunetile, LunetileVXA and the Ruby helper first')
class BuiltBinaryTests(unittest.TestCase):
 def test_runtime_binaries_import_no_visual_cpp_runtime(self):
  for report in (inspect(BIN/'Lunetile.dll'),inspect(BIN/'LunetileVXA.dll','vxa'),inspect_helper(BIN/'rgssxp-ruby.exe')):
   self.assertFalse([name for name in report['imports'] if name.lower().startswith(('vcruntime','msvcp','api-ms-win-crt-','ucrtbase'))])

if __name__=='__main__':unittest.main()
