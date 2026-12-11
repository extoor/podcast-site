#!/usr/bin/env bash
# MilkDrop 2 (vis_milk2.dll) and the host (mdhost.exe) with mingw-w64 for the Wine stand: a
# fresh copy of the sources (build/milkdrop-wine/milkdrop2, setup.sh fetches them), patched
# (patches.py), include spellings linked (fixcase.py), MSVC 6's for-scope undone
# (forscope.py), compiled; both go to build/milkdrop-wine/stage/.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
work="$here/../../build/milkdrop-wine"
cd "$work"
rm -rf src && cp -r milkdrop2/src src
python3 "$here/patches.py" src
python3 "$here/fixcase.py" src Wasabi Winamp vis_milk2 > /dev/null
CXX=i686-w64-mingw32-g++
F="-c -O1 -w -fpermissive -include $here/compat.h -I$here -I.. -I../Winamp -I../Wasabi -DWIN32 -DNDEBUG -D_WINDOWS -DUSE_VIS_HDR_HWND -DSTRSAFE_NO_DEPRECATE -DNSEEL_REENTRANT_EXECUTION -D_CRT_SECURE_NO_WARNINGS"
cd src/vis_milk2
SRC="config config2 desktop_mode dxcontext menu milkdropfs plugin pluginshell state support texmgr textmgr utility vis fft"
# the files don't depend on each other: half the cores side by side (forscope.py compiles a
# file again for every MSVC 6 loop variable it fixes — the long part)
jobs=$(( $(nproc) / 2 > 0 ? $(nproc) / 2 : 1 ))
export CXX F here
printf '%s\n' $SRC | LC_ALL=C nice xargs -P "$jobs" -I{} sh -c 'python3 "$here/forscope.py" $CXX "$F" {}.cpp > /dev/null && $CXX $F {}.cpp -o {}.o'
printf '%s\n' nseel-caltab nseel-cfunc nseel-compiler nseel-eval nseel-lextab nseel-ram nseel-yylex |
  LC_ALL=C nice xargs -P "$jobs" -I{} i686-w64-mingw32-gcc -c -O1 -w -include "$here/compat.h" -DWIN32 -DNDEBUG -DNSEEL_REENTRANT_EXECUTION ../ns-eel2/{}.c -o ../ns-eel2/{}.o
LC_ALL=C i686-w64-mingw32-windres -I.. -I. -DWIN32 plugin.rc -O coff -o plugin.res.o
LC_ALL=C $CXX -c -w "$here/stubs.cpp" -o stubs.o
LC_ALL=C $CXX -shared -o vis_milk2.dll *.o ../ns-eel2/nseel-*.o -static-libgcc -static-libstdc++ \
  -ld3d9 -ld3dx9 -lcomctl32 -lwinmm -lgdi32 -luser32 -lshell32 -lole32 -luuid -lcomdlg32 -ladvapi32 -lshlwapi -lpsapi
cp vis_milk2.dll "$work/stage/"
i686-w64-mingw32-gcc -O1 -o "$work/stage/mdhost.exe" "$here/mdhost.c" -luser32 -lgdi32
echo "собрано: build/milkdrop-wine/stage/vis_milk2.dll, mdhost.exe"
