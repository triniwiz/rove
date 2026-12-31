REMAP="--remap-path-prefix=$HOME=/build --remap-path-prefix=$PWD=/rove"
export CFLAGS="${CFLAGS:-} -ffile-prefix-map=$HOME=/build" CXXFLAGS="${CXXFLAGS:-} -ffile-prefix-map=$HOME=/build"
