const tabs = [...document.querySelectorAll('[role="tab"]')];
function selectPlatform(active) {
  for (const tab of tabs) {
    const selected = tab === active;
    tab.setAttribute('aria-selected', String(selected));
    tab.tabIndex = selected ? 0 : -1;
    document.getElementById(tab.getAttribute('aria-controls')).hidden = !selected;
  }
  document.querySelector('.shell-name').textContent = active.id === 'tab-windows' ? 'PowerShell' : 'sh';
}

for (const [index, tab] of tabs.entries()) {
  tab.addEventListener('click', () => selectPlatform(tab));
  tab.addEventListener('keydown', (event) => {
    const next = {
      ArrowLeft: tabs.at(index - 1),
      ArrowRight: tabs[(index + 1) % tabs.length],
      Home: tabs[0],
      End: tabs.at(-1),
    }[event.key];
    if (!next) return;
    event.preventDefault();
    selectPlatform(next);
    next.focus();
  });
}
if (/^Win/i.test(navigator.userAgentData?.platform || navigator.platform)) {
  selectPlatform(document.getElementById('tab-windows'));
}

const query = document.getElementById('query');
const presets = document.querySelectorAll('.queries button');
const context = document.getElementById('context');
const quotaContext = [...context.childNodes];
const entries = [...document.querySelectorAll('.entries button')].map(button => ({
  button,
  panel: document.getElementById(button.getAttribute('aria-controls')),
  text: `${button.firstElementChild.textContent} ${button.lastElementChild.textContent} ${button.dataset.keywords || ''}`.toLowerCase(),
}));
let matches;
let selected;

function preview(entry) {
  selected = entry;
  for (const item of entries) {
    item.button.setAttribute('aria-pressed', String(item === entry));
    item.panel.hidden = item !== entry;
  }
  if (entry?.panel.id === 'usage') context.replaceChildren(...quotaContext);
  else context.textContent = entry
    ? 'Both entries run the same Git command. The saved directory determines which repository Git checks.'
    : 'Search the sample entries by name or directory.';
}

function search() {
  const term = query.value.trim().toLowerCase();
  for (const preset of presets) preset.setAttribute('aria-pressed', String(preset.textContent === term));
  const words = term.split(/\s+/);
  matches = entries.filter(entry => {
    entry.button.hidden = !words.every(word => entry.text.includes(word));
    return !entry.button.hidden;
  });
  document.getElementById('count').textContent = `${matches.length} of ${entries.length}`;
  document.getElementById('empty').hidden = matches.length > 0;
  preview(matches[0]);
}

for (const entry of entries) entry.button.addEventListener('click', () => preview(entry));
for (const preset of presets) {
  preset.addEventListener('click', () => {
    query.value = preset.textContent;
    search();
  });
}
query.addEventListener('focus', () => query.select());
query.addEventListener('input', search);
document.querySelector('.finder').addEventListener('keydown', event => {
  if (event.isComposing) return;
  if (event.key === 'Escape') {
    event.preventDefault();
    query.value = '';
    search();
    query.focus();
  } else if (selected && (event.key === 'ArrowDown' || event.key === 'ArrowUp')) {
    event.preventDefault();
    const current = event.target === query ? selected : matches.find(entry => entry.button === event.target);
    const index = matches.indexOf(current) + (event.key === 'ArrowDown' ? 1 : -1);
    const next = matches[index];
    if (!next) return;
    preview(next);
    if (event.target !== query) next.button.focus();
  } else if (selected && event.target === query && event.key === 'Enter') {
    event.preventDefault();
    selected.button.focus();
  }
});
search();

const video = document.querySelector('video');
document.querySelector('a[href="#demo"]').addEventListener('click', () => {
  video.play().catch(() => video.focus());
});
