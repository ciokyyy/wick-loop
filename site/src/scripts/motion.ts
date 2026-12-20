import { animate, createDrawable, createMotionPath, createTimeline, onScroll, scrambleText, splitText, stagger, utils } from "animejs";

type Playable = { play(): unknown; pause(): unknown };

const root = document.documentElement;
const reduced = matchMedia("(prefers-reduced-motion: reduce)").matches;
const finePointer = matchMedia("(pointer: fine)").matches;

const $$ = <T extends Element = HTMLElement>(sel: string, scope: ParentNode = document) => Array.from(scope.querySelectorAll<T>(sel));
const show = (els: Element[]) => els.forEach((el) => el.setAttribute("data-shown", ""));
// Not utils.cleanInlineStyles: it restores the opacity: 0 set by utils.set, leaving elements hidden.
const clear = (els: Element[]) => els.forEach((el) => ["opacity", "transform", "filter"].forEach((k) => (el as HTMLElement).style.removeProperty(k)));
const round = (v: number) => Math.round(v);

function onSeen(el: Element, fn: () => void, margin = "0px 0px -12% 0px") {
  const io = new IntersectionObserver((entries) => {
    if (!entries.some((e) => e.isIntersecting)) return;
    io.disconnect();
    fn();
  }, { rootMargin: margin });
  io.observe(el);
}

// Loops run only while on screen and while the tab is visible.
function whileVisible(el: Element, anim: Playable) {
  let inView = false;
  const sync = () => (inView && !document.hidden ? anim.play() : anim.pause());
  new IntersectionObserver((entries) => {
    inView = entries.some((e) => e.isIntersecting);
    sync();
  }).observe(el);
  document.addEventListener("visibilitychange", sync);
}

function rise(targets: Element[], delay = 0, step = 70) {
  if (!targets.length) return;
  utils.set(targets, { opacity: 0 });
  show(targets);
  animate(targets, {
    opacity: [0, 1],
    translateY: [28, 0],
    filter: ["blur(6px)", "blur(0px)"],
    duration: 900,
    delay: stagger(step, { start: delay }),
    ease: "outExpo",
    onComplete: () => clear(targets),
  });
}

function type(el: HTMLElement, rate: number, delay = 0) {
  const text = el.dataset.text ?? el.textContent ?? "";
  return animate(el, {
    innerHTML: scrambleText({ text, override: "", cursor: true, revealRate: rate, settleDuration: 160 }),
    delay,
    onBegin: () => (el.style.visibility = ""),
  });
}

function prepType(el: HTMLElement) {
  el.dataset.text = el.textContent ?? "";
  el.style.visibility = "hidden";
}

function countUp(el: HTMLElement, delay = 0, duration = 1400) {
  const n = Number(el.dataset.count);
  return animate(el, { innerHTML: [0, n], modifier: round, duration, delay, ease: "outExpo" });
}

