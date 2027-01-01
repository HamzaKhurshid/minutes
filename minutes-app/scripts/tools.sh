# Finds Node.js, Rust and CMake, or downloads them into vendor/tools. Nothing is installed system-wide:
# deleting the project folder removes them too. Sourced from minutes-app/, after common.sh.
TOOLS="$PWD/vendor/tools"
NODE_V=24.24.0;   NODE_SHA=a729e07b7a04780eaf657544ab0a6d6c25a64a06f835cbc4caf50d9fe4126e14
CMAKE_V=4.5.2;    CMAKE_SHA=55d0cc30ab949dfa074a84cce5b90b45554ed035e032cd6470bc8dae09e86778
RUSTUP_V=1.29.4;  RUSTUP_SHA=217d1f3386b158fa54c14e234bf59b060abfb955d511e2603e94ace0467796f8
RUST_V=1.100.0;   RUST_MIN=1.90.0

node_ok()  { command -v npm >/dev/null && command -v node >/dev/null && V=$(node -v 2>/dev/null) && V=${V#v} && { at_least "$V" 22.12.0 || { [ "${V%%.*}" = 20 ] && at_least "$V" 20.19.0; }; }; }
rust_ok()  { command -v rustc >/dev/null && V=$(cargo --version 2>/dev/null | awk '{print $2}') && [ -n "$V" ] && at_least "$V" "$RUST_MIN" && rustc -vV 2>/dev/null | grep -q '^host: aarch64-apple-darwin'; }
cmake_ok() { command -v cmake >/dev/null && cmake --version >/dev/null 2>&1; }

get_node() {
  node_ok && return 0
  local d="$TOOLS/node-v$NODE_V-darwin-arm64"
  if [ ! -x "$d/bin/node" ]; then
    say "Downloading Node.js $NODE_V (only for this folder)"
    fetch "https://nodejs.org/dist/v$NODE_V/node-v$NODE_V-darwin-arm64.tar.gz" "$TOOLS/node.tar.gz" "$NODE_SHA"
    tar -xzf "$TOOLS/node.tar.gz" -C "$TOOLS" && rm -f "$TOOLS/node.tar.gz"
  fi
  export PATH="$d/bin:$PATH"
  node_ok || fail "Node.js could not be set up."
}

get_rust() {
  [ -d "$HOME/.cargo/bin" ] && export PATH="$PATH:$HOME/.cargo/bin"
  rust_ok && return 0
  # Kept apart from a Rust that may be installed already.
  export RUSTUP_HOME="$TOOLS/rustup" CARGO_HOME="$TOOLS/cargo"
  export PATH="$CARGO_HOME/bin:$PATH"
  unset RUSTUP_TOOLCHAIN
  rust_ok && return 0
  say "Downloading Rust $RUST_V (only for this folder)"
  fetch "https://static.rust-lang.org/rustup/archive/$RUSTUP_V/aarch64-apple-darwin/rustup-init" "$TOOLS/rustup-init" "$RUSTUP_SHA"
  chmod +x "$TOOLS/rustup-init"
  RUSTUP_INIT_SKIP_PATH_CHECK=yes "$TOOLS/rustup-init" -y -q --no-modify-path --profile minimal --default-toolchain "$RUST_V" || fail "Rust could not be downloaded."
  rm -f "$TOOLS/rustup-init"
  rust_ok || fail "Rust could not be set up."
}

# Only needed the first time, to build the speech engine.
get_cmake() {
  cmake_ok && return 0
  local d="$TOOLS/cmake-$CMAKE_V-macos-universal"
  if [ ! -d "$d" ]; then
    say "Downloading CMake $CMAKE_V (only for this folder)"
    fetch "https://github.com/Kitware/CMake/releases/download/v$CMAKE_V/cmake-$CMAKE_V-macos-universal.tar.gz" "$TOOLS/cmake.tar.gz" "$CMAKE_SHA"
    tar -xzf "$TOOLS/cmake.tar.gz" -C "$TOOLS" && rm -f "$TOOLS/cmake.tar.gz"
  fi
  export PATH="$d/CMake.app/Contents/bin:$PATH"
  cmake_ok || fail "CMake could not be set up."
}
