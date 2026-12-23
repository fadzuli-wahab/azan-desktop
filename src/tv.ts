// Android TV / Google TV: everything the remote control needs. The page runs
// on phones and TVs alike; on a TV the native side adds window.AzanTV
// (android/tv/AzanTv.kt) before the page loads.
interface Bridge {
  /** The page is ready to handle the Back button. */
  ready(): void;
  /** Exact alarms allowed, so the azan can start on time with the app closed. */
  canExact(): boolean;
  askExact(): boolean;
  /** Some low-memory TVs don't offer "display over other apps" at all. */
  overlaySupported(): boolean;
  canOverlay(): boolean;
  askOverlay(): boolean;
  keepOn(on: boolean): void;
}
declare global {
  interface Window {
    AzanTV?: Bridge;
    /** Called by the native Back button. True = handled, false = leave the app. */
    azanBack?: () => boolean;
  }
}

export const tvBridge = window.AzanTV;
export const TV = !!tvBridge;

const FOCUSABLE = "button, select, input, [tabindex='0']";
const shown = (el: HTMLElement) => !el.hidden && el.getClientRects().length > 0 && !(el as HTMLButtonElement).disabled;
const byId = (id: string) => document.getElementById(id);

/** The part of the page the remote can move in: an open list or card, else the page. */
function scope(): HTMLElement {
  for (const el of [byId("tv-picker"), byId("alert"), byId("dua")]) {
    if (el && !el.classList.contains("hidden")) return el;
  }
  return byId("view")!;
}

const items = (root: HTMLElement) => [...root.querySelectorAll<HTMLElement>(FOCUSABLE)].filter(shown);

function focusOn(el?: HTMLElement | null) {
  if (!el) return;
  el.focus({ preventScroll: true });
  // The first rows of a page also bring its heading into view.
  const top = el.closest("main") && items(byId("view")!).indexOf(el) <= 1;
  if (top) byId("view")!.scrollTop = 0;
  else el.scrollIntoView({ block: "center", inline: "nearest" });
}

/** Where the remote starts in each part of the page. */
function first(root: HTMLElement): HTMLElement | undefined {
  const all = items(root);
  const pick = root.id === "alert" ? "#alert-stop" : root.id === "dua" ? "#dua-close" : root.id === "tv-picker" ? ".on" : "#settings";
  return all.find((el) => el.matches(pick)) ?? all.find((el) => el.id !== "back") ?? all[0];
}

/** Moves the focus into the open card, or back to the page when it closes. */
export function tvFocus() {
  if (!TV) return;
  const root = scope();
  if (!root.contains(document.activeElement)) focusOn(first(root));
}

/** A way to find the same control again after the page is redrawn. */
function keyOf(el: Element | null): string | null {
  if (!(el instanceof HTMLElement) || !byId("view")!.contains(el)) return null;
  if (el.id) return `#${el.id}`;
  for (const a of ["key", "offset", "play", "reset"]) if (el.dataset[a]) return `[data-${a}="${el.dataset[a]}"]`;
  return null;
}

/** Redraws the page and puts the focus back where it was. */
export async function tvRedraw(draw: () => unknown) {
  if (!TV) return void draw();
  const key = keyOf(document.activeElement);
  await draw();
  // The TV's on-screen keyboard would take over the remote: numbers change with left and right.
  document.querySelectorAll<HTMLInputElement>("input[type=number]").forEach((el) => (el.readOnly = true));
  const root = scope();
  if (root.contains(document.activeElement)) return;
  focusOn((root.id === "view" && key ? items(root).find((el) => el.matches(key)) : null) ?? first(root));
}

function move(dx: number, dy: number) {
  const root = scope();
  const cur = document.activeElement as HTMLElement | null;
  if (!cur || !root.contains(cur)) return focusOn(first(root));
  const a = cur.getBoundingClientRect();
  let best: HTMLElement | null = null;
  let score = Infinity;
  for (const el of items(root)) {
    if (el === cur) continue;
    const b = el.getBoundingClientRect();
    const ahead = dx > 0 ? b.left - a.right : dx < 0 ? a.left - b.right : dy > 0 ? b.top - a.bottom : a.top - b.bottom;
    if (ahead < -4) continue;
    const gap = dx
      ? Math.max(0, b.top - a.bottom, a.top - b.bottom)
      : Math.max(0, b.left - a.right, a.left - b.right);
    if (dx && gap > 0) continue; // left and right stay in the row
    const centre = dx ? Math.abs(b.top + b.bottom - a.top - a.bottom) : Math.abs(b.left + b.right - a.left - a.right);
    const s = ahead + gap * 0.15 + centre * 0.02; // the nearest row wins
    if (s < score) [best, score] = [el, s];
  }
  if (best) focusOn(best);
}