function hero() {
  const section = document.querySelector<HTMLElement>("[data-hero]");
  if (!section) return;
  const h1 = section.querySelector<HTMLElement>("h1");
  const words = h1 ? splitText(h1, { words: true }).words : [];
  const blocks = $$("[data-h]", section).filter((el) => el !== h1);
  const left = $$("[data-hg=l] > *", section);
  const right = $$("[data-hg=r] > *", section);
  const stacked = $$("[data-hg=u] > *", section);
  const wires = $$<SVGSVGElement>("svg.wire", section);
  const inWires = wires.filter((w) => w.querySelector(".pulse-left"));
  const outWires = wires.filter((w) => w.querySelector(".pulse-right"));
  const strokes = (ws: SVGSVGElement[]) => createDrawable(ws.flatMap((w) => $$<SVGPathElement>("path:not(.wire-pulse)", w)));
  const cards = $$("[data-card]", section);
  const rows = $$("[data-card] > div", section);
  const leds = $$('[data-card] span[class*="size-[7px]"]', section);
  const counts = $$("[data-count]", section);
  const scrambles = $$("[data-scramble]", section);

  utils.set([...words, ...blocks, ...cards, ...rows], { opacity: 0 });
  utils.set([...left, ...right, ...stacked], { opacity: 0 });
  utils.set(leds, { scale: 0 });
  counts.forEach((el) => (el.textContent = "0"));
  show([h1, ...blocks, ...cards, ...wires, ...$$("[data-hg]", section)].filter(Boolean) as Element[]);

  const tl = createTimeline({ defaults: { ease: "outExpo", duration: 900 } })
    .add(words, { opacity: [0, 1], translateY: ["0.45em", "0em"], filter: ["blur(8px)", "blur(0px)"], delay: stagger(55) }, 100)
    .add(blocks.slice(0, 1), { opacity: [0, 1], translateY: [20, 0], filter: ["blur(6px)", "blur(0px)"] }, 420)
    .add(left, { opacity: [0, 1], translateX: [-24, 0], delay: stagger(80) }, 550)
    .add(stacked, { opacity: [0, 1], translateY: [16, 0], delay: stagger(60) }, 550)
    .add(strokes(inWires), { draw: ["0 0", "0 1"], duration: 900, ease: "inOutQuart" }, 700)
    .add(cards, { opacity: [0, 1], scale: [0.94, 1], translateY: [24, 0], duration: 1100 }, 900)
    .add(rows, { opacity: [0, 1], translateX: [-10, 0], delay: stagger(70) }, 1050)
    .add(leds, { scale: [0, 1], ease: "outElastic(1, .5)", duration: 1000, delay: stagger(70) }, 1150)
    .add(strokes(outWires), { draw: ["0 0", "0 1"], duration: 900, ease: "inOutQuart" }, 1350)
    .add(right, { opacity: [0, 1], translateX: [24, 0], delay: stagger(70) }, 1500)
    .add(blocks.slice(1), { opacity: [0, 1], translateY: [20, 0], filter: ["blur(6px)", "blur(0px)"], delay: stagger(90) }, 1600);
  counts.forEach((el) => tl.sync(countUp(el), 1150));
  scrambles.forEach((el) => tl.add(el, { innerHTML: scrambleText({ text: el.textContent ?? "", chars: "a-z", revealRate: 18, settleDuration: 260 }) }, 1300));
  tl.call(() => {
    clear([...words, ...blocks, ...cards, ...rows, ...left, ...right, ...stacked, ...leds]);
    pulseLoop(section, wires);
  }, 2500);
}

// The ember live path pulses: agent, through the card LEDs, out to the wire format.
function pulseLoop(section: HTMLElement, wires: SVGSVGElement[]) {
  const loop = createTimeline({ loop: true, loopDelay: 2600, autoplay: false })
    .add(".pulse-left", { strokeDashoffset: [0, -100], opacity: [0, 1, 1, 1, 0], duration: 900, ease: "inOutQuad" }, 0)
    .add('[data-led="fold"]', { scale: [1, 1.8, 1], duration: 380, ease: "outQuad" }, 790)
    .add('[data-led="steer"]', { scale: [1, 1.8, 1], duration: 380, ease: "outQuad" }, 880)
    .add(".pulse-right", { strokeDashoffset: [0, -100], opacity: [0, 1, 1, 1, 0], duration: 900, ease: "inOutQuad" }, 950);
  wires.forEach((w) => w.setAttribute("data-motion", "on"));
  whileVisible(section, loop);
}

function spotlight() {
  if (!finePointer) return;
  $$("[data-spot]").forEach((spot) => {
    const host = spot.parentElement;
    if (!host) return;
    const at = (e: PointerEvent) => {
      const r = host.getBoundingClientRect();
      return { x: e.clientX - r.left, y: e.clientY - r.top };
    };
    host.addEventListener("pointerenter", (e) => {
      const p = at(e);
      utils.set(spot, { "--mx": `${p.x}px`, "--my": `${p.y}px` });
      animate(spot, { opacity: 1, duration: 500, ease: "outQuad" });
    });
    host.addEventListener("pointermove", (e) => {
      const p = at(e);
      animate(spot, { "--mx": `${p.x}px`, "--my": `${p.y}px`, duration: 500, ease: "outQuad" });
    });
    host.addEventListener("pointerleave", () => animate(spot, { opacity: 0, duration: 600, ease: "outQuad" }));
  });
}

