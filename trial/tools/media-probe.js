const { makeDriver } = require('../drivers');
const probe = `
  const v = document.createElement('video'); const a = document.createElement('audio');
  const types = {
    'mp4 h264': 'video/mp4; codecs="avc1.42E01E"', 'mp4 h265': 'video/mp4; codecs="hvc1.1.6.L93.B0"',
    'webm vp8': 'video/webm; codecs="vp8"', 'webm vp9': 'video/webm; codecs="vp9"',
    'mp4 av1': 'video/mp4; codecs="av01.0.05M.08"', 'webm av1': 'video/webm; codecs="av01.0.05M.08"',
    'aac': 'audio/mp4; codecs="mp4a.40.2"', 'opus': 'audio/webm; codecs="opus"', 'mp3': 'audio/mpeg' };
  const canPlay = {}, mse = {};
  const MS = window.MediaSource || window.ManagedMediaSource;
  for (const [k, t] of Object.entries(types)) {
    canPlay[k] = (k.startsWith('aac')||k==='opus'||k==='mp3' ? a : v).canPlayType(t) || 'no';
    mse[k] = MS ? MS.isTypeSupported(t) : false;
  }
  return { ua: navigator.userAgent, MediaSource: !!window.MediaSource, ManagedMediaSource: !!window.ManagedMediaSource,
    EME: !!navigator.requestMediaKeySystemAccess, WebRTC: !!window.RTCPeerConnection, WebGL2: !!document.createElement('canvas').getContext('webgl2'),
    WebGPU: !!navigator.gpu, ServiceWorker: 'serviceWorker' in navigator, WebAuthn: !!window.PublicKeyCredential,
    IndexedDB: !!window.indexedDB, WebAssembly: typeof WebAssembly === 'object', canPlay, mse };`;
(async () => {
  for (const e of process.argv.slice(2)) {
    const d = makeDriver(e, { port: 7444 }); await d.start();
    const t = await d.newTab(); await d.goto(t, 'https://example.com/', 30000).catch(()=>{});
    try { console.log(e, JSON.stringify(await d.eval(t, probe))); } catch (err) { console.log(e, 'ERR', err.message); }
    await d.stop();
  }
})();
