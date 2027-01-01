#!/bin/bash
# Builds the Swift helpers and the speech engine, fetches the speaker separation tool, and puts them where
# Tauri expects them (names end in the target triple). Run before `npm run tauri build` or `dev`.
set -e
cd "$(dirname "$0")/.."
. scripts/common.sh
. scripts/tools.sh
TRIPLE=aarch64-apple-darwin
DEST=app/src-tauri/binaries
mkdir -p "$DEST" vendor

say "Building the recorder and the call detector"
(cd helpers && swift build -c release)
cp helpers/.build/release/minutes-capture "$DEST/minutes-capture-$TRIPLE"
cp helpers/.build/release/minutes-detect "$DEST/minutes-detect-$TRIPLE"

# Speech engine (whisper.cpp), fixed to one commit so a later change there cannot break Minutes.
WHISPER_COMMIT=5eaee0cc9024eb9e9a99469199920c8b7f5cb9ec
W=vendor/whisper.cpp
if [ ! -x $W/build/bin/whisper-cli ] || [ "$(git -C $W rev-parse HEAD 2>/dev/null)" != "$WHISPER_COMMIT" ]; then
  get_cmake
  say "Building the speech engine"
  if [ "$(git -C $W rev-parse HEAD 2>/dev/null)" != "$WHISPER_COMMIT" ]; then
    rm -rf $W && git init -q $W
    git -C $W fetch -q --depth 1 https://github.com/ggml-org/whisper.cpp.git "$WHISPER_COMMIT" || fail "Could not download whisper.cpp. Check your internet connection and run this again."
    git -C $W -c advice.detachedHead=false checkout -q FETCH_HEAD
  fi
  (cd $W && cmake -B build -DCMAKE_BUILD_TYPE=Release -DBUILD_SHARED_LIBS=OFF -DGGML_METAL=ON \
     -DGGML_METAL_EMBED_LIBRARY=ON -DGGML_NATIVE=OFF -DCMAKE_OSX_ARCHITECTURES=arm64 -DCMAKE_OSX_DEPLOYMENT_TARGET=13.0 \
     -DWHISPER_BUILD_TESTS=OFF && cmake --build build -j "$(sysctl -n hw.ncpu)" --target whisper-cli)
fi
cp $W/build/bin/whisper-cli "$DEST/whisper-cli-$TRIPLE"

# Speaker separation tool (sherpa-onnx): one program plus the onnxruntime library it needs.
SH=sherpa-onnx-v2.0.3-osx-arm64-shared-no-tts
fetch "https://github.com/k2-fsa/sherpa-onnx/releases/download/v2.0.3/$SH.tar.bz2" "vendor/$SH.tar.bz2" \
  611aee84500fbc8a1295c05c15afeefa74380602ddc1a212e8a703cfe76981fd
rm -rf vendor/sherpa-extract && mkdir -p vendor/sherpa-extract && tar -xjf "vendor/$SH.tar.bz2" -C vendor/sherpa-extract
R=app/src-tauri/resources/sherpa
rm -rf "$R" && mkdir -p "$R/bin" "$R/lib"
cp vendor/sherpa-extract/$SH/bin/sherpa-onnx-offline-speaker-diarization "$R/bin/"
cp -L vendor/sherpa-extract/$SH/lib/libonnxruntime.dylib "$R/lib/"
# Voice fingerprint tool: recognises your own voice in the microphone track.
cp -L vendor/sherpa-extract/$SH/lib/libsherpa-onnx-c-api.dylib "$R/lib/"
clang -O2 -arch arm64 -mmacosx-version-min=13.0 -I "vendor/sherpa-extract/$SH/include" helpers/voiceprint/minutes-voiceprint.c \
  -L "vendor/sherpa-extract/$SH/lib" -lsherpa-onnx-c-api -Wl,-rpath,@loader_path/../lib -o "$R/bin/minutes-voiceprint"
