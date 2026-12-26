(() => {
  "use strict";
  const { state, saveStore, esc, showSnack } = window.rgb;
  const call = (c, a) => window.__TAURI__?.core?.invoke(c, a);
  const accentHex = () => getComputedStyle(document.documentElement).getPropertyValue("--accent").trim() || "#8ec5cc";
  const osd = (text) => call("osd", { text, accent: accentHex() });

  let auto = { rules: [], idleMin: 5, idleOn: false, batteryOn: false };
  try {
    const parsed = JSON.parse(localStorage.getItem("rgb.auto") || "null");
    if (parsed && typeof parsed === "object") {
      auto.rules = Array.isArray(parsed.rules) ? parsed.rules.filter((r) => r && typeof r.app === "string" && typeof r.theme === "string") : [];
      auto.idleMin = Math.max(1, Math.min(120, Number(parsed.idleMin) || 5));
      auto.idleOn = !!parsed.idleOn;
      auto.batteryOn = !!parsed.batteryOn;
    }
  } catch (_) {}
  const keep = () => {
    try { localStorage.setItem("rgb.auto", JSON.stringify(auto)); } catch (_) {}
  };
  const themeName = (id) => state.themes.find((t) => String(t.id) === String(id))?.name ?? "Theme";

  // OSD popups for hardware macros, theme switches, and Fn+F12
  const origMacro = window.rgbMacro;
  const origTheme = window.rgbTheme;
  const origRestore = window.rgbRestore;
  const origFnF12 = window.rgbFnF12;
  const WORDS = {
    MediaPlayPause: "Play / Pause",
    MediaNext: "Next track",
    MediaPrev: "Previous track",
    MediaStop: "Stop",
    VolumeMute: "Mute",
    VolumeUp: "Volume up",
    VolumeDown: "Volume down",
  };

  window.rgbMacro = (k, g) => {
    const act = state.macros?.[k]?.[g]?.action || "";
    origMacro(k, g);
    if (act.startsWith("Theme:")) osd("Theme: " + themeName(act.slice(6)));
    else if (act === "CycleThemes") osd("Theme: " + themeName(state.activeThemeId));
    else if (WORDS[act]) osd(WORDS[act]);
    else if (act === "StealthToggle") osd(state.stealth ? "Lights off" : "Lights on");
  };
  window.rgbTheme = (id) => {
    origTheme(id);
    osd("Theme: " + themeName(id));
  };
  if (origFnF12) {
    window.rgbFnF12 = () => {
      origFnF12();
      osd(state.kb.bright > 0 ? "Brightness: " + Math.round(state.kb.bright) + "%" : "Brightness: Off");
    };
  }
  document.getElementById("btn-test-fn-f12")?.addEventListener("click", () => {
    osd(state.kb.bright > 0 ? "Brightness: " + Math.round(state.kb.bright) + "%" : "Brightness: Off");
  });

  // Per-app auto-themes (respects manual overrides) + idle & battery dimming
  let dim = null;
  let prevThemeId = null;
  let appliedAutoThemeId = null;
  let lastApp = "";

  window.rgbRestore = () => {
    dim = null;
    origRestore();
  };
  window.rgbNotifyLightingChanged = () => {
    dim = null;
  };
  window.rgbTick = (idle, battery, app) => {
    if (app && app !== "m17r2-rgb.exe") {
      if (app !== lastApp) {
        lastApp = app;
        const hint = document.getElementById("x-last-app");
        if (hint) {
          hint.textContent = "Use " + app;
          hint.classList.remove("hidden");
        }
      }
      const rule = auto.rules.find((r) => r.app === app);
      if (rule) {
        if (prevThemeId === null) prevThemeId = String(state.activeThemeId);
        if (String(state.activeThemeId) !== String(rule.theme) && appliedAutoThemeId !== String(rule.theme)) {
          appliedAutoThemeId = String(rule.theme);
          origTheme(rule.theme);
          osd("Auto: " + themeName(rule.theme));
        }
      } else if (prevThemeId !== null) {
        // Only revert if the user didn't manually switch away from the auto-applied theme.
        if (String(state.activeThemeId) === appliedAutoThemeId) {
          origTheme(prevThemeId);
        }
        prevThemeId = null;
        appliedAutoThemeId = null;
      }
    }
    if (state.stealth) return;
    const want = auto.idleOn && idle >= auto.idleMin * 60 ? 10 : auto.batteryOn && battery ? 40 : null;
    if (want !== dim) {
      dim = want;
      call("set_dim", { percent: want });
    }
  };

  // Native-styled Automation & Backup card on the Themes page (uses design tokens!)
  const host = document.querySelector("#pane-0 .page-inner");
  if (!host) return;
  const card = document.createElement("div");
  card.className = "card";
  card.id = "x-card";
  card.innerHTML = `
    <div class="card-head">
      <div>
        <h2>Automation &amp; Backup</h2>
        <p class="caption">Automatic dimming, per-app theme switching, and JSON backup (<span class="mono">Ctrl+Alt+R</span> opens the window anywhere).</p>
      </div>
    </div>
    <div class="x-rows">
      <div class="x-row">
        <label class="m3-switch">
          <input type="checkbox" id="x-idle" />
          <span class="m3-track"><span class="m3-thumb"></span></span>
          <span>Dim to 10% when idle for</span>
        </label>
        <input type="number" id="x-min" class="x-num" min="1" max="120" aria-label="Idle minutes" />
        <span class="caption">minutes</span>
        <span class="x-spacer"></span>
        <label class="m3-switch">
          <input type="checkbox" id="x-bat" />
          <span class="m3-track"><span class="m3-thumb"></span></span>
          <span>Dim to 40% on battery</span>
        </label>
      </div>
      <div class="x-row x-col">
        <div class="card-head">
          <h3>Per-App Themes</h3>
          <button type="button" class="btn xs ghost hidden" id="x-last-app"></button>
        </div>
        <div class="x-form">
          <input type="text" id="x-app" placeholder="game.exe" aria-label="Program name" />
          <select id="x-theme" aria-label="Theme"></select>
          <button type="button" class="btn sm tonal" id="x-add">Add Rule</button>
        </div>
        <div id="x-rules" class="x-rules"></div>
      </div>
      <div class="x-row">
        <h3 style="margin:0;font-size:13.5px;">Backup</h3>
        <button type="button" class="btn sm" id="x-exp">Export JSON</button>
        <button type="button" class="btn sm" id="x-imp">Import JSON</button>
        <span class="caption" id="x-msg"></span>
      </div>
    </div>`;
  host.append(card);

  const $ = (id) => document.getElementById(id);
  $("x-idle").checked = auto.idleOn;
  $("x-bat").checked = auto.batteryOn;
  $("x-min").value = auto.idleMin;

  const syncAuto = () => {
    auto.idleOn = $("x-idle").checked;
    auto.batteryOn = $("x-bat").checked;
    auto.idleMin = Math.max(1, Math.min(120, Number($("x-min").value) || 5));
    $("x-min").value = auto.idleMin;
    keep();
  };
  $("x-idle").onchange = syncAuto;
  $("x-bat").onchange = syncAuto;
  $("x-min").onchange = syncAuto;

  const syncThemeOptions = () => {
    const sel = $("x-theme");
    const prev = sel.value;
    sel.replaceChildren(...state.themes.map((t) => new Option(t.name, t.id)));
    if (prev && state.themes.some((t) => String(t.id) === prev)) sel.value = prev;
  };
  const drawRules = () => {
    const box = $("x-rules");
    if (!auto.rules.length) {
      box.innerHTML = `<span class="caption">No per-app rules yet. Switch to an app, then click back here to fill its exe name.</span>`;
      return;
    }
    box.replaceChildren(
      ...auto.rules.map((r, i) => {
        const b = document.createElement("button");
        b.type = "button";
        b.className = "btn xs ghost x-rule-chip";
        b.innerHTML = `<span class="mono">${esc(r.app)}</span> <span style="opacity:.55">→</span> <span>${esc(themeName(r.theme))}</span> <span style="opacity:.6;margin-left:2px;">✕</span>`;
        b.title = "Remove rule";
        b.onclick = () => {
          auto.rules.splice(i, 1);
          keep();
          drawRules();
        };
        return b;
      })
    );
  };

  window.rgbSyncExtrasThemes = syncThemeOptions;
  $("x-theme").onfocus = syncThemeOptions;
  $("x-last-app").onclick = () => {
    if (lastApp) $("x-app").value = lastApp;
  };
  $("x-app").onkeydown = (e) => {
    if (e.key === "Enter") $("x-add").click();
  };
  $("x-add").onclick = () => {
    const app = $("x-app").value.trim().toLowerCase();
    if (!app) {
      showSnack("Enter an executable name (e.g. game.exe).");
      return;
    }
    if (!$("x-theme").value) return;
    auto.rules = auto.rules.filter((r) => r.app !== app).concat({ app, theme: $("x-theme").value });
    $("x-app").value = "";
    keep();
    drawRules();
    showSnack(`Added rule for ${app}.`);
  };
  syncThemeOptions();
  drawRules();

  // Safe JSON backup export & validated import
  const FIELDS = ["themes", "activeThemeId", "macros", "holdMs", "accentId", "settings", "hwPwr"];
  $("x-exp").onclick = async () => {
    if (!call) {
      $("x-msg").textContent = "Export is available in the desktop app.";
      return;
    }
    const data = { version: 2, auto };
    FIELDS.forEach((f) => (data[f] = state[f]));
    try {
      const path = await call("export_backup", { data: JSON.stringify(data, null, 2) });
      $("x-msg").textContent = "Saved to " + path;
      showSnack("Backup exported.");
    } catch (e) {
      $("x-msg").textContent = "Export failed: " + e;
    }
  };
  $("x-imp").onclick = async () => {
    if (!call) {
      $("x-msg").textContent = "Import is available in the desktop app.";
      return;
    }
    try {
      const raw = await call("import_backup");
      const data = JSON.parse(raw);
      if (!data || !Array.isArray(data.themes) || !data.themes.length || !data.macros || typeof data.macros !== "object") {
        throw "file does not look like a valid m17 R2 RGB backup";
      }
      // Flag any CustomCmd entries inside imported backups so nothing executes silently.
      const customCmds = [];
      for (const [k, binds] of Object.entries(data.macros)) {
        for (const g of ["tap", "long"]) {
          const b = binds?.[g];
          if (b && b.action === "CustomCmd" && String(b.custom || "").trim()) {
            customCmds.push(`${k.toUpperCase()} (${g}): ${b.custom}`);
          }
        }
      }
      if (customCmds.length) {
        const keepCustom = confirm(
          "This backup contains custom shell/app launch commands:\n\n" +
            customCmds.join("\n") +
            "\n\nClick OK to import them, or Cancel to strip custom commands and keep everything else."
        );
        if (!keepCustom) {
          for (const binds of Object.values(data.macros)) {
            for (const g of ["tap", "long"]) {
              if (binds?.[g]?.action === "CustomCmd") {
                binds[g].action = "None";
                binds[g].custom = "";
              }
            }
          }
        }
      }
      FIELDS.forEach((f) => {
        if (data[f] !== undefined) state[f] = data[f];
      });
      if (data.auto && typeof data.auto === "object") {
        auto = {
          rules: Array.isArray(data.auto.rules) ? data.auto.rules.filter((r) => r && typeof r.app === "string" && typeof r.theme === "string") : [],
          idleMin: Math.max(1, Math.min(120, Number(data.auto.idleMin) || 5)),
          idleOn: !!data.auto.idleOn,
          batteryOn: !!data.auto.batteryOn,
        };
      }
      keep();
      saveStore();
      location.reload();
    } catch (e) {
      $("x-msg").textContent = "Import failed: " + e;
    }
  };
})();
