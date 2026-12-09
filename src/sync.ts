// "Sync the words": the user taps once as each line of their recording begins.
// Used when automatic detection doesn't line up with an unusual recording.
import { invoke } from "@tauri-apps/api/core";
import { azanLines } from "./azan-text";

type Ctx = { slot: string; malay: boolean; back: () => void; onSaved: () => Promise<void> };

let taps: number[] = [];
let t0 = 0;
let running = false;
let keyHandler: ((e: KeyboardEvent) => void) | null = null;

export function renderSync(view: HTMLElement, ctx: Ctx, icons: { back: string; play: string; stop: string }) {
  const subuh = ctx.slot === "fajr";
  const lines = azanLines(subuh);
  const title = subuh ? "Subuh" : "Other prayers";
  const done = taps.length === lines.length;
  const next = taps.length;

  view.innerHTML = `
    <div class="head"><button id="sy-back" class="icon" aria-label="Back">${icons.back}</button><h1>Sync the words</h1></div>
    <div class="field glass sy-intro">
      <b>${title} recording</b>
      <small>Press Start. Your azan plays. Tap the big button (or press Space) each time a new line begins, starting with the first. It takes one listen and is saved for this recording.</small>
    </div>
    <div class="sy-list" id="sy-list">
      ${lines
        .map(
          (l, i) => `<div class="sy-line ${i < next ? "done" : ""} ${i === next && running ? "on" : ""}" data-i="${i}">
            <span class="sy-n">${i + 1}</span>
            <span class="sy-txt"><span class="sy-ar" lang="ar">${l.ar}</span><span class="sy-tr">${l.tr}</span></span>
            <span class="sy-t">${i < next ? taps[i].toFixed(1) + "s" : ""}</span>
          </div>`,
        )
        .join("")}
    </div>
    ${
      running
        ? `<button id="sy-tap" class="primary sy-tap">${next < lines.length ? `Tap: line ${next + 1} starts now` : "All lines marked"}</button>
           <div class="row" style="justify-content:center"><button id="sy-cancel">${icons.stop} Stop</button></div>`
        : done
          ? `<div class="row" style="justify-content:center;gap:10px"><button id="sy-save" class="primary">Save timings</button><button id="sy-start">Redo</button></div>`
          : `<button id="sy-start" class="primary sy-tap">${icons.play} Start</button>`
    }
    <button id="sy-auto" class="wide">Use automatic timing instead</button>
    <div id="sy-msg" class="msg"></div>`;

  const $ = (id: string) => document.getElementById(id);
  const rerender = () => renderSync(view, ctx, icons);
  const msg = (t: string, err = false) => {
    const m = $("sy-msg");
    if (m) {
      m.textContent = t;
      m.className = err ? "msg err" : "msg";
    }
  };
  const stop = async () => {
    running = false;
    if (keyHandler) document.removeEventListener("keydown", keyHandler);
    keyHandler = null;
    await invoke("stop_azan").catch(() => {});
  };
  const tap = () => {
    if (!running || taps.length >= lines.length) return;
    taps.push(Math.max(0, (performance.now() - t0) / 1000 - 0.15));
    if (taps.length === lines.length) {
      running = false;
      if (keyHandler) document.removeEventListener("keydown", keyHandler);
      keyHandler = null;
    }
    rerender();
    $("sy-list")?.querySelector(`[data-i="${Math.min(taps.length, lines.length - 1)}"]`)?.scrollIntoView({ block: "center", behavior: "smooth" });
  };

  $("sy-back")!.onclick = async () => {
    await stop();
    taps = [];
    ctx.back();
  };
  const start = $("sy-start");
  if (start)
    start.onclick = async () => {
      taps = [];
      try {
        await invoke("test_azan", { slot: ctx.slot === "all" ? null : ctx.slot });
        t0 = performance.now();
        running = true;
        keyHandler = (e) => {
          if (e.code === "Space" || e.code === "Enter") {
            e.preventDefault();
            tap();
          }
        };
        document.addEventListener("keydown", keyHandler);
        rerender();
      } catch (e) {
        msg(String(e), true);
      }
    };
  const tapBtn = $("sy-tap");
  if (tapBtn && running) tapBtn.onpointerdown = (e) => {
    e.preventDefault();
    tap();
  };
  const cancel = $("sy-cancel");
  if (cancel)
    cancel.onclick = async () => {
      await stop();
      taps = [];
      rerender();
    };
  const save = $("sy-save");
  if (save)
    save.onclick = async () => {
      try {
        await invoke("save_line_timing", { slot: ctx.slot, starts: taps });
        await invoke("stop_azan").catch(() => {});
        await ctx.onSaved();
        taps = [];
        rerender();
        msg("Saved. Press Play in Settings to see the words follow your recording.");
      } catch (e) {
        msg(String(e), true);
      }
    };
  $("sy-auto")!.onclick = async () => {
    await stop();
    taps = [];
    await invoke("clear_line_timing", { slot: ctx.slot });
    await ctx.onSaved();
    rerender();
    msg("Automatic timing is back on for this recording.");
  };
}
