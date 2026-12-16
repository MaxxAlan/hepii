#!/bin/sh
# Build the Windows binary from Linux with mingw-w64.
#   ./build.sh            -> dist/imehost.exe
#   ./build.sh myapp.exe  -> dist/myapp.exe
set -e
NAME="${1:-imehost.exe}"
mkdir -p dist
x86_64-w64-mingw32-gcc -O2 -s -municode -mwindows \
  -finput-charset=UTF-8 -fexec-charset=UTF-8 \
  src/main.c src/util.c src/net.c src/ai.c src/capture.c \
  -o "dist/$NAME" \
  -luser32 -lgdi32 -lshell32 -lwinhttp -lole32 -luuid -ladvapi32
echo "OK -> dist/$NAME"
ls -l "dist/$NAME"
