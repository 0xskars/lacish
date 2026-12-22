(() => {
  const nav = document.querySelector('main > nav');
  const pages = [...nav.querySelectorAll('a')];
  const current = location.pathname.replace(/(?:\/|\/index\.html)?$/, '/');
  const links = document.createElement('aside');
  links.setAttribute('aria-label', 'On this page');
  links.innerHTML = '<p class="nav-title">On this page</p>';
  for (const heading of document.querySelectorAll('article h2[id]')) {
    const link = document.createElement('a');
    link.href = `#${heading.id}`;
    link.textContent = heading.textContent;
    links.append(link);
  }
  document.querySelector('main').append(links);
  document.querySelector('header').innerHTML = `
    <a href="#guide" class="skip-link">Skip to guide</a>
    <div class="site-header">
      <a class="brand" href="/" aria-label="Lacish home"><img src="/logo.svg" alt="" width="34" height="34">lacish<span>Docs</span></a>
      <div class="header-links">
        <a href="https://github.com/0xskars/lacish/releases">Releases</a>
        <a href="https://github.com/0xskars/lacish">GitHub ↗</a>
      </div>
    </div>`;
  const search = document.createElement('div');
  search.className = 'search-box';
  search.innerHTML = `
    <label class="visually-hidden" for="docs-search">Search all docs</label>
    <svg aria-hidden="true" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
      <circle cx="10" cy="10" r="7"/><path d="m15 15 6 6"/>
    </svg>
    <input type="search" id="docs-search" placeholder="Search docs" autocomplete="off" aria-keyshortcuts="/" aria-controls="docs-results">
    <kbd aria-hidden="true">/</kbd>
    <span role="status" class="visually-hidden"></span>
    <div class="search-results" id="docs-results"></div>`;
  document.querySelector('.header-links').before(search);
  nav.insertAdjacentHTML('afterbegin', '<p class="nav-title">Documentation</p>');
  const input = search.querySelector('input');
  const status = search.querySelector('[role="status"]');
  const results = search.querySelector('.search-results');
  const sections = (page, doc) =>
    [...doc.querySelectorAll('article :is(h1,h2,h3)[id]')].map((heading) => {
      const title = heading.textContent.trim();
      let text = page.textContent;
      for (
        let node = heading.nextElementSibling;
        node && !node.matches('h1,h2,h3');
        node = node.nextElementSibling
      ) {
        text += ' ' + node.textContent;
      }
      return {
        title,
        text: text.toLowerCase(),
        section: page.textContent,
        href: `${page.pathname}#${heading.id}`,
      };
    });
  const local = pages.find((page) => page.pathname === current);
  local.setAttribute('aria-current', 'page');
  const here = sections(local, document);
  let index;
  const loadIndex = async () => {
    const entries = await Promise.all(
      pages.map(async (page) => {
        if (page === local) return here;
        try {
          const response = await fetch(page.href);
          if (!response.ok) return [];
          return sections(page, new DOMParser().parseFromString(await response.text(), 'text/html'));
        } catch {
          return [];
        }
      }),
    );
    return entries.flat();
  };
  const clear = () => {
    input.value = '';
    results.replaceChildren();
    status.textContent = '';
  };
  document.addEventListener('keydown', (event) => {
    if (event.key === '/' && event.target !== input && !event.metaKey && !event.ctrlKey && !event.altKey) {
      event.preventDefault();
      input.focus();
    }
  });
  search.addEventListener('focusout', (event) => {
    if (!search.contains(event.relatedTarget)) clear();
  });
  search.addEventListener('keydown', (event) => {
    if (event.key === 'Escape') {
      event.preventDefault();
      input.focus();
      clear();
    } else if (event.key === 'Enter' && event.target === input) {
      results.querySelector('a')?.click();
    } else if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
      event.preventDefault();
      const next =
        event.target === input ? results.querySelector('a:first-child') : event.target.nextElementSibling;
      const previous =
        event.target === input ? results.querySelector('a:last-child') : event.target.previousElementSibling;
      (event.key === 'ArrowDown' ? (next ?? input) : (previous ?? input)).focus();
    }
  });
  results.addEventListener('click', (event) => {
    if (event.target.closest('a')) clear();
  });
  input.addEventListener('input', async () => {
    const query = input.value.trim().toLowerCase();
    results.replaceChildren();
    status.textContent = '';
    if (!query) return;
    const items = await (index ??= loadIndex());
    if (query !== input.value.trim().toLowerCase()) return;
    const terms = query.split(/\s+/);
    const matches = [];
    for (const item of items) {
      const title = item.title.toLowerCase();
      if (!terms.every((term) => title.includes(term) || item.text.includes(term))) continue;
      matches.push({ item, score: terms.filter((term) => title.includes(term)).length });
    }
    matches.sort((a, b) => b.score - a.score);
    const shown = matches.slice(0, 8);
    if (!shown.length) {
      results.innerHTML = '<p class="search-empty">No matching sections.</p>';
      status.textContent = results.textContent;
      return;
    }
    for (const { item } of shown) {
      const link = document.createElement('a');
      link.href = item.href;
      link.textContent = item.title;
      const section = document.createElement('small');
      section.textContent = item.section;
      link.append(section);
      results.append(link);
    }
    status.textContent = `${shown.length} matching section${shown.length === 1 ? '' : 's'} shown.`;
  });
})();
