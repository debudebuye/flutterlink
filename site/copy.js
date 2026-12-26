// Copy buttons for command blocks, shared by every page.
(() => {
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
