for (const group of document.querySelectorAll('[role="tablist"]')) {
  const tabs = [...group.querySelectorAll('[role="tab"]')];
  const select = (active) => {
    for (const tab of tabs) {
      const selected = tab === active;
      tab.setAttribute('aria-selected', String(selected));
      tab.tabIndex = selected ? 0 : -1;
      const panel = document.getElementById(tab.getAttribute('aria-controls'));
      panel.hidden = !selected;
      if (!selected) panel.querySelector('video')?.pause();
    }
  };
  for (const [index, tab] of tabs.entries()) {
    tab.addEventListener('click', () => select(tab));
    tab.addEventListener('keydown', (event) => {
      const target = {
        ArrowLeft: tabs.at(index - 1),
        ArrowRight: tabs[(index + 1) % tabs.length],
        Home: tabs[0],
        End: tabs.at(-1),
      }[event.key];
      if (!target) return;
      event.preventDefault();
      select(target);
      target.focus();
    });
  }
}

const platform = navigator.userAgentData?.platform || navigator.platform;
if (/^Win/i.test(platform)) document.querySelector('#tab-windows').click();
if (/^Linux/i.test(platform)) document.querySelector('#tab-linux').click();

for (const link of document.querySelectorAll('a[href="#demo"]')) {
  link.addEventListener('click', () => {
    document.querySelector('#tab-demo').click();
    const video = document.querySelector('video');
    if (video.paused) video.play().catch(() => video.focus());
  });
}
