import { drawBruh } from "./braille.js";

const movedSections = new Map([
  ["#faq", "/faq"],
  ["#subs", "/faq#subs"],
  ["#source", "/download#source"],
  ["#get", "/download"],
]);
const movedSection = movedSections.get(location.hash);
if (movedSection) location.replace(movedSection);

const reducedMotion = matchMedia("(prefers-reduced-motion: reduce)");

// The mascot resolves out of noise and turns toward the pointer. Redraws
// happen only on resize, during the reveal, and while the head is turning.

const BRUH_COLORS = { face: "#fada5e", mouth: "#fc4141" };
// How far the head turns at the pointer's farthest reach (1 = its full turn).
const LOOK_REACH = 0.7;
// Exponential smoothing time constant for the turn, in ms: about 200ms to
// settle, the same at 60 or 120 Hz and through dropped frames.
const LOOK_TAU_MS = 70;
const REVEAL_MS = 700;

/**
 * @typedef {object} Bruh
 * @property {HTMLCanvasElement} canvas
 * @property {CanvasRenderingContext2D} ctx
 * @property {number} width
 * @property {number} height
 * @property {import("./braille.js").Face} face
 * @property {{ x: number, y: number }} target  Where the pointer asks the head to look.
 * @property {number} reveal
 * @property {number} revealFrame
 * @property {boolean} visible
 */

/** @type {Bruh[]} */
const bruhs = [];
for (const canvas of document.querySelectorAll("canvas[data-bruh]")) {
  const ctx = canvas instanceof HTMLCanvasElement ? canvas.getContext("2d") : null;
  if (!ctx || !(canvas instanceof HTMLCanvasElement)) continue;
  bruhs.push({
    canvas,
    ctx,
    width: 0,
    height: 0,
    face: { cx: 0, cy: 0, r: 1, lookX: 0, lookY: 0 },
    target: { x: 0, y: 0 },
    reveal: reducedMotion.matches ? 1 : 0,
    revealFrame: 0,
    visible: false,
  });
}

/** @param {Bruh} bruh */
function layoutBruh(bruh) {
  const width = bruh.canvas.clientWidth;
  const height = bruh.canvas.clientHeight;
  const scale = Math.min(devicePixelRatio || 1, 2);
  bruh.canvas.width = Math.round(width * scale);
  bruh.canvas.height = Math.round(height * scale);
  bruh.ctx.setTransform(scale, 0, 0, scale, 0, 0);
  bruh.width = width;
  bruh.height = height;
  bruh.face.r = Math.min(width, height) * 0.4;
  bruh.face.cx = width / 2;
  bruh.face.cy = height / 2;
}

/** @param {Bruh} bruh */
function drawOne(bruh) {
  if (bruh.width === 0) return;
  drawBruh(bruh.ctx, bruh.width, bruh.height, bruh.face, { reveal: bruh.reveal, colors: BRUH_COLORS });
}

/** @param {Bruh} bruh */
function revealBruh(bruh) {
  if (reducedMotion.matches) {
    bruh.reveal = 1;
    drawOne(bruh);
    return;
  }
  if (bruh.reveal >= 1 || bruh.revealFrame) return;
  const start = performance.now();
  /** @param {number} now */
  const step = (now) => {
    const t = Math.min(1, (now - start) / REVEAL_MS);
    bruh.reveal = t === 1 ? 1 : 1 - (1 - t) ** 3;
    drawOne(bruh);
    bruh.revealFrame = t < 1 ? requestAnimationFrame(step) : 0;
  };
  bruh.revealFrame = requestAnimationFrame(step);
}

const bruhSeen = new IntersectionObserver((entries) => {
  for (const entry of entries) {
    const bruh = bruhs.find((candidate) => candidate.canvas === entry.target);
    if (!bruh) continue;
    bruh.visible = entry.isIntersecting;
    if (bruh.visible) {
      drawOne(bruh);
      revealBruh(bruh);
    }
  }
});
const bruhResized = new ResizeObserver((entries) => {
  for (const entry of entries) {
    const bruh = bruhs.find((candidate) => candidate.canvas === entry.target);
    if (!bruh) continue;
    layoutBruh(bruh);
    drawOne(bruh);
  }
});
for (const bruh of bruhs) {
  bruhSeen.observe(bruh.canvas);
  bruhResized.observe(bruh.canvas);
}

