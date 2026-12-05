"""Apply the reviewed MSVC 32-bit Ruby 4.0.7 patches to a separate source tree."""
import hashlib
import json
from pathlib import Path
import sys

ORIGINAL = '8d107d5c73034f22b8f231582b281ecef887793d720a5ca98689fce93230d861'
BEFORE = b'''#elif defined(_WIN32)
    return InterlockedExchangeAdd64(ptr, val);'''
AFTER = b'''#elif defined(_WIN64)
    return InterlockedExchangeAdd64(ptr, val);

#elif defined(_WIN32)
    RBIMPL_STATIC_ASSERT(size_of_size_t, sizeof *ptr == sizeof(rb_atomic_t));
    return rbimpl_atomic_fetch_add((volatile rb_atomic_t *)ptr, (rb_atomic_t)val, memory_order);'''

# With /MT the module owns a private lowio table; scanning ucrtbase.dll's
# _isatty would make Ruby edit an unrelated CRT's file descriptors.
WIN32_ORIGINAL = '60bf7021ebd422042775dded6ac0ae12226d3d194b4023fbb2b9287f0a8af7ba'
WIN32_REPLACEMENTS = [
    (b'''static ioinfo ** __pioinfo = NULL;
''', b'''static ioinfo ** __pioinfo = NULL;
#if !defined(_DLL) && !defined(__MINGW32__)
/* Static CRT: use this module's own lowio table, not ucrtbase.dll's. */
extern ioinfo *rgssxp_static_pioinfo[];
# ifdef _M_IX86
#  pragma comment(linker, "/alternatename:_rgssxp_static_pioinfo=___pioinfo")
# else
#  pragma comment(linker, "/alternatename:rgssxp_static_pioinfo=__pioinfo")
# endif
#endif
'''),
    (b'''    char *p = (char*)get_proc_address(UCRTBASE, "_isatty", NULL);
''', b'''#if defined(_DLL) || defined(__MINGW32__)
    char *p = (char*)get_proc_address(UCRTBASE, "_isatty", NULL);
'''),
    (b'''#endif /* _M_ARM64 */
''', b'''#endif /* _M_ARM64 */
#else /* static CRT */
    __pioinfo = rgssxp_static_pioinfo;
#endif
'''),
]

PATCHES = {
    'msvc32-size-fetch-add': ('include/ruby/atomic.h', ORIGINAL, [(BEFORE, AFTER)]),
    'msvc32-static-crt-pioinfo': ('win32/win32.c', WIN32_ORIGINAL, WIN32_REPLACEMENTS),
}

def locked():
    lock = json.loads((Path(__file__).resolve().parents[1]/'src/runtime/ruby.lock.json').read_text())
    return {item['id']: item for item in lock['patches']}

def apply(data, replacements):
    for before, after in replacements:
        if data.count(before) != 1:
            raise ValueError('Patch context is not unique')
        data = data.replace(before, after)
    return data

def revert(data, replacements):
    for before, after in reversed(replacements):
        if data.count(after) != 1:
            raise ValueError('Patched context is not unique')
        data = data.replace(after, before)
    return data

def patch(source):
    expected = locked()
    if set(expected) != set(PATCHES):
        raise ValueError('Ruby patch list does not match ruby.lock.json')
    results = {}
    for name, (path, original, replacements) in PATCHES.items():
        if expected[name]['path'] != path or expected[name]['original_sha256'] != original:
            raise ValueError(f'{name}: lock entry mismatch')
        target = Path(source) / path
        data = target.read_bytes()
        digest = hashlib.sha256(data).hexdigest()
        if digest == expected[name]['patched_sha256']:
            results[name] = digest
            continue
        if digest != original:
            raise ValueError(f'Unknown {path}; refusing to patch')
        changed = apply(data, replacements)
        result = hashlib.sha256(changed).hexdigest()
        if result != expected[name]['patched_sha256']:
            raise ValueError(f'{name}: patched source hash mismatch')
        target.write_bytes(changed)
        results[name] = result
    return results

if __name__ == '__main__':
    print(json.dumps(patch(sys.argv[1]), indent=2))
