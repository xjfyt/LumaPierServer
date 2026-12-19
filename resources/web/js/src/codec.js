// example: https://github.com/rgov/js-theora-decoder/blob/main/index.html
// https://github.com/brion/ogv.js/releases, yarn add has no simd
// dev: copy decoder files from node/ogv/dist/* to project dir
// dist: .... to dist
/*
  OGVDemuxerOggW: 'ogv-demuxer-ogg-wasm.js',
  OGVDemuxerWebMW: 'ogv-demuxer-webm-wasm.js',
  OGVDecoderAudioOpusW: 'ogv-decoder-audio-opus-wasm.js',
  OGVDecoderAudioVorbisW: 'ogv-decoder-audio-vorbis-wasm.js',
  OGVDecoderVideoTheoraW: 'ogv-decoder-video-theora-wasm.js',
  OGVDecoderVideoVP8W: 'ogv-decoder-video-vp8-wasm.js',
  OGVDecoderVideoVP8MTW: 'ogv-decoder-video-vp8-mt-wasm.js',
  OGVDecoderVideoVP9W: 'ogv-decoder-video-vp9-wasm.js',
  OGVDecoderVideoVP9SIMDW: 'ogv-decoder-video-vp9-simd-wasm.js',
  OGVDecoderVideoVP9MTW: 'ogv-decoder-video-vp9-mt-wasm.js',
  OGVDecoderVideoVP9SIMDMTW: 'ogv-decoder-video-vp9-simd-mt-wasm.js',
  OGVDecoderVideoAV1W: 'ogv-decoder-video-av1-wasm.js',
  OGVDecoderVideoAV1SIMDW: 'ogv-decoder-video-av1-simd-wasm.js',
  OGVDecoderVideoAV1MTW: 'ogv-decoder-video-av1-mt-wasm.js',
  OGVDecoderVideoAV1SIMDMTW: 'ogv-decoder-video-av1-simd-mt-wasm.js',
*/
import { simd } from "wasm-feature-detect";

// One batch is in flight. Its packets can share a PTS, so tag the last output
// locally instead of flushing the decoder (which would require a new keyframe).
export function nativeVp9(signal, onError) {
  if (!window.VideoDecoder || !window.EncodedVideoChunk) return;
  let decoder, present;
  let last = 0;
  function close() {
    present = undefined;
    if (decoder && decoder.state !== "closed") decoder.close();
  }
  try {
    decoder = new window.VideoDecoder({
      output(frame) {
        try {
          if (signal.aborted || !present || frame.timestamp !== last) return;
          const done = present;
          present = undefined;
          done({ nativeFrame: frame });
        } finally {
          frame.close();
        }
      },
      error: onError,
    });
    decoder.configure({ codec: "vp09.00.10.08", optimizeForLatency: true });
  } catch {
    close();
    return;
  }
  signal.addEventListener("abort", close, { once: true });
  return (frames, done) => {
    let timestamp = last;
    last += frames.length;
    present = done;
    for (const frame of frames) {
      decoder.decode(new window.EncodedVideoChunk({
        type: frame.key ? "key" : "delta",
        timestamp: ++timestamp,
        data: frame.data,
      }));
    }
  };
}

let fallbackScripts;
function loadScript(src) {
  return new Promise((resolve, reject) => {
    const script = document.createElement("script");
    script.src = src;
    script.onload = resolve;
    script.onerror = reject;
    document.head.appendChild(script);
  });
}

export async function loadVp9(signal, lazy = false) {
  if (lazy) {
    // Share the downloads if the display changes during startup. Never share
    // a worker or decoder state between displays.
    fallbackScripts ??= Promise.all([
      window.OGVLoader || loadScript("ogvjs-1.8.6/ogv.js"),
      window.YUVCanvas || loadScript("yuv-canvas-1.2.6.js"),
    ]);
    await fallbackScripts;
    if (signal.aborted) return;
  }
  // Multithreading is used only if `options.threading` is true. 
  // This requires browser support for the new `SharedArrayBuffer` and `Atomics` APIs, 
  // currently available in Firefox and Chrome with experimental flags enabled.
  // 所有主流浏览器均默认于2018年1月5日禁用SharedArrayBuffer
  const isSIMD = await simd();
  if (signal.aborted) return;
  const factory = await new Promise((resolve) => {
    window.OGVLoader.loadClass(
      isSIMD ? "OGVDecoderVideoVP9SIMDW" : "OGVDecoderVideoVP9W",
      resolve,
      { worker: true, threading: true }
    );
  });
  if (signal.aborted) return;
  const decoder = await factory({ videoFormat: {} });
  if (signal.aborted) {
    decoder.close();
    return;
  }
  // The worker belongs to this display even while init is still outstanding.
  signal.addEventListener("abort", () => decoder.close(), { once: true });
  await new Promise((resolve) => decoder.init(resolve));
  return decoder;
}
