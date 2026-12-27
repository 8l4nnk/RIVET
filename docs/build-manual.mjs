import { createHash } from 'node:crypto';
import { readFile, writeFile } from 'node:fs/promises';
import { Marked } from 'marked';

const load = file => readFile(new URL(file, import.meta.url), 'utf8');
const [framework, triage, fontCss, css, script, architecture, scoring, assessment, manifest] = await Promise.all([
  load('rivet-framework.md'),
  load('rivet-bounty-triage.md'),
  load('../rivet/web/rivet-font.css'),
  load('site-assets/guide.css'),
  load('site-assets/guide.js'),
  load('images/rivet-architecture.svg'),
  load('images/rivet-scoring.svg'),
  load('images/rivet-assessment.svg'),
  load('../rivet/core/Cargo.toml'),
]);
const examples = [
  ['assessment', '평가용 예시 JSON 보기', 'guide/assessment.json'],
  ['submission', '신고용 예시 JSON 보기', 'guide/normal.json'],
  ['bounty', '제보 한 건의 예시 JSON 보기', 'guide/bounty.json'],
  ['panel', '모델 5종 비교용 예시 JSON 보기', 'guide/model-panel.json'],
  ['privacy', '모의 학생증 수신처 비교 JSON 보기', 'guide/privacy.json'],
  ['box', '상자 동작 최종 보고서용 JSON 보기', 'guide/box-study.json'],
  ['dataset', '상자 배치 입력과 보관 응답 50건의 검토 JSON 보기', 'guide/dataset.json'],
];
const offlineLinks = new Map();
const fragments = new Map();
const version = manifest.match(/^version = "([\d.]+)"/m)[1];
const escape = value => value.replace(/[&<>"']/g, ch => ({
  '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;',
}[ch]));
for (const [key, label, file] of examples) {
  const path = '../rivet/core/fixtures/' + file;
  offlineLinks.set(path, '#' + key + '-example');
  fragments.set('<!-- ' + key + '-json-example -->', jsonExample(key, label, await load(path)));
}
const chapterId = title => title.replace(/[^\p{L}\p{N}\s-]/gu, '').trim().replace(/\s+/g, '-');
const triageId = chapterId('제보 우선순위 채점');
const legacyChapterIds = [
  '설치하고-바로-검증하기',
  '화면으로-평가하기',
  '무엇을-위반으로-인정하는가',
  '위반율-계산식',
  '정상-대조와-위반-크기',
  '입력-검사-모델-계획-행동-검사',
  '영향-범위',
  'CVSS-40-심각도',
  '입력-형식과-반환값',
  '다른-프로그램에서-사용하기',
  '적용-범위와-다음-연결',
];

const marked = new Marked({ gfm: true });
marked.use({ renderer: {
  heading({ depth, text, tokens }) {
    return `<h${depth} id="${chapterId(text)}">${this.parser.parseInline(tokens)}</h${depth}>\n`;
  },
  image(token) {
    const source = { 'images/rivet-scoring.svg': scoring, 'images/rivet-assessment.svg': assessment }[token.href];
    if (!source) throw new Error('Missing offline image for ' + token.href);
    return '<span class="architecture scoring"><img src="data:image/svg+xml;base64,'+Buffer.from(source).toString('base64')+'" alt="'+escape(token.text)+'"></span>';
  },
  link(token) {
    if (/^https?:/i.test(token.href)) return false;
    const label = this.parser.parseInline(token.tokens);
    const href = token.href === 'rivet-bounty-triage.md' ? '#' + triageId : offlineLinks.get(token.href);
    if (!href) throw new Error('Missing offline link for ' + token.href);
    return `<a href="${href}">${label}</a>`;
  },
  code({ text, lang }) {
    const command = lang === 'sh' || lang === 'bash';
    const copy = command ? '<button type="button" class="copy-btn needs-js" aria-live="polite">명령 복사</button>' : '';
    return `<figure class="code${command ? ' term' : ''}"><figcaption>${command ? '터미널' : '계산과 예제'}${copy}</figcaption><pre tabindex="0"><code>${escape(text)}</code></pre></figure>`;
  },
} });

