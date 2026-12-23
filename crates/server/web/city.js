// The city: a match's memory as towers, seen from the air. A film (crates/core/src/film.rs) says who
// owns which cell in each frame. A tower is a few cells; it rises when one of them was just written.
"use strict";

const $ = (id) => document.getElementById(id);
const city = $("city");
const still = matchMedia("(prefers-reduced-motion: reduce)");

// ---- Films. A digit is one character from `#`, base 56.
const number = (text, at, digits) => {
  let sum = 0;
  for (let i = 0; i < digits; i++) sum = sum * 56 + text.charCodeAt(at + i) - 35;
  return sum;
};

class Reel {
  constructor(film) {
    this.film = film;
    this.size = film.rules.core_size;
    this.last = film.last;
    this.rewind();
  }
  rewind() {
    this.owner = new Uint8Array(this.size);
    this.written = new Float32Array(this.size).fill(-1e9);
    this.frame = -1;
    this.read = 0;
  }
  seek(frame) {
    if (frame < this.frame) this.rewind();
    const { cells, ends } = this.film;
    while (this.frame < frame) {
      this.frame++;
      const end = number(ends, this.frame * 4, 4);
      for (; this.read < end; this.read += 5) {
        const first = number(cells, this.read, 3);
        const next = first + number(cells, this.read + 3, 1);
        this.owner.fill(number(cells, this.read + 4, 1), first, next);
        this.written.fill(this.frame, first, next);
      }
    }
  }
  processes(who) {
    return number(this.film.fighters[who].processes, this.frame * 3, 3);
  }
  get turn() {
    return Math.min(this.frame * this.film.step, this.film.turns);
  }
}

// ---- Drawing. One box, many instances; the vertex shader looks its tower up in a texture.
// Sides differ by shape as well as colour: even ones are blocks, odd ones taper.
const SIDES = [
  ["#b3126b", "#ff9ad0"], ["#1a4fd0", "#e8f6ff"], ["#8a5a00", "#ffe066"], ["#5a2bb8", "#c9b0ff"], ["#a83a12", "#ffb38a"],
  ["#0a6b5a", "#7dffd8"], ["#6b5a3a", "#ffedcf"], ["#a01414", "#ff7a66"], ["#5e6b00", "#e6ff70"], ["#444c5c", "#e4e8f0"],
];
const rgb = (hex) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255);

const VERTEX = `#version 300 es
precision highp float;
precision highp sampler2D;
in vec3 corner; in vec3 normal; in vec2 place;
uniform sampler2D towers; uniform vec4 lens; uniform vec4 grid; uniform vec2 fly;
uniform vec3 dark[10]; uniform vec3 lit[10];
out vec2 face; out vec3 colour; out float far; out vec3 side; flat out float who; flat out float live; out float tall;
void main() {
  vec2 cell = place + floor(fly);
  float index = mod(mod(cell.y, grid.y) * grid.x + mod(cell.x, grid.x), grid.z);
  vec4 tower = texelFetch(towers, ivec2(int(index) % 256, int(index) / 256), 0);
  who = floor(tower.r * 255. + .5); live = tower.b; tall = .12 + tower.g * 2.7;
  int one = max(0, int(who) - 1);
  float wide = who == 0. ? .37 : one % 2 == 0 ? .4 : .37 - .16 * corner.y * min(1., tower.g * 3.);
  vec3 at = vec3(corner.x * wide, corner.y * tall, corner.z * wide * .95);
  at.xz += place - fract(fly) + vec2(.5, 0.);
  far = at.z;
  colour = who == 0. ? vec3(0., .34, .36) : mix(dark[one], lit[one], live);
  face = vec2(corner.x * .5 + .5, corner.y); side = normal;
  gl_Position = vec4(at.x * lens.x, (at.y - 5.) * lens.y + lens.z * at.z, (at.z - 2.) / (lens.w - 2.) * at.z, at.z);
}`;
const FRAGMENT = `#version 300 es
precision highp float;
in vec2 face; in vec3 colour; in float far; in vec3 side; flat in float who; flat in float live; in float tall;
uniform sampler2D code; uniform vec4 lens;
out vec4 ink;
void main() {
  vec3 deep = vec3(0., .19, .23);
  vec3 c = mix(colour, mix(deep, colour, .35), (1. - face.y) * .8);
  if (side.y > .5) c = mix(colour, vec3(1.), .18 + .4 * live);
  else if (abs(side.x) > .5) c = mix(deep, c, .45);
  else if (who > .5) {
    float near = smoothstep(19., 13., far) * smoothstep(.25, .5, live);
    vec2 at = vec2(face.x, (1. - face.y) * tall * .42 + who * .31);
    if (near > 0. && who < 2.5) c = mix(c, deep, near * .8 * texture(code, vec2((face.x + mod(who - 1., 2.)) * .5, at.y)).a);
    float edge = 1. - smoothstep(0., .035, min(1. - face.y, min(face.x, 1. - face.x) * .8));
    c = mix(c, vec3(1.), edge * .5);
  }
  ink = vec4(mix(c, vec3(.5, .83, .23), .86 * pow(clamp((far - 9.) / (lens.w - 9.), 0., 1.), 1.5)), 1.);
}`;

