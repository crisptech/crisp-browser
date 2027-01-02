// Shows a PDF. The page around this one hands over the file; worker.js reads and draws it. Nothing that
// comes out of the file is ever treated as HTML or as a program.
"use strict";

const $ = (id) => document.getElementById(id);
const root = document.documentElement;
const list = $("pages");

/// A zoom of 1 shows a page at its real size: 72 points are 96 pixels.
const FULL = 96 / 72;
const STEPS = [.25, .33, .5, .67, .75, .8, .9, 1, 1.1, 1.25, 1.5, 1.75, 2, 2.5, 3, 4, 5];
const GAP = 12, BAR = 36;
/// Larger pictures than this are drawn in tiles, above a coarser picture of the whole page.
const MOST_PIXELS = 8e6, MOST_SIDE = 8000, TILE = 2048;
/// How long one piece of work may take, in milliseconds, before the reader is stopped.
const PATIENCE = { open: 30000, draw: 10000, words: 5000 };

let file = null, name = "", password = "", start = 0;
/// When the file came, and how long its first page took; the tests read it.
let came = 0, firstPage = 0;
let pages = [];
/// "auto", "width", or a number.
let zoom = "auto";
let scale = FULL, turned = 0, dots = devicePixelRatio;
let worker = null, module = null, work = null, failures = 0;

// ---- The worker does one thing at a time ----

const reader = fetch("crisp-pdf.wasm").then((r) => r.arrayBuffer()).then((b) => WebAssembly.compile(b));

function ask(job, details, done, failed) {
  work = { done, failed };
  work.timer = setTimeout(() => stopped("too slow"), PATIENCE[job]);
  worker.postMessage({ job, ...details });
}

function stopped(why) {
  const { failed, timer } = work;
  clearTimeout(timer);
  work = null;
  worker.terminate();
  worker = null;
  failures++;
  console.warn(`PDF: ${why}`);
  failed();
}

function begin() {
  worker = new Worker("worker.js");
  worker.onerror = (e) => { if (work) stopped(e.message); };
  worker.onmessage = ({ data }) => {
    if (!work) return;
    if (data.failed) return stopped(data.failed);
    const { done, timer } = work;
    clearTimeout(timer);
    work = null;
    done(data);
  };
}

let opening = false;
async function open() {
  if (opening) return;
  opening = true;
  module ??= await reader;
  opening = false;
  begin();
  const again = pages.length > 0;
  ask("open", { module, file, password }, (answer) => {
    if (answer.pages === -1) return askPassword();
    if (answer.pages === -2) return say("This PDF is protected in a way Crisp cannot open yet. Download saves it as it came.");
    if (answer.pages < 1) return say("This PDF is damaged and cannot be shown. Download saves it as it came.");
    if (!again) show(answer.sizes);
    next();
  }, () => { if (!again) say("This PDF cannot be shown. Download saves it as it came."); });
}

function next() {
  if (work) return;
  const job = pages.length && choose();
  if (!job) return;
  if (!worker) return void open();
  job();
}

/// What matters most right now: what is on screen, then its words, then what comes next, then all other words.
function choose() {
  if (urgent) { const job = urgent; urgent = null; return job; }
  const [near, on] = [inView(innerHeight), inView(0)];
  for (const i of on) { const d = drawing(i); if (d) return d; }
  for (const i of on) if (pages[i].words === undefined) return () => readWords(i);
  for (const i of near) { const d = drawing(i); if (d) return d; }
  if (failures < 10) {
    while (unread < pages.length && pages[unread].words !== undefined) unread++;
    if (unread < pages.length) { const i = unread; return () => readWords(i); }
  }
  return null;
}
let unread = 0, urgent = null;

// ---- Pages and where they are ----

const sideways = () => turned % 2 === 1;
const whole = (n) => Math.round(n * dots) / dots;
const heightOf = (p) => whole((sideways() ? p.w : p.h) * scale);
const widthOf = (p) => whole((sideways() ? p.h : p.w) * scale);

function measure() {
  let y = BAR + GAP;
  for (const p of pages) { p.top = y; y += heightOf(p) + GAP; }
}

