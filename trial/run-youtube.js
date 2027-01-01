'use strict';
// YouTube's video ads in one build of Crisp: opens public videos signed out, with a fresh throwaway profile, and
// notes for each one which ad fields came with it, whether an ad played, and when the video itself ran. Then it
// goes on to a recommended video, which YouTube loads without a new page.
// Usage: node run-youtube.js <label> [--part 1/4] [--port 7401] [--videos id,id] [--watch 20]
// TRIAL_CRISP_EXE picks another build. It contacts YouTube: start it through quiet.ps1 (see run-youtube.ps1), and not often.
const fs = require('fs');
const path = require('path');
const { CrispDriver } = require('./drivers/crisp');
const label = process.argv[2];
const arg = (name, def) => { const i = process.argv.indexOf('--' + name); return i >= 0 ? process.argv[i + 1] : def; };
const sleep = ms => new Promise(r => setTimeout(r, ms));
const out = path.join(__dirname, 'tmp', 'youtube');
fs.mkdirSync(out, { recursive: true });
const [part, parts] = arg('part', '1/1').split('/').map(Number);
// Well-known videos of channels that earn money with ads, and the two of the site list.
const all = ['dQw4w9WgXcQ', '9bZkp7q19f0', 'kJQP7kiw5Fk', 'JGwWNGJdvx8', 'OPf0YbXqDm0', 'fJ9rUzIMcZQ',
  'hT_nvWreIhg', 'YQHsXMglC9A', 'RgKAFK5djSk', '0e3GPea1Tyg', 'jNQXAC9IVRw', 'aqz-KE-bpKQ'];
const videos = (arg('videos', '') ? arg('videos').split(',') : all).filter((v, i) => i % parts === part - 1);
const watch = +arg('watch', '20');

// What the player shows at this moment.
const now = `
  const p = document.querySelector('#movie_player'), v = document.querySelector('#movie_player video') || document.querySelector('video');
  const wall = /ad blockers (are not allowed|violate)/i.test(document.querySelector('ytd-enforcement-message-view-model, tp-yt-paper-dialog')?.innerText || '');
  return { ms: Math.round(performance.now()), id: p?.getVideoData?.()?.video_id || null, ad: !!p && p.classList.contains('ad-showing'), time: v ? v.currentTime : -1, paused: v ? v.paused : true,
    ready: v ? v.readyState : -1, wall, robot: /confirm you.re not a bot|unusual traffic/i.test(document.body?.innerText || ''), error: document.querySelector('.ytp-error-content-wrap-reason')?.innerText || '' };`;

// The ad fields of the answer that belongs to the video, and signs of ads sewn into the stream.
const fields = `
  const p = document.querySelector('#movie_player'), r = (p && p.getPlayerResponse && p.getPlayerResponse()) || null, first = window.ytInitialPlayerResponse || null;
  const look = o => { if (!o) return null; const t = JSON.stringify(o); return { adPlacements: (o.adPlacements || []).length, adSlots: (o.adSlots || []).length, playerAds: (o.playerAds || []).length,
    anywhere: (t.match(/"(adPlacements|adSlots|playerAds)"/g) || []).length, renamed: (t.match(/"(adPlacement_|adSlot_|playerAd_)"/g) || []).length, sewn: (t.match(/ssap|serverStitched/gi) || []).length, bytes: t.length }; };
  const html = document.documentElement.innerHTML;
  return { player: look(r), page: look(first), title: document.title, play: r?.playabilityStatus?.status || '', html: (html.match(/"(adPlacements|adSlots|playerAds)"/g) || []).length };`;

async function follow(d, want, startMs) {
  const r = { adSeen: false, adMs: 0, firstPlay: null, samples: 0 };
  const until = Date.now() + watch * 1000;
  let last = null, clicked = false;
  while (Date.now() < until) {
    await sleep(400);
    let s;
    try { s = await d.eval(0, now); } catch { continue; }
    if (want && s.id !== want) continue;
    r.samples++;
    if (s.robot) { r.robot = true; break; }
    if (s.wall) r.wall = true;
    if (s.error) r.error = s.error.slice(0, 120);
    if (s.ad) { r.adSeen = true; if (last) r.adMs += s.ms - last.ms; }
    if (!s.ad && !s.paused && s.time > 0.05 && r.firstPlay === null) r.firstPlay = s.ms - startMs - Math.round(Math.min(s.time, 0.4) * 1000);
    if (s.paused && !clicked && s.ready >= 2 && r.samples > 6) {
      clicked = true;
      await d.eval(0, `const b = document.querySelector('.ytp-large-play-button'); if (b) b.click(); return 1;`).catch(() => {});
    }
    last = s;
  }
  r.time = last ? +last.time.toFixed(1) : -1;
  r.id = last && last.id;
  Object.assign(r, await d.eval(0, fields).catch(e => ({ fieldsError: String(e.message || e).slice(0, 100) })));
  return r;
}

const line = r => `${r.robot ? 'ROBOT CHECK ' : ''}${r.wall ? 'WALL ' : ''}ad ${r.adSeen ? `played ${(r.adMs / 1000).toFixed(1)} s` : 'none'}, video from ${r.firstPlay === null ? 'never' : (r.firstPlay / 1000).toFixed(1) + ' s'}, at ${r.time} s, `
  + `fields ${r.player ? `${r.player.adPlacements}/${r.player.adSlots}/${r.player.playerAds} (renamed ${r.player.renamed}, sewn ${r.player.sewn})` : 'no player'}, ${r.play || ''} ${r.error || ''}`;

(async () => {
  const d = new CrispDriver({ port: +arg('port', '7401') });
  const results = [];
  await d.start();
  try {
    for (const id of videos) {
      const r = { video: id };
      try {
        await d.goto(0, `https://www.youtube.com/watch?v=${id}`, 40000);
        r.first = await follow(d, id, 0);
        await d.screenshot(0, path.join(out, `${label}-${id}.png`)).catch(() => {});
        console.log(`${label} ${id}: ${line(r.first)}`);
        if (r.first.robot) break;
        await d.eval(0, 'scrollTo(0, 400); return 1').catch(() => {}); await sleep(1500);
        const from = await d.eval(0, `const a = [...document.querySelectorAll('#related a[href*="/watch?v="], #secondary a[href*="/watch?v="]')].find(a => !a.href.includes('v=${id}') && a.offsetWidth);
          if (!a) return null; const t = Math.round(performance.now()); const to = new URL(a.href).searchParams.get('v'); a.click(); return [t, to];`);
        if (from) {
          r.next = await follow(d, from[1], from[0]);
          console.log(`${label} ${id} next ${from[1]}: ${line(r.next)}`);
          if (r.next.robot) break;
        } else console.log(`${label} ${id} next: no recommended video found`);
      } catch (e) { r.error = String(e.message || e).slice(0, 200); console.log(`${label} ${id}: ${r.error}`); }
      finally { results.push(r); }
    }
  } finally {
    fs.writeFileSync(path.join(out, `${label}-${part}.json`), JSON.stringify(results, null, 1));
    await d.stop();
  }
})().then(() => process.exit(0), e => { console.error(e); process.exit(1); });
