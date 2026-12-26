// Marks the section being read in the sidebar.
(() => {
  const contents = document.querySelector(".contents");
  const links = [...contents.querySelectorAll("a")];
  const sections = links.map((link) => document.getElementById(link.hash.slice(1)));
  let current = null;

  const update = () => {
    // Just below where a heading stops after its link is clicked.
    const line = parseFloat(getComputedStyle(document.documentElement).scrollPaddingTop) + 16;
    const atEnd = scrollY > 0 && innerHeight + scrollY >= document.documentElement.scrollHeight - 2;
    const index = atEnd ? links.length - 1
      : Math.max(0, sections.findLastIndex((section) => section.getBoundingClientRect().top <= line));
    const link = links[index];
    if (link === current) return;
    current?.removeAttribute("aria-current");
    link.setAttribute("aria-current", "location");
    current = link;

    // Keep the mark visible when the sidebar itself scrolls, without moving the page.
    const box = contents.getBoundingClientRect();
    const mark = link.getBoundingClientRect();
    if (mark.top < box.top) contents.scrollTop -= box.top - mark.top + 40;
    else if (mark.bottom > box.bottom) contents.scrollTop += mark.bottom - box.bottom + 40;
  };

  addEventListener("scroll", update, { passive: true });
  addEventListener("resize", update);
  update();
})();