/// Numbers of the pages that are at most `more` pixels away from what is on screen.
function inView(more) {
  const [from, to] = [scrollY + BAR - more, scrollY + innerHeight + more];
  let [a, b] = [0, pages.length];
  while (a < b) { const m = (a + b) >> 1; if (pages[m].top + heightOf(pages[m]) < from) a = m + 1; else b = m; }
  const found = [];
  for (; a < pages.length && pages[a].top < to; a++) found.push(a);
  return found;
}

const current = () => { const on = inView(0); return on.find((i) => pages[i].top + heightOf(pages[i]) > scrollY + BAR + innerHeight / 3) ?? on.at(-1) ?? 0; };

function goTo(i, down = 0) {
  const p = pages[Math.max(0, Math.min(i, pages.length - 1))];
  scrollTo({ top: Math.round(p.top - BAR - (down > 0 && !turned ? -down * scale : GAP / 2)), left: scrollX });
}

function show(sizes) {
  const sane = (n, usual) => (n > 0 && n < 1e6 ? n : usual);
  const all = document.createDocumentFragment();
  for (let i = 0; i < sizes.length; i += 2) {
    const p = { w: sane(sizes[i], 612), h: sane(sizes[i + 1], 792), tiles: new Map() };
    p.box = document.createElement("section");
    p.box.className = "page";
    p.box.style.cssText = `--w:${p.w};--h:${p.h}`;
    p.box.setAttribute("aria-label", `Page ${pages.length + 1}`);
    p.sheet = p.box.appendChild(document.createElement("div"));
    p.sheet.className = "sheet";
    all.append(p.box);
    pages.push(p);
  }
  say("");
  list.append(all);
  for (const id of ["page", "smaller", "larger", "fit", "turn"]) $(id).disabled = false;
  $("of").textContent = `of ${pages.length}`;
  $("page").title = `1 to ${pages.length}`;
  setZoom(zoom);
  if (start > 1) goTo(start - 1);
  place();
}

// ---- Zoom and turning ----

function setZoom(to) {
  const anchor = pages.length ? current() : 0, p = pages[anchor];
  const share = p.top === undefined ? 0 : (scrollY + BAR - p.top) / heightOf(p);
  zoom = to;
  dots = devicePixelRatio;
  const room = (root.clientWidth - 2 * GAP) / (sideways() ? pages[0].h : pages[0].w);
  scale = to === "width" ? room : to === "auto" ? Math.min(room, 1.25 * FULL) : to * FULL;
  scale = Math.max(.1 * FULL, Math.min(scale, 5 * FULL));
  root.style.setProperty("--s", scale);
  root.style.setProperty("--px", `${1 / dots}px`);
  list.className = `t${turned}`;
  measure();
  $("percent").textContent = `${Math.round(scale / FULL * 100)}%`;
  $("smaller").disabled = scale <= STEPS[0] * FULL + .001;
  $("larger").disabled = scale >= STEPS.at(-1) * FULL - .001;
  if (scrollY > 0) scrollTo(scrollX, Math.round(p.top - BAR + share * heightOf(p)));
  moved();
}

function step(up) {
  const now = scale / FULL;
  const to = up ? STEPS.find((s) => s > now + .005) : STEPS.findLast((s) => s < now - .005);
  if (to) setZoom(to);
}

// ---- Drawing ----

