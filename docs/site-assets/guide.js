const root = document.documentElement;
root.classList.add('js');
if (['http:', 'https:'].includes(location.protocol) && ['/guide.html', '/manual'].includes(location.pathname)) {
  document.querySelector('.app-link').hidden = false;
  for (const link of document.querySelectorAll('a[href^="http://127.0.0.1:8787/"]')) {
    link.href = location.origin + link.pathname + link.hash;
  }
}

const menu = document.querySelector('.menu-btn');
const sidebar = document.querySelector('.sidebar');
const search = document.querySelector('#q');
const clear = document.querySelector('.search-clear');
const contents = document.querySelector('.toc');
const results = document.querySelector('.results');
const resultList = results.querySelector('ol');
const status = document.querySelector('#search-status');
const chapters = [...document.querySelectorAll('.doc section')];
const navigation = [...contents.querySelectorAll('a')];
const narrow = matchMedia('(max-width: 960px)');

function setDrawer(open) {
  root.classList.toggle('drawer-open', open);
  menu.setAttribute('aria-expanded', String(open));
  document.querySelector('main').inert = open;
  if (open) search.focus({ preventScroll: true });
}

menu.addEventListener('click', () => setDrawer(!root.classList.contains('drawer-open')));
document.querySelector('.backdrop').addEventListener('click', () => setDrawer(false));
narrow.addEventListener('change', () => setDrawer(false));
sidebar.addEventListener('click', event => {
  if (event.target.closest('a')) setDrawer(false);
});
document.addEventListener('keydown', event => {
  if (event.altKey || event.metaKey || event.ctrlKey) return;
  if (event.key === '/' && event.target !== search) {
    event.preventDefault();
    if (narrow.matches) setDrawer(true);
    search.focus();
    search.select();
  } else if (event.key === 'Escape' && search.value) {
    event.preventDefault();
    resetSearch();
  } else if (event.key === 'Escape' && root.classList.contains('drawer-open')) {
    setDrawer(false);
    menu.focus();
  }
});

// Index the instructions around each heading, leaving large JSON downloads out of search.
const normalize = value => value.normalize('NFC').trim().toLowerCase().replace(/\s+/g, ' ');
const sections = [];
for (const chapter of chapters) {
  let section;
  const number = chapter.querySelector('.num')?.textContent || '참고';
  for (const node of chapter.children) {
    if (node.matches('h2, h3, h4')) {
      const title = (node.querySelector('.ht') || node).textContent;
      section = { id: node.id, title, number, text: normalize(title) };
      sections.push(section);
    } else if (section) {
      section.text += ' ' + normalize((node.querySelector('summary') || node).textContent);
    }
  }
}

function findSections() {
  const query = normalize(search.value);
  const words = query.split(' ');
  const matches = query ? sections.filter(s => words.every(word => s.text.includes(word)))
    .sort((a, b) => {
      const rank = s => words.filter(word => normalize(s.title).includes(word)).length;
      return rank(b) - rank(a);
    }) : [];
  contents.hidden = Boolean(query);
  clear.hidden = results.hidden = !query;
  status.textContent = query ? (matches.length ? '검색 결과 ' + matches.length + '개' : '더 짧은 단어로 찾아보세요.') : '';
  resultList.replaceChildren(...matches.map(section => {
    const item = document.createElement('li');
    const link = document.createElement('a');
    const number = document.createElement('span');
    number.className = 'r-sec';
    number.textContent = section.number;
    link.href = '#' + section.id;
    link.append(number, section.title);
    item.append(link);
    return item;
  }));
}
function resetSearch() {
  search.value = '';
  findSections();
  search.focus();
}
clear.addEventListener('click', resetSearch);
search.addEventListener('input', findSections);
search.addEventListener('keydown', event => {
  if (event.key === 'Enter' && !event.isComposing) resultList.querySelector('a')?.click();
});

let currentId;
function setCurrent(id) {
  if (id === currentId) return;
  currentId = id;
  for (const link of navigation) {
    if (decodeURIComponent(link.hash.slice(1)) === id) link.setAttribute('aria-current', 'location');
    else link.removeAttribute('aria-current');
  }
}

function updateChapter() {
  let hash;
  try { hash = decodeURIComponent(location.hash.slice(1)); } catch { return; }
  const anchor = document.getElementById(hash || 'top');
  if (anchor?.matches('details')) anchor.open = true;
  setCurrent(anchor?.closest('section')?.getAttribute('aria-labelledby') || 'top');
}
window.addEventListener('hashchange', updateChapter);
updateChapter();

let queued = false;
window.addEventListener('scroll', () => {
  if (queued) return;
  queued = true;
  requestAnimationFrame(() => {
    queued = false;
    const last = window.scrollY + innerHeight >= root.scrollHeight - 1;
    const active = last ? chapters.at(-1) : chapters.findLast(chapter => chapter.getBoundingClientRect().top <= 110);
    setCurrent(active?.getAttribute('aria-labelledby') || 'top');
  });
}, { passive: true });

async function copyText(code) {
  try {
    await navigator.clipboard.writeText(code.textContent);
    return true;
  } catch {
    const range = document.createRange();
    range.selectNodeContents(code);
    window.getSelection().removeAllRanges();
    window.getSelection().addRange(range);
    return false;
  }
}

for (const button of document.querySelectorAll('.copy-btn')) {
  let timer;
  button.addEventListener('click', async () => {
    const ok = await copyText(button.closest('figure').querySelector('code'));
    button.dataset.state = ok ? 'done' : 'manual';
    button.textContent = ok ? '복사 완료' : '선택한 명령을 Ctrl+C로 복사하세요';
    clearTimeout(timer);
    timer = setTimeout(() => {
      delete button.dataset.state;
      button.textContent = '명령 복사';
    }, 3000);
  });
}

for (const example of document.querySelectorAll('.guide-example')) {
  const code = example.querySelector('code');
  const notice = example.querySelector('[role="status"]');
  example.querySelector('[data-example-copy]').addEventListener('click', async () => {
    notice.textContent = await copyText(code) ? '예시 JSON을 복사했습니다.' : '선택한 JSON을 Ctrl+C로 복사하세요.';
  });
  example.querySelector('[data-example-download]').addEventListener('click', () => {
    const url = URL.createObjectURL(new Blob([code.textContent + '\n'], { type: 'application/json' }));
    const link = document.createElement('a');
    link.href = url;
    link.download = example.dataset.filename;
    link.click();
    setTimeout(() => URL.revokeObjectURL(url), 5000);
  });
}
