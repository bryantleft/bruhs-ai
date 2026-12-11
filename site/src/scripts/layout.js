const nav = document.querySelector(".nav");

if (nav instanceof HTMLElement) {
  const toggle = nav.querySelector(".nav-toggle");
  const links = nav.querySelector("#nav-links");
  new ResizeObserver(() => {
    // Leave the top layer when rotation brings the links back into the bar.
    if (toggle instanceof HTMLElement && !toggle.offsetWidth && links instanceof HTMLElement) {
      links.hidePopover?.();
    }
    document.documentElement.style.setProperty("--nav-height", `${nav.getBoundingClientRect().height}px`);
    const id = location.hash.slice(1);
    const target = id ? document.getElementById(id) : null;
    if (!target) return;
    const top = target.getBoundingClientRect().top;
    if (top >= 0 && top < nav.getBoundingClientRect().bottom) target.scrollIntoView({ block: "start", behavior: "instant" });
  }).observe(nav);
}
