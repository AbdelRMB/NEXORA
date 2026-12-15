// Applies the saved theme and accent before the first render, so the window
// never flashes the wrong theme. Loaded synchronously from index.html (an
// external file, because the Content Security Policy forbids inline scripts).
(function () {
  var root = document.documentElement;
  var theme = "system";
  var accent = null;
  var reduceMotion = false;
  try {
    var saved = JSON.parse(localStorage.getItem("nexora.appearance") || "null");
    if (saved && saved.state) {
      theme = saved.state.theme || theme;
      accent = saved.state.accent || null;
      reduceMotion = saved.state.reduceMotion === true;
    }
  } catch {
    /* ignore corrupted storage */
  }
  if (theme === "system") {
    theme = window.matchMedia("(prefers-color-scheme: light)").matches ? "light" : "dark";
  }
  root.setAttribute("data-theme", theme);
  if (reduceMotion) {
    root.setAttribute("data-motion", "reduced");
  }
  if (accent && /^#[0-9a-f]{6}$/i.test(accent.color)) {
    root.style.setProperty("--nx-accent", accent.color);
    root.style.setProperty("--nx-accent-fg", accent.fg);
  }
})();
