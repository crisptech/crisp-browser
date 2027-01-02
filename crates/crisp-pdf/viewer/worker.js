// Runs the PDF reader (crisp-pdf.wasm) away from the page, so that a bad file can only stop this.
"use strict";

// In the order of src/fonts.rs. The reader may use these fonts of Windows when a PDF brings none.
const FONTS = ["arial.ttf", "arialbd.ttf", "ariali.ttf", "arialbi.ttf", "cour.ttf", "courbd.ttf", "couri.ttf", "courbi.ttf", "times.ttf",
  "timesbd.ttf", "timesi.ttf", "timesbi.ttf", "seguisym.ttf", "msgothic.ttc", "msyh.ttc", "msjh.ttc", "malgun.ttf"];

let reader = null;
let font = null;

const bytes = (at, size) => new Uint8Array(reader.memory.buffer, at, size);

const crisp = {
  font_size(file) {
    font = null;
    try {
      const request = new XMLHttpRequest();
      request.open("GET", `fonts/${FONTS[file]}`, false);
      request.responseType = "arraybuffer";
      request.send();
      if (request.status === 200) font = new Uint8Array(request.response);
    } catch { }
    return font ? font.length : 0;
  },
  font_read(to, size) {
    bytes(to, size).set(font.subarray(0, size));
    font = null;
  },
};

function give(data) {
  const at = reader.give(data.length);
  bytes(at, data.length).set(data);
  return at;
}

const jobs = {
  async open({ module, file, password }) {
    reader = (await WebAssembly.instantiate(module, { crisp })).exports;
    const data = new Uint8Array(file), word = new TextEncoder().encode(password);
    const pages = reader.open(give(data), data.length, give(word), word.length);
    const sizes = new Float32Array(Math.max(pages, 0) * 2);
    for (let i = 0; i < pages; i++) sizes.set([reader.page_width(i), reader.page_height(i)], i * 2);
    return [{ pages, sizes }, [sizes.buffer]];
  },
  draw({ page, scale, x, y, width, height }) {
    const at = reader.draw(page, scale, x, y, width, height);
    if (!at) throw new Error("not drawn");
    const picture = new Uint8ClampedArray(reader.memory.buffer, at, width * height * 4).slice();
    return [{ picture }, [picture.buffer]];
  },
  words({ page }) {
    const size = reader.words(page);
    return [JSON.parse(new TextDecoder().decode(bytes(reader.words_at(), size))), []];
  },
};

onmessage = async ({ data }) => {
  try {
    const [answer, parts] = await jobs[data.job](data);
    postMessage(answer, parts);
  } catch (e) {
    postMessage({ failed: String(e) });
  }
};