/// Draws the next missing picture of a page, or nothing when it has all.
function drawing(i) {
  const p = pages[i];
  if (p.bad) return null;
  const fine = Math.round(p.w * scale * dots) / p.w;
  const coarse = Math.min(fine, Math.sqrt(MOST_PIXELS / (p.w * p.h)), MOST_SIDE / Math.max(p.w, p.h));
  if (p.drawn !== coarse) return () => draw(p, coarse, 0, 0, Math.max(1, Math.round(p.w * coarse)), Math.max(1, Math.round(p.h * coarse)), (c) => { if (p.whole) free(p.whole); p.whole = c; p.drawn = coarse; p.sheet.prepend(c); firstPage ||= performance.now() - came; });
  if (fine === coarse) { dropTiles(p); return null; }
  const [wide, high] = [Math.ceil(p.w * fine), Math.ceil(p.h * fine)];
  const box = p.sheet.getBoundingClientRect();
  const wanted = new Set();
  for (let y = 0; y < high; y += TILE) for (let x = 0; x < wide; x += TILE) {
    const [w, h] = [Math.min(TILE, wide - x), Math.min(TILE, high - y)];
    if (onScreen(box, x / wide, y / high, w / wide, h / high)) wanted.add(`${fine} ${x} ${y} ${w} ${h}`);
  }
  for (const [key, c] of p.tiles) if (!wanted.has(key)) { free(c); p.tiles.delete(key); }
  for (const key of wanted) if (!p.tiles.has(key)) {
    const [, x, y, w, h] = key.split(" ").map(Number);
    return () => draw(p, fine, x, y, w, h, (c) => { p.tiles.set(key, c); p.whole.after(c); });
  }
  return null;
}

/// Whether a part of a sheet, given in shares of its size, is on screen once the sheet is turned.
function onScreen(box, x, y, w, h) {
  const [l, t, r, b] = [[x, y, x + w, y + h], [1 - y - h, x, 1 - y, x + w], [1 - x - w, 1 - y - h, 1 - x, 1 - y], [y, 1 - x - w, y + h, 1 - x]][turned];
  return box.left + l * box.width < innerWidth && box.left + r * box.width > 0 && box.top + t * box.height < innerHeight && box.top + b * box.height > BAR;
}

function draw(p, size, x, y, width, height, put) {
  ask("draw", { page: pages.indexOf(p), scale: size, x, y, width, height }, ({ picture }) => {
    const c = canvasOf(picture, width, height);
    const share = (n, of) => `${n / (of * size) * 100}%`;
    Object.assign(c.style, { left: share(x, p.w), top: share(y, p.h), width: share(width, p.w), height: share(height, p.h) });
    put(c);
    next();
  }, () => {
    p.bad = p.sheet.appendChild(document.createElement("p"));
    p.bad.className = "bad";
    p.bad.textContent = "This page could not be drawn. Download saves the file as it came.";
    next();
  });
}

function canvasOf(picture, width, height) {
  const c = document.createElement("canvas");
  [c.width, c.height] = [width, height];
  c.getContext("2d", { alpha: false }).putImageData(new ImageData(picture, width, height), 0, 0);
  return c;
}

function free(canvas) { canvas.remove(); canvas.width = canvas.height = 0; }
function dropTiles(p) { for (const c of p.tiles.values()) free(c); p.tiles.clear(); }

/// Pictures of pages that are far away are given back.
function tidy() {
  const keep = new Set(inView(innerHeight * 2));
  pages.forEach((p, i) => { if (p.whole && !keep.has(i)) { free(p.whole); dropTiles(p); p.whole = p.drawn = undefined; } });
}

// ---- Words and links ----

const ruler = document.createElement("canvas").getContext("2d");
ruler.font = "100px Arial, sans-serif";

function readWords(i) {
  const p = pages[i];
  ask("words", { page: i }, ({ text, links }) => {
    const layer = document.createElement("div");
    layer.className = "words";
    for (const [words, x, y, length, size, angle] of text) {
      const s = document.createElement("span");
      s.textContent = words;
      s.dir = "auto";
      const wide = ruler.measureText(words).width * size / 100;
      const turn = angle ? `rotate(${angle}rad) ` : "";
      s.style.cssText = `left:${x}px;top:${y - .8465 * size}px;font-size:${size}px;transform:${turn}scaleX(${wide > 0 && length > 0 ? length / wide : 1})`;
      layer.append(s);
    }
    for (const [x, y, w, h, to, down] of links) {
      const a = document.createElement("a");
      a.style.cssText = `left:${x}px;top:${y}px;width:${w}px;height:${h}px`;
      if (typeof to === "string") {
        a.href = to;
        a.target = "_top";
        a.rel = "noreferrer";
        a.setAttribute("aria-label", to);
      } else {
        a.href = `#page=${to + 1}`;
        a.setAttribute("aria-label", `Page ${to + 1}`);
        a.onclick = (e) => { e.preventDefault(); goTo(to, down); };
      }
      layer.append(a);
    }
    p.words = layer;
    p.sheet.append(layer);
    next();
  }, () => { p.words = null; next(); });
}