class View {
  constructor(canvas) {
    const gl = (this.gl = canvas.getContext("webgl2", { antialias: true, alpha: true, powerPreference: "low-power" }));
    if (!gl) throw new Error("no WebGL 2");
    this.canvas = canvas;
    const program = (this.program = gl.createProgram());
    for (const [kind, text] of [[gl.VERTEX_SHADER, VERTEX], [gl.FRAGMENT_SHADER, FRAGMENT]]) {
      const shader = gl.createShader(kind);
      gl.shaderSource(shader, text);
      gl.compileShader(shader);
      gl.attachShader(program, shader);
    }
    gl.linkProgram(program);
    if (!gl.getProgramParameter(program, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(program) || "shader");
    gl.useProgram(program);
    this.at = (name) => gl.getUniformLocation(program, name);
    // Front, left, right and top: nobody sees the rest from here.
    const box = [];
    const quad = (normal, a, b, c, d) => [a, b, c, a, c, d].forEach((p) => box.push(...p, ...normal));
    quad([0, 0, -1], [-1, 0, -1], [1, 0, -1], [1, 1, -1], [-1, 1, -1]);
    quad([-1, 0, 0], [-1, 0, 1], [-1, 0, -1], [-1, 1, -1], [-1, 1, 1]);
    quad([1, 0, 0], [1, 0, -1], [1, 0, 1], [1, 1, 1], [1, 1, -1]);
    quad([0, 1, 0], [-1, 1, -1], [1, 1, -1], [1, 1, 1], [-1, 1, 1]);
    this.count = box.length / 6;
    gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array(box), gl.STATIC_DRAW);
    for (const [name, offset] of [["corner", 0], ["normal", 12]]) {
      const at = gl.getAttribLocation(program, name);
      gl.enableVertexAttribArray(at);
      gl.vertexAttribPointer(at, 3, gl.FLOAT, false, 24, offset);
    }
    this.places = gl.createBuffer();
    this.place = gl.getAttribLocation(program, "place");
    gl.enableVertexAttribArray(this.place);
    gl.vertexAttribDivisor(this.place, 1);
    gl.uniform3fv(this.at("dark"), SIDES.flatMap((s) => rgb(s[0])));
    gl.uniform3fv(this.at("lit"), SIDES.flatMap((s) => rgb(s[1])));
    this.towers = this.texture(0, gl.NEAREST, gl.CLAMP_TO_EDGE);
    this.code = this.texture(1, gl.LINEAR, gl.REPEAT);
    gl.uniform1i(this.at("towers"), 0);
    gl.uniform1i(this.at("code"), 1);
    gl.enable(gl.DEPTH_TEST);
    gl.pixelStorei(gl.UNPACK_ALIGNMENT, 1);
  }
  texture(unit, filter, wrap) {
    const { gl } = this;
    const texture = gl.createTexture();
    gl.activeTexture(gl.TEXTURE0 + unit);
    gl.bindTexture(gl.TEXTURE_2D, texture);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, filter);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, filter);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, wrap);
    return texture;
  }
  resize() {
    const { gl, canvas } = this;
    const scale = Math.min(devicePixelRatio || 1, 1.75);
    const [w, h] = [canvas.clientWidth, canvas.clientHeight];
    canvas.width = Math.round(w * scale);
    canvas.height = Math.round(h * scale);
    gl.viewport(0, 0, canvas.width, canvas.height);
    const focus = Math.max(w * 0.62, h * 1.1);
    const horizon = 0.34;
    this.farthest = 50;
    const nearest = Math.max(2.2, (focus * 2.2) / (h * (1 - horizon)));
    gl.uniform4f(this.at("lens"), (2 * focus) / w, (2 * focus) / h, 1 - 2 * horizon, this.farthest + 2);
    // From back to front would be right for glass; the depth test makes front to back the quicker way.
    const places = [];
    for (let z = Math.floor(nearest); z <= this.farthest; z++) {
      const half = Math.ceil((w / 2 / focus) * (z + 1)) + 1;
      for (let x = -half; x <= half; x++) places.push(x, z);
    }
    this.instances = places.length / 2;
    gl.bindBuffer(gl.ARRAY_BUFFER, this.places);
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array(places), gl.STATIC_DRAW);
    gl.vertexAttribPointer(this.place, 2, gl.FLOAT, false, 0, 0);
  }
  load(reel, sources) {
    const { gl } = this;
    this.reel = reel;
    this.per = Math.max(1, Math.round(reel.size / 2000));
    this.many = Math.ceil(reel.size / this.per);
    const across = Math.max(8, Math.min(50, Math.round(Math.sqrt(this.many) * 1.12)));
    gl.uniform4f(this.at("grid"), across, Math.ceil(this.many / across), this.many, 0);
    this.rows = Math.ceil(this.many / 256);
    this.pixels = new Uint8Array(256 * this.rows * 4);
    this.height = new Float32Array(this.many);
    // Each side's own program, printed on its towers.
    const paint = document.createElement("canvas");
    [paint.width, paint.height] = [1024, 1024];
    const pen = paint.getContext("2d");
    pen.font = '400 40px "Martian Mono"';
    sources.slice(0, 2).forEach((lines, side) => {
      for (let i = 0; i < 16; i++) pen.fillText(lines[i % lines.length] || "", side * 512 + 28, i * 64 + 48, 464);
    });
    gl.activeTexture(gl.TEXTURE1);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, paint);
    gl.generateMipmap(gl.TEXTURE_2D);
    const sharp = gl.getExtension("EXT_texture_filter_anisotropic");
    if (sharp) gl.texParameterf(gl.TEXTURE_2D, sharp.TEXTURE_MAX_ANISOTROPY_EXT, 8);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR);
  }
  draw(flown, ease) {
    const { gl, reel, per, many, pixels, height } = this;
    const { owner, written, frame, size } = reel;
    for (let t = 0; t < many; t++) {
      let who = 0;
      let newest = -1e9;
      for (let c = t * per, end = Math.min(size, c + per); c < end; c++) {
        if (owner[c] && written[c] >= newest) (who = owner[c]), (newest = written[c]);
      }
      const live = who ? Math.exp((newest - frame) / 60) : 0;
      const goal = who ? 0.09 + 0.91 * live : 0;
      height[t] += (goal - height[t]) * ease;
      pixels[t * 4] = who;
      pixels[t * 4 + 1] = height[t] * 255;
      pixels[t * 4 + 2] = live * 255;
    }
    gl.activeTexture(gl.TEXTURE0);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, 256, this.rows, 0, gl.RGBA, gl.UNSIGNED_BYTE, pixels);
    gl.uniform2f(this.at("fly"), 0, flown);
    gl.clearColor(0, 0, 0, 0);
    gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
    gl.drawArraysInstanced(gl.TRIANGLES, 0, this.count, this.instances);
  }
}

