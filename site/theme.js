// Light or dark: follows the system until the visitor picks one. Loaded in the head,
// before the page is drawn, so a saved choice never flashes the other theme.
(() => {
  const root = document.documentElement;
  const system = matchMedia("(prefers-color-scheme: dark)");
  const preferred = () => (system.matches ? "dark" : "light");
  const current = () => root.dataset.theme || preferred();

  // Storage can be blocked; the switch still works for the current page.
  const storage = (use) => { try { return use(localStorage); } catch { return null; } };
  const saved = storage((s) => s.getItem("theme"));
  if (saved === "light" || saved === "dark") root.dataset.theme = saved;

  document.addEventListener("DOMContentLoaded", () => {
    const button = document.getElementById("theme");
    const label = () => {
      const text = `Switch to ${current() === "dark" ? "light" : "dark"} mode`;
      button.setAttribute("aria-label", text);
      button.title = text;
    };
    button.addEventListener("click", () => {
      const next = current() === "dark" ? "light" : "dark";
      if (next === preferred()) {
        delete root.dataset.theme;
        storage((s) => s.removeItem("theme"));
      } else {
        root.dataset.theme = next;
        storage((s) => s.setItem("theme", next));
      }
      label();
    });
    system.addEventListener("change", label);
    label();
    button.hidden = false;
  });
})();