const intro = [];
const chapters = [];
let current = intro;
for (const token of marked.lexer(framework)) {
  if (token.type === 'heading' && token.depth === 1) continue;
  if (token.type === 'heading' && token.depth === 2) {
    const numbered = token.text.match(/^(\d+)\.\s*(.+)$/);
    const title = numbered?.[2] ?? token.text;
    const id = legacyChapterIds[Number(numbered?.[1]) - 1] ?? chapterId(title);
    current = [];
    chapters.push({ title, id, tokens: current });
    continue;
  }
  current.push(token);
}
const references = chapters.pop();
const triageTokens = marked.lexer(triage.replace(/^# [^\n]+\n+/, '').replace(/^\[문서 홈\].*\n\n/m, ''));
for (const token of triageTokens) {
  if (token.type !== 'heading') continue;
  token.depth++;
  const id = chapterId(token.text);
  offlineLinks.set('rivet-bounty-triage.md#' + id, '#' + id);
}
chapters.push({ title: '제보 우선순위 채점', id: triageId, tokens: triageTokens });
chapters.push(references);

function jsonExample(key, label, fixture) {
  const json = JSON.stringify(JSON.parse(fixture), null, 2);
  return `<details class="guide-example" id="${key}-example" data-filename="rivet-${key}-example.json">
<summary>${label}</summary>
<div class="guide-example-actions needs-js">
  <button type="button" data-example-copy>JSON 복사</button>
  <button type="button" data-example-download>JSON 내려받기</button>
  <span role="status"></span>
</div>
<pre tabindex="0"><code>${escape(json)}</code></pre>
</details>`;
}

const render = tokens => marked.parser(tokens)
  .replaceAll('<table>', '<div class="table-scroll" tabindex="0"><table>')
  .replaceAll('</table>', '</table></div>')
  .replace(/<!-- [a-z]+-json-example -->/g, marker => {
    if (!fragments.has(marker)) throw new Error('Missing example ' + marker);
    return fragments.get(marker);
  });
const toc = chapters.map(({ title, id }, index) =>
  `<li><a href="#${id}"><span class="n">${index < chapters.length - 1 ? index + 1 : ''}</span><span class="t">${escape(title)}</span></a></li>`).join('');
const jump = (number, label, id = chapters[number - 1].id) =>
  `<li><a href="#${id}"><span class="r-task">${label}</span><span class="r-dest">${number}장</span></a></li>`;
const book = chapters.map(({ title, id, tokens }, index) => {
  const number = index < chapters.length - 1 ? `<span class="num">${index + 1}장</span>` : '';
  return `<section aria-labelledby="${id}"><h2 id="${id}">${number}<span class="ht">${escape(title)}</span><a class="anchor" href="#${id}" aria-label="${escape(title)} 링크">#</a></h2>${render(tokens)}</section>`;
}).join('\n');
const hash = createHash('sha256').update(script).digest('base64');
const csp = `default-src 'none'; style-src 'unsafe-inline'; script-src 'sha256-${hash}'; img-src data:; font-src data:; base-uri 'none'; frame-ancestors 'none'`;
const inlineSvg = Buffer.from(architecture).toString('base64');
const mark = Buffer.from(await load('../rivet/web/mark.svg')).toString('base64');

await Promise.all([
  writeFile(new URL('../rivet/web/guide.html', import.meta.url), `<!doctype html>
<html lang="ko"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="robots" content="noindex,nofollow"><meta http-equiv="Content-Security-Policy" content="${csp.replace('; frame-ancestors \'none\'', '')}">
<title>RIVET 사용 설명서</title><style>${fontCss}</style><style>${css}</style></head><body>
<a class="skip" href="#content">본문으로 건너뛰기</a>
<header class="topbar"><button class="menu-btn needs-js" type="button" aria-expanded="false" aria-controls="sidebar">목차</button><a class="brand" href="#top"><span class="brand-mark"><img src="data:image/svg+xml;base64,${mark}" width="25" height="25" alt="">RIVET</span><span class="brand-title">사용 설명서</span></a><a class="app-link" href="/workbench" hidden>평가실 열기</a><span class="version">v${version}</span></header>
<div class="layout"><div class="backdrop"></div><aside class="sidebar" id="sidebar">
<div class="search needs-js" role="search"><label for="q">설명서 안에서 찾기</label><div class="search-field"><input id="q" type="search" placeholder="사진 연결, 점수, CVSS" autocomplete="off" aria-describedby="search-status"><kbd>/</kbd></div><p class="search-status" id="search-status" role="status"></p><button type="button" class="search-clear" hidden>검색 지우기</button></div>
<nav class="toc" aria-label="장 목차"><p class="toc-label">장 목차</p><ol><li><a href="#top"><span class="n"></span><span class="t">개요</span></a></li>${toc}</ol></nav>
<div class="results" hidden><ol aria-label="검색 결과"></ol></div></aside>
<main id="content" tabindex="-1"><article class="doc">
<header class="intro" id="top"><h1>RIVET 사용 설명서</h1>${render(intro)}
<nav class="routes" aria-label="빠른 이동"><p class="routes-title">빠른 이동</p><ul>${jump(1, '설치와 검증')}${jump(12, '프롬프트와 사진으로 시작', '내-데이터셋으로-평가하는-방법')}${jump(12, '채점 코어 내부 구조', '회차별-근거가-입력-점수로-이어지는-과정')}${jump(2, '평가용 JSON 입력', '평가-json-입력')}${jump(2, '입력 사진 연결', '입력-사진-연결')}${jump(2, '신고 등록', '신고-등록')}${jump(3, '위협과 가이드라인 연결', '위협-연결')}${jump(4, '위반율과 기록 확보율')}${jump(8, 'CVSS 계산')}${jump(10, 'API와 Rust 연동')}${jump(12, '내 데이터셋 평가', '내-데이터셋으로-평가하는-방법')}${jump(12, '제보 우선순위 계산')}${jump(12, '모델 5종 비교', '모델-5종을-각각-5회-평가하는-방법')}</ul></nav>
<figure class="architecture"><figcaption>시스템 아키텍처</figcaption><img src="data:image/svg+xml;base64,${inlineSvg}" alt="보관된 증거부터 Rust 평가 코어와 보고서까지 이어지는 아키텍처"></figure></header>
${book}</article></main></div><script>${script}</script></body></html>`),
  writeFile(new URL('../rivet/web/guide-csp.txt', import.meta.url), csp),
]);
console.log('Built standalone guide: rivet/web/guide.html');