// ---- The scroller on the roof edge. It makes up its next sentence when there is room for one.
class Scroller {
  constructor(canvas, next) {
    this.canvas = canvas;
    this.pen = canvas.getContext("2d");
    this.next = next;
    this.letters = [];
    this.end = 0;
  }
  resize() {
    const scale = Math.min(devicePixelRatio || 1, 2);
    this.width = this.canvas.clientWidth;
    this.canvas.width = this.width * scale;
    this.canvas.height = 66 * scale;
    this.pen.setTransform(scale, 0, 0, scale, 0, 0);
    this.pen.font = "900 28px Anybody";
    if ("fontStretch" in this.pen) this.pen.fontStretch = "extra-expanded";
    this.pen.fillStyle = "#d4ff3a";
    this.pen.textBaseline = "middle";
    this.letters = [];
    this.end = 40;
  }
  draw(moved, time) {
    const { pen, letters } = this;
    for (const letter of letters) letter.x -= moved;
    this.end -= moved;
    while (letters.length && letters[0].x < -60) letters.shift();
    while (this.end < this.width + 60) {
      for (const text of `${this.next()}   /   `.toUpperCase()) {
        letters.push({ text, x: this.end });
        this.end += pen.measureText(text).width + 0.5;
      }
    }
    pen.clearRect(0, 0, this.width, 66);
    for (const { text, x } of letters) {
      if (x > this.width) break;
      pen.fillText(text, x, 34 + 9 * Math.sin(x / 62 + time * 1.6));
    }
  }
}