function magnets() {
  if (!finePointer) return;
  $$("[data-magnet]").forEach((el) => {
    el.addEventListener("pointermove", (e) => {
      const r = el.getBoundingClientRect();
      const dx = e.clientX - (r.left + r.width / 2);
      const dy = e.clientY - (r.top + r.height / 2);
      animate(el, { translateX: dx * 0.25, translateY: dy * 0.35, duration: 400, ease: "outExpo" });
    });
    el.addEventListener("pointerleave", () => animate(el, { translateX: 0, translateY: 0, duration: 900, ease: "outElastic(1, .4)" }));
  });
}

function headings() {
  $$("main section:not([data-hero]) h2").forEach((h2) => {
    const words = splitText(h2, { words: true }).words;
    utils.set(words, { opacity: 0 });
    const lede = h2.nextElementSibling?.tagName === "P" ? [h2.nextElementSibling] : [];
    utils.set(lede, { opacity: 0 });
    onSeen(h2, () => {
      animate(words, {
        opacity: [0, 1],
        translateY: ["0.5em", "0em"],
        filter: ["blur(8px)", "blur(0px)"],
        rotate: [2, 0],
        duration: 1000,
        delay: stagger(60),
        ease: "outExpo",
        onComplete: () => clear(words),
      });
      rise(lede, 250);
    });
  });
}

function numbers() {
  $$("#how [data-num], [data-feature-rows] > .grid > span:first-child").forEach((el) => {
    prepType(el);
    onSeen(el, () => animate(el, {
      innerHTML: scrambleText({ text: el.dataset.text, chars: "a-z0-9", override: "", revealRate: 30, settleDuration: 400 }),
      delay: 200,
      onBegin: () => (el.style.visibility = ""),
    }));
  });
}

function typers() {
  const rates = new Map<HTMLElement, number>();
  $$("[data-type]").forEach((el) => {
    if (el.closest("[data-type-group], [data-fold-viz]")) return;
    prepType(el);
    const rate = el.closest("pre") ? 220 : 90;
    rates.set(el, rate);
    onSeen(el, () => type(el, rate, 350));
  });
  $$("[data-type-group]").forEach((group) => {
    const lines = $$("[data-type]", group);
    lines.forEach(prepType);
    onSeen(group, () => {
      let at = 400;
      lines.forEach((el) => {
        type(el, 110, at);
        at += ((el.dataset.text?.length ?? 0) / 110) * 1000 + 200;
      });
    });
  });
}

function reveals() {
  $$("[data-r]").forEach((el) => {
    utils.set(el, { opacity: 0 });
    onSeen(el, () => rise([el]));
  });
  $$("[data-stagger]").forEach((list) => {
    const items = Array.from(list.children);
    utils.set(items, { opacity: 0 });
    onSeen(list, () => rise(items, 0, 80));
  });
  $$<HTMLElement>("main section:not([data-hero]) [data-count]").forEach((el) => {
    el.textContent = "0";
    onSeen(el, () => countUp(el, 300, 1200));
  });
}

function foldViz() {
  const viz = document.querySelector<HTMLElement>("[data-fold-viz]");
  if (!viz) return;
  const sent = $$("[data-sent] > span", viz);
  const folded = $$("[data-fold]", viz);
  const kept = $$("[data-kept] > span", viz);
  const block = viz.querySelector<HTMLElement>("[data-block]");
  const label = block?.querySelector<HTMLElement>("[data-type]");
  utils.set([...sent, ...kept], { scaleY: 0, transformOrigin: "50% 100%" });
  utils.set(folded, { backgroundColor: "rgba(141,148,173,0.35)" });
  if (block) utils.set(block, { opacity: 0 });
  if (label) prepType(label);
  onSeen(viz, () => {
    const tl = createTimeline({ defaults: { ease: "outExpo" } })
      .add(sent, { scaleY: [0, 1], duration: 700, delay: stagger(14) }, 0)
      .add(folded, { backgroundColor: "rgba(235,83,36,0.75)", duration: 500, ease: "outQuad", delay: stagger(18, { from: "center" }) }, 1000)
      .add(folded, { scaleY: 0.3, duration: 700, delay: stagger(12, { from: "center" }) }, 1700)
      .add(kept, { scaleY: [0, 1], duration: 700, delay: stagger(20) }, 1900);
    if (block) tl.add(block, { opacity: [0, 1], translateY: [8, 0], duration: 700 }, 2300);
    if (label) tl.call(() => type(label, 60), 2400);
  }, "0px 0px -20% 0px");
}

