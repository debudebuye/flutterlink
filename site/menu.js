// Menus for small screens: the header links on every page, and the list of
// sections in the docs. Without JavaScript all links are simply shown.
(() => {
  // Opens and closes `panel`, which the style sheet hides until `holder` is open.
  const toggle = (button, panel, holder) => {
    const set = (open) => {
      holder.classList.toggle("open", open);
      button.setAttribute("aria-expanded", open);
      // A long list opens at the section being read.
      const current = open && panel.querySelector("[aria-current]");
      if (current) panel.scrollTop = current.offsetTop - panel.clientHeight / 2;
    };
    button.type = "button";
    button.setAttribute("aria-controls", panel.id);
    button.addEventListener("click", () => set(!holder.classList.contains("open")));
    panel.addEventListener("click", (event) => { if (event.target.closest("a")) set(false); });
    document.addEventListener("click", (event) => {
      if (!button.contains(event.target) && !panel.contains(event.target)) set(false);
    });
    document.addEventListener("keydown", (event) => {
      if (event.key !== "Escape" || !holder.classList.contains("open")) return;
      set(false);
      button.focus();
    });
    set(false);
  };

  const top = document.querySelector(".top");
  const links = top.querySelector("nav");
  const tools = top.querySelector(".tools");
  // A small header has no room for these, so the menu repeats them.
  for (const link of tools.querySelectorAll("a")) {
    const copy = document.createElement("a");
    copy.href = link.getAttribute("href");
    copy.textContent = link.title || link.textContent;
    copy.className = "extra";
    links.append(copy);
  }
  const button = document.createElement("button");
  button.className = "icon menu";
  button.setAttribute("aria-label", "Menu");
  button.innerHTML = '<svg viewBox="0 0 24 24" aria-hidden="true"><path class="bars" d="M4 7h16M4 12h16M4 17h16"/><path class="cross" d="M6 6l12 12M18 6 6 18"/></svg>';
  links.id = "menu";
  tools.append(button);
  top.classList.add("has-menu");
  toggle(button, links, top);

  const contents = document.querySelector(".contents");
  if (!contents) return;
  const holder = document.createElement("div");
  holder.className = "contents-holder";
  const show = document.createElement("button");
  show.className = "contents-button";
  show.textContent = "Contents";
  contents.id = "contents";
  contents.before(holder);
  holder.append(show, contents);
  toggle(show, contents, holder);
})();