// ---- The show
const processes = (n) => `${n.toLocaleString("en")} process${n === 1 ? "" : "es"}`;
const FACTS = [
  (r) => `Hello from turn ${r.turn.toLocaleString("en")}`,
  (r) => `${r.film.fighters.length > 2 ? `${r.film.fighters.length} warriors` : r.film.fighters.map((f) => f.name).join(" against ")}. Not everybody is coming home`,
  () => "Greetings to Dewdney and Jones, who started this in 1984",
  () => city.dataset.week && `This week's rules: ${city.dataset.week}`,
  () => "No memory cells were consulted",
  (r) => told(r),
  () => "Drag the city and time comes with it",
  () => "Your agent could be in here right now",
  () => "Greetings to everybody who ever dereferenced null",
];
const told = (reel) => {
  let text = "";
  for (const [frame, words] of reel.film.story) if (frame <= reel.frame) text = words;
  return text;
};

const FILM_SPEED = 20; // frames a second
// Where the opening match gets good: one side holds everything, and is about to lose it.
const OPENING = still.matches ? 840 : 470;
// A match from the ladder's page, and the tab to go back to.
const params = new URLSearchParams(location.search);
const wanted = params.get("watch");
const from = { weekly: "/ladder", classic: "/ladder/classic", experimental: "/ladder/experimental" }[params.get("from")];
let view, scroller, reel, watching = false, playing = !still.matches, clock = 0, flown = 0, hold = 0, before = 0, asked = 0, stale = true;
let fact = 0, notice = "", opener = null, shown = "";
const say = () => {
  for (;;) {
    const text = FACTS[fact++ % FACTS.length](reel);
    if (text) return text;
  }
};

function tell() {
  const { film } = reel;
  const over = reel.frame >= film.last;
  $("clock").textContent = `Turn ${reel.turn.toLocaleString("en")} of a real match`;
  const caption = notice || (over ? `${film.headline}. ${film.reason}` : told(reel));
  if (watching && $("caption").textContent !== caption) $("caption").textContent = caption;
  [...$("signs").children].forEach((sign, i) => {
    const left = reel.processes(i);
    sign.lastChild.textContent = left ? processes(left) : "out";
    sign.classList.toggle("out", !left);
  });
  $("time").value = reel.frame;
  $("time").setAttribute("aria-valuetext", `turn ${reel.turn.toLocaleString("en")}`);
  $("play").textContent = playing ? "Pause" : over ? "Again" : "Play";
}

function tick(now) {
  asked = 0;
  const passed = Math.min(0.1, (now - before) / 1000);
  before = now;
  if (playing) {
    if (reel.frame >= reel.last) {
      hold += passed;
      if (watching) playing = false;
      else if (hold > 5) (clock = 0), (hold = 0);
    } else clock = Math.min(reel.last, clock + passed * FILM_SPEED);
  }
  const frame = Math.floor(clock);
  if (frame !== reel.frame || stale) {
    reel.seek(frame);
    tell();
  }
  if (!still.matches) flown += passed * 0.22;
  view.draw(flown, still.matches || stale ? 1 : 1 - Math.exp(-passed * 9));
  scroller.draw(still.matches ? 0 : passed * 120, still.matches ? 0 : now / 1000);
  stale = false;
  if (!still.matches || playing) wake();
}
let seen = true;
const wake = () => {
  if (!asked && seen && !document.hidden && reel) asked = requestAnimationFrame(tick);
};

function resize() {
  view.resize();
  scroller.resize();
  stale = true;
  wake();
}

const lines = (record, who) => {
  const text = (record.fighters[who]?.source || "").split("\n").map((line) => line.split(";")[0].trim().replace(/\s+/g, " "));
  const code = text.filter((line) => /^(\w+ )?(dat|mov|add|sub|mul|div|mod|jmp|jmz|jmn|djn|spl|slt|cmp|seq|sne|nop|swp|jme|grd)\b/i.test(line));
  return code.length ? code : [""];
};

