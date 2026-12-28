// Install tabs and an install button for the visitor's system.
// Without JavaScript every install panel is simply shown.
(() => {
  const agent = navigator.userAgent;
  const system = /Windows/.test(agent) ? "Windows"
    : /Macintosh/.test(agent) ? "macOS"
    : /Linux/.test(agent) && !/Android/.test(agent) ? "Linux"
    : null;
  const tabs = document.getElementById("tabs");
  const panels = [...tabs.querySelectorAll(".panel")];

  const list = document.createElement("div");
  list.className = "tablist";
  list.setAttribute("role", "tablist");
  list.setAttribute("aria-label", "Install method");
  const buttons = panels.map((panel) => {
    const button = document.createElement("button");
    button.type = "button";
    button.id = `tab-${panel.id}`;
    button.textContent = panel.dataset.tab;
    button.setAttribute("role", "tab");
    button.setAttribute("aria-controls", panel.id);
    panel.setAttribute("role", "tabpanel");
    panel.setAttribute("aria-labelledby", button.id);
    button.addEventListener("click", () => select(panels.indexOf(panel)));
    list.append(button);
    return button;
  });
  const select = (chosen, focus) => {
    panels.forEach((panel, index) => {
      panel.hidden = index !== chosen;
      buttons[index].setAttribute("aria-selected", index === chosen);
      buttons[index].tabIndex = index === chosen ? 0 : -1;
    });
    if (focus) buttons[chosen].focus();
  };
  list.addEventListener("keydown", (event) => {
    const step = { ArrowRight: 1, ArrowLeft: -1 }[event.key];
    if (step) select((buttons.indexOf(event.target) + step + buttons.length) % buttons.length, true);
  });
  tabs.classList.add("ready");
  tabs.prepend(list);
  const own = panels.findIndex((panel) => panel.dataset.tab === system);
  select(Math.max(own, 0));

  if (own >= 0) {
    const download = document.getElementById("download");
    download.textContent = `Install on ${system}`;
  }

  // Without an answer the plain link to the release page stays.
  fetch("https://api.github.com/repos/debudebuye/flutterlink/releases/latest")
    .then((answer) => (answer.ok ? answer.json() : Promise.reject()))
    .then(({ tag_name: tag, published_at: published }) => {
      if (!/^v\d+\.\d+\.\d+$/.test(tag)) return;
      const date = new Date(published).toLocaleDateString("en-GB", { day: "numeric", month: "long", year: "numeric" });
      const link = document.querySelector("#latest a");
      link.textContent = `Version ${tag.slice(1)}`;
      link.after(`, released ${date}`);
      link.before("Latest: ");
    })
    .catch(() => {});
})();

// Marks the section being read in the header. Sections without a link mark nothing.
(() => {
  const links = new Map([...document.querySelectorAll('.top nav a[href^="#"]')]
    .map((link) => [link.hash.slice(1), link]));
  const sections = [...document.querySelectorAll("main > section")];
  let current;

  const update = () => {
    // Just below where a heading stops after its link is clicked.
    const line = parseFloat(getComputedStyle(document.documentElement).scrollPaddingTop) + 16;
    const section = sections.findLast((one) => one.getBoundingClientRect().top <= line);
    const link = links.get(section?.getAttribute("aria-labelledby"));
    if (link === current) return;
    current?.removeAttribute("aria-current");
    link?.setAttribute("aria-current", "location");
    current = link;
  };

  addEventListener("scroll", update, { passive: true });
  addEventListener("resize", update);
  update();
})();
