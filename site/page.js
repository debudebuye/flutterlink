// Install tabs, copy buttons and a download link for the visitor's system.
// Without JavaScript every install panel is simply shown.
(() => {
  const linux = /Linux/.test(navigator.userAgent) && !/Android/.test(navigator.userAgent);
  const windows = /Windows/.test(navigator.userAgent);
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
  select(linux ? 1 : 0);

  if (windows || linux) {
    const download = document.getElementById("download");
    download.href = panels[linux ? 1 : 0].querySelector("a").href;
    download.textContent = `Download for ${linux ? "Linux" : "Windows"}`;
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
})();