/** Left and right change a slider or number, so no on-screen keyboard is needed. */
function step(el: HTMLInputElement, dir: number) {
  const n = (v: string, d: number) => (v === "" ? d : parseFloat(v));
  const by = n(el.step, 1);
  const v = Math.min(n(el.max, Infinity), Math.max(n(el.min, -Infinity), n(el.value, 0) + dir * by));
  el.value = String(Math.round(v * 1000) / 1000);
  el.dispatchEvent(new Event("input", { bubbles: true }));
  el.dispatchEvent(new Event("change", { bubbles: true }));
}

/** A full-height list in place of the small drop-down. */
function openPicker(select: HTMLSelectElement) {
  const label = select.closest("label")?.firstChild?.textContent?.trim() || "Choose";
  const box = document.createElement("div");
  box.id = "tv-picker";
  box.className = "alert";
  const card = document.createElement("div");
  card.className = "card glass";
  const h = document.createElement("h1");
  h.textContent = label;
  const list = document.createElement("div");
  list.className = "tv-list";
  for (const o of select.options) {
    const b = document.createElement("button");
    b.textContent = o.textContent;
    b.className = o.selected ? "on" : "";
    b.onclick = () => {
      closePicker(select);
      if (select.value === o.value) return;
      select.value = o.value;
      select.dispatchEvent(new Event("change", { bubbles: true }));
    };
    list.append(b);
  }
  card.append(h, list);
  box.append(card);
  document.body.append(box);
  backFromPicker = () => closePicker(select);
  focusOn(first(box));
}
let backFromPicker: (() => void) | null = null;
function closePicker(select: HTMLSelectElement) {
  byId("tv-picker")?.remove();
  backFromPicker = null;
  focusOn(select);
}

let idle: ReturnType<typeof setTimeout> | undefined;
/** Hides the focus ring when nobody is using the remote. */
function awake() {
  document.documentElement.classList.remove("idle");
  clearTimeout(idle);
  idle = setTimeout(() => document.documentElement.classList.add("idle"), 12000);
}

const ARROWS: Record<string, [number, number]> = {
  ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1],
};

function onKey(e: KeyboardEvent) {
  awake();
  const el = document.activeElement as HTMLElement | null;
  const arrow = ARROWS[e.key];
  if (arrow) {
    e.preventDefault();
    e.stopPropagation();
    if (arrow[0] && el instanceof HTMLInputElement && /range|number/.test(el.type) && scope().contains(el)) step(el, arrow[0]);
    else move(...arrow);
  } else if (e.key === "Enter" || e.key === "Select") {
    e.preventDefault();
    e.stopPropagation();
    if (e.repeat) return;
    if (!el || !scope().contains(el)) focusOn(first(scope()));
    else if (el instanceof HTMLSelectElement) openPicker(el);
    else el.click();
  } else if (/^Media(Play|Pause|PlayPause|Stop)$/.test(e.key)) {
    const stop = byId("alert-stop");
    if (stop && shown(stop)) stop.click();
  }
}

/** Keeps the TV from starting its screensaver. The picture moves a little each minute to protect the screen. */
export function tvKeepOn(on: boolean) {
  tvBridge?.keepOn(on);
}
let nudge = 0;
setInterval(() => {
  if (!TV) return;
  nudge = (nudge + 1) % 8;
  const a = (nudge / 8) * 2 * Math.PI;
  document.body.style.setProperty("--nx", `${Math.round(Math.cos(a) * 4)}px`);
  document.body.style.setProperty("--ny", `${Math.round(Math.sin(a) * 4)}px`);
}, 60000);

/** `up` closes the open card or goes up one page, and says whether there was anything to close. */
export function tvInit(up: () => boolean) {
  if (!TV) return;
  document.documentElement.classList.add("tv");
  window.addEventListener("keydown", onKey, true);
  window.azanBack = () => {
    awake();
    if (backFromPicker) {
      backFromPicker();
      return true;
    }
    return up();
  };
  tvBridge!.ready();
  awake();
}

/** Settings rows for playing the azan while something else is on the TV. */
export function tvBackgroundRows(): string {
  const row = (id: string, ok: boolean, title: string, note: string) =>
    `<div class="field glass"><label>${title} <button id="${id}" class="${ok ? "" : "primary"}">${ok ? "✓ Allowed" : "Allow"}</button></label><small>${note}</small></div>`;
  return (
    row("tv-exact", tvBridge!.canExact(), "Play the azan when Azan is closed",
      "Lets the azan start on time while you watch something else. In the TV’s settings, turn on Azan under Alarms &amp; reminders.") +
    (tvBridge!.overlaySupported()
      ? row("tv-overlay", tvBridge!.canOverlay(), "Show the azan screen over other apps",
          "Brings up the words of the azan at prayer time. Without it you hear the azan and see a short message.")
      : "") +
    `<p class="hint">The TV must be on. Azan does not switch on a TV that is off.</p>`
  );
}