// ---- Paper: the browser asks for one page after the other (crisp-shell, pdf.rs) ----

function offPaper() { $("paper").replaceChildren(); }

/// Puts a page on paper of the given size in points, smaller if it must be, turned if it fits better.
async function onPaper(i, wide, high, dpi) {
  offPaper();
  const p = pages[i];
  let turn = turned;
  const size = () => (turn % 2 ? [p.h, p.w] : [p.w, p.h]);
  if (size()[0] > size()[1] !== wide > high && p.w !== p.h) turn = (turn + 1) % 4;
  const [w, h] = size(), fit = Math.min(1, wide / w, high / h);
  const dots = Math.min(fit * dpi / 72, MOST_SIDE / Math.max(p.w, p.h));
  const [width, height] = [Math.max(1, Math.round(p.w * dots)), Math.max(1, Math.round(p.h * dots))];
  const c = await new Promise((done) => {
    urgent = () => ask("draw", { page: i, scale: dots, x: 0, y: 0, width, height }, ({ picture }) => done(canvasOf(picture, width, height)), () => done(null));
    next();
  });
  Object.assign($("paper").style, { width: `${wide}pt`, height: `${high}pt` });
  const shown = c ?? document.createElement("p");
  if (!c) shown.textContent = `Page ${i + 1} could not be drawn.`;
  else shown.style.cssText = `width:${p.w * fit}pt;height:${p.h * fit}pt;left:${(wide - p.w * fit) / 2}pt;top:${(high - p.h * fit) / 2}pt;transform:rotate(${turn * 90}deg)`;
  $("paper").append(shown);
  next();
  return "ready";
}

// ---- What the user does ----

function place() { if (document.activeElement !== $("page")) $("page").value = current() + 1; }

let waiting = 0;
function moved() {
  waiting ||= requestAnimationFrame(() => { waiting = 0; place(); tidy(); next(); });
}
addEventListener("scroll", () => pages.length && moved(), { passive: true });
addEventListener("resize", () => pages.length && setZoom(zoom));

$("smaller").onclick = () => step(false);
$("larger").onclick = () => step(true);
$("fit").onclick = () => setZoom("width");
$("turn").onclick = () => { turned = (turned + 1) % 4; setZoom(zoom); };
$("page").onfocus = () => $("page").select();
$("page").onblur = place;
$("page").onkeydown = (e) => {
  if (e.key !== "Enter") return;
  const to = parseInt($("page").value, 10);
  if (to > 0) goTo(to - 1);
  $("page").blur();
};
$("download").onclick = () => {
  const a = document.createElement("a");
  a.href = URL.createObjectURL(new Blob([file], { type: "application/pdf" }));
  a.download = name;
  a.click();
  setTimeout(() => URL.revokeObjectURL(a.href), 60000);
};

function askPassword() {
  say("");
  $("ask").hidden = false;
  $("wrong").textContent = password ? "That password does not open it." : "";
  $("password").focus();
  $("password").select();
}
$("ask").onsubmit = (e) => {
  e.preventDefault();
  if (work || !$("password").value) return;
  password = $("password").value;
  $("ask").hidden = true;
  worker?.terminate();
  open();
};

function say(text) {
  $("note").hidden = !text;
  $("note").textContent = text;
}

// The engine sends the file in this window's own name, which no page can do. Only one file is opened.
addEventListener("message", ({ source, data }) => {
  if (source !== window || !data) return;
  if (data.message === "open-pdf" && !file) {
    file = data.data;
    came = performance.now();
    name = data.name || "document.pdf";
    start = Number(/(?:^#?|&)page=(\d+)/.exec(data.fragment ?? "")?.[1] ?? 0);
    $("download").disabled = false;
    setTimeout(() => { if (!pages.length && work) say("Opening…"); }, 400);
    if (parent === top) focus();
    open();
  }
});