let lookFrame = 0;
let lastTurn = 0;
/** @param {number} now */
function turnHeads(now) {
  lookFrame = 0;
  // Frame-rate independent: cover 1 - e^(-dt/τ) of the remaining turn.
  const dt = lastTurn ? Math.min(64, now - lastTurn) : 16;
  lastTurn = now;
  const k = 1 - Math.exp(-dt / LOOK_TAU_MS);
  let turning = false;
  for (const bruh of bruhs) {
    if (!bruh.visible) continue;
    const dx = bruh.target.x - (bruh.face.lookX ?? 0);
    const dy = bruh.target.y - (bruh.face.lookY ?? 0);
    if (Math.abs(dx) < 0.001 && Math.abs(dy) < 0.001) continue;
    bruh.face.lookX = (bruh.face.lookX ?? 0) + dx * k;
    bruh.face.lookY = (bruh.face.lookY ?? 0) + dy * k;
    drawOne(bruh);
    turning = true;
  }
  if (turning) lookFrame = requestAnimationFrame(turnHeads);
  else lastTurn = 0;
}

document.addEventListener("pointermove", (event) => {
  // A still face under reduced motion; touch has no hover to follow.
  if (event.pointerType !== "mouse" || reducedMotion.matches) return;
  for (const bruh of bruhs) {
    if (!bruh.visible) continue;
    const rect = bruh.canvas.getBoundingClientRect();
    const dx = event.clientX - (rect.left + bruh.face.cx);
    const dy = event.clientY - (rect.top + bruh.face.cy);
    bruh.target.x = Math.max(-1, Math.min(1, dx / 480)) * LOOK_REACH;
    bruh.target.y = Math.max(-1, Math.min(1, dy / 360)) * LOOK_REACH;
  }
  lookFrame ||= requestAnimationFrame(turnHeads);
}, { passive: true });

// The pointer left the window: look ahead again.
document.documentElement.addEventListener("mouseleave", () => {
  if (reducedMotion.matches) return;
  for (const bruh of bruhs) bruh.target = { x: 0, y: 0 };
  lookFrame ||= requestAnimationFrame(turnHeads);
});

reducedMotion.addEventListener("change", () => {
  if (!reducedMotion.matches) return;
  cancelAnimationFrame(lookFrame);
  lookFrame = 0;
  lastTurn = 0;
  for (const bruh of bruhs) {
    cancelAnimationFrame(bruh.revealFrame);
    bruh.revealFrame = 0;
    bruh.reveal = 1;
    bruh.target = { x: 0, y: 0 };
    bruh.face.lookX = 0;
    bruh.face.lookY = 0;
    drawOne(bruh);
  }
});

// "Send to desktop" (phones and tablets, see public/os.js): the share sheet
// hands the link to AirDrop, Messages or Mail; without one, copy it.
for (const button of document.querySelectorAll("button[data-share]")) {
  if (!(button instanceof HTMLButtonElement)) continue;
  const label = button.querySelector("[data-label]");
  const text = label?.textContent ?? "";
  const status = button.parentElement?.querySelector("[data-share-status]");
  const fallback = button.parentElement?.querySelector("[data-share-url]");
  let reset = 0;
  button.addEventListener("click", async () => {
    if (button.getAttribute("aria-disabled") === "true") return;
    const link = { title: "bruhs", text: "bruhs, your local-first digital brain. Download it on your desktop.", url: "https://bruhs.ai/download" };
    clearTimeout(reset);
    if (label) label.textContent = text;
    if (status) status.textContent = "";
    button.setAttribute("aria-disabled", "true");
    try {
      if (navigator.share) {
        try {
          await navigator.share(link);
          return;
        } catch (error) {
          if (error instanceof DOMException && error.name === "AbortError") return;
        }
      }
      try {
        await navigator.clipboard.writeText(link.url);
        if (label) label.textContent = "Link copied";
        if (status) status.textContent = "Link copied. Open it on your desktop.";
      } catch {
        if (fallback instanceof HTMLInputElement) {
          fallback.hidden = false;
          if (document.activeElement === button || document.activeElement === document.body) {
            fallback.focus();
            fallback.select();
          }
        }
        if (status) status.textContent = "Select and copy the link to open it on your desktop.";
      }
    } finally {
      button.removeAttribute("aria-disabled");
    }
    reset = window.setTimeout(() => {
      if (label) label.textContent = text;
    }, 1600);
  });
}