async function load(match, from) {
  const opening = match === "opening";
  const at = opening ? "/opening" : `/v1/matches/${encodeURIComponent(match)}`;
  const [film, record] = await Promise.all([`${at}/film`, at].map(async (url) => {
    const reply = await fetch(opening ? `${url}?${city.dataset.version}` : url);
    if (!reply.ok) throw new Error((await reply.json()).error?.message || "This fight is no longer kept.");
    return reply.json();
  }));
  shown = match;
  reel = new Reel(film);
  view.load(reel, [0, 1].map((who) => lines(record, who)));
  clock = Math.min(from, reel.last);
  hold = 0;
  stale = true;
  const many = film.fighters.length > 2;
  $("signs").classList.toggle("many", many);
  $("signs").replaceChildren(...film.fighters.map((fighter, i) => {
    const sign = document.createElement("li");
    const name = document.createElement("b");
    name.textContent = fighter.name;
    sign.append(name, many ? " " : "", document.createElement("span"));
    sign.style.setProperty("--side", SIDES[i % 10][1]);
    return sign;
  }));
  $("time").max = reel.last;
}

async function watch(match) {
  notice = "";
  try {
    await load(match, 0);
  } catch (error) {
    notice = `${error.message} Here is another one.`;
  }
  watching = true;
  playing = !still.matches;
  document.body.classList.add("watching");
  document.querySelector(".deck").hidden = false;
  scrollTo({ top: 0, behavior: still.matches ? "auto" : "smooth" });
  $("play").focus({ preventScroll: true });
  stale = true;
  wake();
}
function leave() {
  if (from) {
    // Going back keeps the place on the ladder; a shared link has nothing to go back to.
    if (document.referrer === location.origin + from && history.length > 1) history.back();
    else location.assign(from);
    return;
  }
  watching = false;
  playing = !still.matches;
  document.body.classList.remove("watching");
  document.querySelector(".deck").hidden = true;
  notice = $("caption").textContent = "";
  if (location.search) history.replaceState(null, "", "/");
  opener?.focus();
  opener = null;
  if (shown !== "opening") load("opening", OPENING);
  wake();
}

for (const button of document.querySelectorAll("[data-copy]")) {
  button.addEventListener("click", async () => {
    const code = button.previousElementSibling;
    try {
      await navigator.clipboard.writeText(code.textContent);
      button.textContent = "Copied";
    } catch {
      getSelection().selectAllChildren(code);
      button.textContent = "Selected";
    }
    setTimeout(() => (button.textContent = "Copy"), 2000);
  });
}

(async () => {
  try {
    await Promise.all(['900 28px Anybody', '400 20px "Martian Mono"'].map((font) => document.fonts.load(font)));
    view = new View($("view"));
    scroller = new Scroller($("scroller"), say);
    await load("opening", OPENING);
  } catch (error) {
    // The still picture and the rest of the page do without.
    console.warn(error);
    document.querySelector(".big[data-watch]").remove();
    if (wanted) {
      document.body.classList.add("watching");
      $("caption").textContent = "This browser cannot draw the city, so it cannot show the fight.";
    }
    return;
  }
  city.classList.remove("still");
  resize();
  new ResizeObserver(resize).observe(city);
  new IntersectionObserver(([entry]) => {
    seen = entry.isIntersecting;
    before = performance.now();
    wake();
  }).observe(city);
  document.addEventListener("visibilitychange", () => ((before = performance.now()), wake()));
  view.canvas.addEventListener("webglcontextlost", () => ((reel = null), city.classList.add("still")));

  document.addEventListener("click", (event) => {
    const link = event.target.closest("[data-watch]");
    if (!link || event.metaKey || event.ctrlKey) return;
    event.preventDefault();
    opener = link;
    watch(link.dataset.watch);
  });
  $("leave").addEventListener("click", leave);
  $("play").addEventListener("click", () => {
    if (!playing && clock >= reel.last) clock = 0;
    playing = !playing;
    before = performance.now();
    stale = true;
    wake();
  });
  const jump = (frame) => {
    clock = Math.max(0, Math.min(reel.last, frame));
    playing = false;
    stale = true;
    wake();
  };
  $("time").addEventListener("input", () => jump(Number($("time").value)));
  addEventListener("keydown", (event) => event.key === "Escape" && watching && leave());
  // Dragging across the city drags time.
  let held = null;
  city.addEventListener("pointerdown", (event) => {
    if (!event.target.closest("a, button, input")) held = { x: event.clientX, clock };
  });
  addEventListener("pointermove", (event) => {
    if (held && Math.abs(event.clientX - held.x) > 6) jump(held.clock + ((event.clientX - held.x) / innerWidth) * reel.last);
  });
  for (const end of ["pointerup", "pointercancel"]) {
    addEventListener(end, () => {
      if (held && !watching && !still.matches) (playing = true), wake();
      held = null;
    });
  }
  if (from) $("leave").textContent = "Back to the ladder";
  if (wanted) watch(wanted);
})();