function fanout() {
  const box = document.querySelector<HTMLElement>("[data-fanout]");
  if (!box) return;
  const paths = $$<SVGPathElement>("path", box);
  const dots = $$<SVGCircleElement>("[data-dot]", box);
  const nodes = $$<SVGRectElement>("[data-node]", box);
  const reply = box.querySelector<HTMLElement>("[data-reply]");
  const loop = createTimeline({ loop: true, loopDelay: 1400, autoplay: false });
  dots.forEach((dot, i) => {
    const { translateX, translateY } = createMotionPath(paths[i]);
    loop.add(dot, { translateX, translateY, opacity: [0, 1, 1, 0], duration: 1600, ease: "inOutSine" }, i * 70);
    loop.add(nodes[i], { fill: ["#111A33", "#EB5324", "#111A33"], duration: 500, ease: "outQuad" }, i * 70 + 650);
  });
  if (reply) loop.add(reply, { color: ["#C6CCE0", "#EB5324", "#C6CCE0"], duration: 700, ease: "outQuad" }, 1500);
  whileVisible(box, loop);
}

function featureRail() {
  const col = document.querySelector<HTMLElement>("[data-feature-rows]");
  const line = col?.querySelector<HTMLElement>("[data-progress-line]");
  if (!col || !line) return;
  animate(line, { scaleY: [0, 1], ease: "linear", autoplay: onScroll({ target: col, enter: "center start", leave: "center end", sync: 0.3 }) });
  const io = new IntersectionObserver((entries) => {
    entries.forEach((e) => e.target.toggleAttribute("data-active", e.isIntersecting));
  }, { rootMargin: "-45% 0px -45% 0px" });
  $$(":scope > .grid", col).forEach((row) => io.observe(row));
}

// On switches start off, then flip on one by one once the list is on screen.
function switchWave() {
  const list = document.querySelector<HTMLElement>("#plugins [data-stagger]");
  if (!list) return;
  const on = $$<HTMLButtonElement>('.plugin-switch[aria-checked="true"]', list);
  on.forEach((b) => {
    b.setAttribute("data-pre", "");
    const t = b.querySelector<HTMLElement>("[data-switch-text]");
    if (t) t.textContent = "Off";
  });
  onSeen(list, () => on.forEach((b, i) => setTimeout(() => {
    b.removeAttribute("data-pre");
    const t = b.querySelector<HTMLElement>("[data-switch-text]");
    if (t) t.textContent = b.getAttribute("aria-checked") === "true" ? "On" : "Off";
  }, 700 + i * 110)));
}

function wordmark() {
  const mark = document.querySelector<HTMLElement>("[data-wordmark]");
  if (!mark) return;
  animate(mark.children, {
    translateY: ["70%", "0%"],
    delay: stagger(80),
    ease: "linear",
    autoplay: onScroll({ target: mark, enter: "end start", leave: "end end", sync: 0.4 }),
  });
}

function scrollProgress() {
  const bar = document.querySelector<HTMLElement>("[data-scroll-progress]");
  if (!bar) return;
  animate(bar, { scaleX: [0, 1], ease: "linear", autoplay: onScroll({ target: document.body, enter: "start start", leave: "end end", sync: true }) });
}

if (!reduced) {
  root.dataset.motion = "ready";
  hero();
  headings();
  reveals();
  numbers();
  typers();
  foldViz();
  fanout();
  featureRail();
  switchWave();
  wordmark();
  scrollProgress();
  spotlight();
  magnets();
}
