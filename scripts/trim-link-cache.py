#!/usr/bin/env python3
# Deletes what the linker's cache no longer needs. LTO keeps the machine code of every file it ever linked for a week,
# about 5 GB for each full build (it once held 56 GB). A file that the last builds did not read is of no more use; the
# linker makes it again if it is ever needed.
#
#   python scripts/trim-link-cache.py [hours]     keep what was used in the hours before the newest use (default 2)
import os
import sys

CACHE = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))),
                     'third_party', 'WebKit', 'WebKitBuild', 'Release', 'lto-cache')


def main():
    if not os.path.isdir(CACHE):
        return
    files = [(e.path, e.stat()) for e in os.scandir(CACHE) if e.name.startswith('llvmcache-') and e.is_file()]
    if not files:
        return
    oldest = max(s.st_atime for _, s in files) - float(sys.argv[1] if len(sys.argv) > 1 else 2) * 3600
    gone = kept = 0
    for path, s in files:
        if s.st_atime >= oldest:
            kept += s.st_size
            continue
        try:
            os.remove(path)
            gone += s.st_size
        except OSError:
            kept += s.st_size
    print(f'linker cache: {gone / 1e9:.1f} GB deleted, {kept / 1e9:.1f} GB kept')


main()
