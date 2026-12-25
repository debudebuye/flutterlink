// Install tabs, copy buttons and a download link for the visitor's system.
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
    download.href = panels[own].querySelector("a").href;
    download.textContent = `Download for ${system}`;
  }

  for (const block of document.querySelectorAll("pre.copy")) {
    const text = block.textContent;
    const button = document.createElement("button");
    button.type = "button";
    button.className = "copy-button";
    button.textContent = "Copy";
    button.addEventListener("click", async () => {
      try {
        await navigator.clipboard.writeText(text);
        button.textContent = "Copied";
      } catch {
        getSelection().selectAllChildren(block);
        button.textContent = "Selected";
      }
      setTimeout(() => { button.textContent = "Copy"; }, 1600);
    });
    const holder = document.createElement("div");
    holder.className = "copy-holder";
    block.replaceWith(holder);
    holder.append(block, button);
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
