// "Sync the words": one line at a time. The next line is shown big; the user
// taps the card (or presses Space) when they hear it begin. Undo fixes a slip.
import { invoke } from "@tauri-apps/api/core";
import { azanLines } from "./azan-text";

type Ctx = { slot: string; malay: boolean; back: () => void; onSaved: () => Promise<void> };

let taps: number[] = [];
let t0 = 0;
let running = false;
let saved = false;
let keyHandler: ((e: KeyboardEvent) => void) | null = null;

export function renderSync(view: HTMLElement, ctx: Ctx, icons: { back: string; play: string; stop: string }) {
  const subuh = ctx.slot === "fajr";
  const lines = azanLines(subuh);
  const total = lines.length;
  const n = taps.length;
  const done = n === total;
  const mean = (i: number) => (ctx.malay ? lines[i].ms : lines[i].en);
  const title = subuh ? "Subuh" : "Other prayers";

  let body: string;
  if (running && !done) {
    body = `
      <div class="sy-prog"><span>Line <b>${n + 1}</b> of ${total}</span><div class="sy-bar"><i style="width:${(n / total) * 100}%"></i></div></div>
      <button id="sy-card" class="sy-card glass" aria-label="Tap when you hear line ${n + 1}">
        <span class="sy-hint">Tap when you hear this</span>
        <span class="sy-big" lang="ar">${lines[n].ar}</span>
        <span class="sy-tr">${lines[n].tr}</span>
        <span class="sy-mean">${mean(n)}</span>
      </button>
      ${n + 1 < total ? `<div class="sy-next">Next: <span lang="ar">${lines[n + 1].ar}</span></div>` : `<div class="sy-next">Last line</div>`}
      <div class="row sy-ctl">
        <button id="sy-undo" ${n === 0 ? "disabled" : ""}>↶ Undo last tap</button>
        <button id="sy-cancel">${icons.stop} Stop</button>
      </div>
      <small class="sy-foot">Tip: you can also press the Space bar.</small>`;
  } else if (done) {
    body = `
      <div class="sy-prog"><span><b>${total}</b> of ${total} lines marked</span><div class="sy-bar"><i style="width:100%"></i></div></div>
      <div class="field glass sy-done">
        <b>${saved ? "✓ Saved" : "✓ All lines marked"}</b>
        <small>${saved ? "Press Check it to hear your azan with the words following along." : "Save it, then press Check it to see the words follow your azan."}</small>
      </div>
      <div class="row sy-ctl">
        ${saved ? `<button id="sy-check" class="primary">${icons.play} Check it</button>` : `<button id="sy-save" class="primary">Save</button>`}
        <button id="sy-start">Start again</button>
      </div>`;
  } else {
    body = `
      <div class="field glass sy-steps">
        <b>${title} recording</b>
        <ol>
          <li>Press <b>Start</b>. Your azan plays.</li>
          <li>One line shows on screen. <b>Tap it</b> when you hear it begin.</li>
          <li>The next line appears. Tapped too early or late? Press <b>Undo</b>.</li>
        </ol>
      </div>
      <button id="sy-start" class="primary sy-tap">${icons.play} Start</button>`;
  }

  view.innerHTML = `
    <div class="head"><button id="sy-back" class="icon" aria-label="Back">${icons.back}</button><h1>Sync the words</h1></div>
    ${body}
    <button id="sy-auto" class="wide sy-auto">Use automatic timing instead</button>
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
  const unhook = () => {
    if (keyHandler) document.removeEventListener("keydown", keyHandler);
    keyHandler = null;
  };
  const stop = async () => {
    running = false;
    unhook();
    await invoke("stop_azan").catch(() => {});
  };
  const tap = () => {
    if (!running || taps.length >= total) return;
    taps.push(Math.max(0, (performance.now() - t0) / 1000 - 0.15));
    if (taps.length === total) {
      running = false;
      unhook();
    }
    rerender();
  };

  $("sy-back")!.onclick = async () => {
    await stop();
    taps = [];
    saved = false;
    ctx.back();
  };
  const start = $("sy-start");
  if (start)
    start.onclick = async () => {
      taps = [];
      saved = false;
      await invoke("stop_azan").catch(() => {});
      try {
        await invoke("test_azan", { slot: ctx.slot === "all" ? null : ctx.slot });
        t0 = performance.now();
        running = true;
        unhook();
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
  const card = $("sy-card");
  if (card)
    card.onpointerdown = (e) => {
      e.preventDefault();
      card.classList.add("hit");
      tap();
    };
  const undo = $("sy-undo");
  if (undo)
    undo.onclick = () => {
      taps.pop();
      rerender();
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
        saved = true;
        rerender();
      } catch (e) {
        msg(String(e), true);
      }
    };
  const check = $("sy-check");
  if (check)
    check.onclick = async () => {
      try {
        await invoke("test_azan", { slot: ctx.slot === "all" ? null : ctx.slot });
      } catch (e) {
        msg(String(e), true);
      }
    };
  $("sy-auto")!.onclick = async () => {
    await stop();
    taps = [];
    saved = false;
    await invoke("clear_line_timing", { slot: ctx.slot });
    await ctx.onSaved();
    rerender();
    msg("Automatic timing is back on for this recording.");
  };
}
