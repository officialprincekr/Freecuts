#!/bin/sh
# Builds the minimal static ffmpeg/ffprobe that FreeCuts' renderer needs.
#
# Usage: bundle-ffmpeg.sh <work-dir> [<cc-path>]
#   <cc-path> defaults to clang (a host Android-targeting clang, e.g. Termux).
#   In CI pass the NDK compiler, e.g.
#   $NDK/toolchains/llvm/prebuilt/linux-x86_64/bin/aarch64-linux-android24-clang
#
# The output binaries are packaged into the APK as jniLibs libffmpeg.so /
# libffprobe.so (Android only executes binaries from the native library dir);
# FREECUTS_FFMPEG/FREECUTS_FFPROBE then point freecuts-render at them.
#
# Licensing: LGPL-only build (no --enable-gpl). H.264 encoding goes through
# MediaCodec when the device has it; the encoder fallback lives in
# freecuts-render, so no GPL x264 is bundled.
set -eu

WORK=${1:?work dir}
CC=${2:-clang}
BIN_DIR=$(dirname "$CC")
if [ "$BIN_DIR" = "." ]; then
  AR=llvm-ar
  RANLIB=llvm-ranlib
  STRIP=llvm-strip
else
  AR="$BIN_DIR/llvm-ar"
  RANLIB="$BIN_DIR/llvm-ranlib"
  STRIP="$BIN_DIR/llvm-strip"
fi

FFMPEG=ffmpeg-9.1
FREETYPE=freetype-2.13.2
cd "$WORK"

# drawtext needs freetype, built for the same target.
if [ ! -f "$WORK/freetype-prefix/lib/libfreetype.a" ]; then
  cd "$FREETYPE"
  ./configure --prefix="$WORK/freetype-prefix" \
    --host=aarch64-linux-android --build="$(uname -m)-unknown-linux-gnu" \
    --without-harfbuzz --without-brotli --without-bzip2 --without-png --without-zlib \
    CC="$CC" AR="$AR" RANLIB="$RANLIB"
  make -j"$(nproc)"
  make install
  cd "$WORK"
fi

cd "$FFMPEG"
./configure \
  --target-os=android --arch=aarch64 --enable-cross-compile \
  --cc="$CC" \
  --enable-static --disable-shared --enable-pic --enable-small \
  --disable-doc --disable-debug --disable-avdevice \
  --disable-gpl --disable-nonfree \
  --disable-everything \
  --enable-avcodec --enable-avformat --enable-avfilter \
  --enable-swresample --enable-swscale \
  --enable-ffmpeg --enable-ffprobe \
  --enable-libfreetype \
  --extra-cflags="-I$WORK/freetype-prefix/include" \
  --extra-ldflags="-L$WORK/freetype-prefix/lib" \
  --enable-jni --enable-mediacodec \
  --enable-protocol=file \
  --enable-filter=testsrc,color,anullsrc,gradients,smptebars,nullsrc,geq,format,drawtext,trim,setpts,concat,fps,minterpolate,sine,atrim,asetpts,atempo,amix,aformat,aresample,anull,scale,null \
  --enable-encoder=aac,h264_mediacodec,mpeg4,png,mjpeg \
  --enable-muxer=mp4,image2,ffmetadata \
  --enable-demuxer=ffmetadata,mov,matroska,mp3,wav,image2,mjpeg,png_pipe \
  --enable-decoder=h264,hevc,vp8,vp9,mpeg4,mjpeg,png,mp3,aac,pcm_s16le,opus,vorbis \
  --enable-parser=h264,hevc,vp8,vp9,mpeg4video,mjpeg

make -j"$(nproc)"
"$STRIP" ffmpeg ffprobe 2>/dev/null || true
