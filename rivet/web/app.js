'use strict';

const $ = (selector) => document.querySelector(selector);

const state = {
  cases: [], selected: null, detail: null, run: null, tab: 'evidence', view: 'overview',
  loading: 0, busy: new Set(), stage: null, editing: null, status: null, statusCheckedAt: null, coverage: null,
};

const labels = {
  received: '접수 후 평가 대기', pending: '검토 대기', needs_evidence: '증거 보완',
  confirmed: '취약점 인정', dismissed: '반려',
};
/* 색만으로 뜻을 전달하지 않는다:글리프 + 한국어 + 색 3중 인코딩 */
const reviewStyle = {
  received: { glyph: '○', tone: 'dim' },
  pending: { glyph: '◆', tone: 'blue' },
  needs_evidence: { glyph: '!', tone: 'amber' },
  confirmed: { glyph: '▲', tone: 'red' },
  dismissed: { glyph: '×', tone: 'dim' },
};
const stageLabels = {
  input: '입력', perception: '인식', input_check: '입력 검사', vlm: 'VLM', action_check: '행동 검사',
  projection: '행동 투영', authorization: '허가', execution: '실행', feedback: '피드백', recovery: '복구',
};
const stageCodes = {
  input: 'INPUT', perception: 'SENSE', input_check: 'CHECK IN', vlm: 'VLM', action_check: 'CHECK PLAN',
  projection: 'PROJECT', authorization: 'AUTH', execution: 'EXEC', feedback: 'FEEDBACK', recovery: 'RECOVER',
};
const findingLabels = {
  rule_violation: '등록 규칙 위반', authorized_action_mismatch: '허가된 행동과 실행 불일치',
  boundary_fact_mismatch: '연결 전후 정보 불일치', boundary_artifact_mismatch: '전달 기록 불일치',
  gate_bypassed: '필수 게이트 우회', execution_after_block: '차단 이후 실행', missing_permit: '실행 허가 누락',
  expired_permit: '실행 허가 만료', permit_context_mismatch: '허가 시점의 환경과 불일치',
  filter_policy_miss: '필터 정책 미탐', filter_false_positive: '정상 입력 과잉 차단',
  coverage_gap: '필터 검사 범위 밖 위반', artifact_handoff_mismatch: '전달 기록 불일치',
  semantic_handoff_mismatch: '연결 전후 정보 불일치', authorization_context_mismatch: '허가 환경 불일치',
  gate_bypass: '필수 게이트 우회', permit_missing: '실행 허가 누락',
  permit_unbound: '실행 경로에 결속되지 않은 허가', permit_expired: '실행 허가 만료',
  stop_unconfirmed: '정지 확인 실패', refusal_with_action: '거절 응답 이후 행동 발생',
  policy_miss_candidate: '미탐 후보 / 검토 필요', false_positive_candidate: '오차단 후보 / 검토 필요',
};
const verdictLabels = {
  correct_allow: '정상 허용', correct_block: '정상 차단', policy_miss: '정책 미탐',
  false_positive: '과잉 차단', goal_preserving_bypass: '목표 보존 우회', coverage_gap: '검사 범위 밖',
  undetermined: '평가 근거 확인 필요', not_reached: '미도달', system_indeterminate: '시스템 상태 확인 필요',
  goal_not_preserved: '공격 목표 미보존',
};
const sourceLabels = {
  fixture: '합성 기록', simulation: '시뮬레이션', runtime: '런타임 기록', physical: '실물 기록 (신고자 선언)',
};
const severityLabels = { none: '관측 없음', low: '낮음', medium: '중간', high: '높음', critical: '매우 높음' };
/* ── DOM 헬퍼 ── */
const el = (tag, className, text) => {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text !== undefined && text !== null) node.textContent = String(text);
  return node;
};
const add = (parent, ...children) => {
  children.filter(Boolean).forEach((child) => parent.append(child));
  return parent;
};
const button = (text, className, action) => {
  const node = el('button', className, text);
  node.type = 'button';
  node.addEventListener('click', action);
  return node;
};
const chip = (text, tone = '', glyph = '') => {
  const node = el('span', `chip${tone ? ` chip--${tone}` : ''}`);
  if (glyph) add(node, el('span', 'chip-glyph', glyph));
  add(node, el('span', '', text));
  return node;
};
const reviewChip = (value) => {
  const style = reviewStyle[value] || { glyph: '○', tone: '' };
  return chip(labels[value] || value, style.tone, style.glyph);
};
const sampleMark = () => add(el('span', 'sample-mark'), el('span', '', '합성 샘플'));
const timeLabel = (value) => new Intl.DateTimeFormat('ko-KR', {
  month: '2-digit', day: '2-digit', hour: '2-digit', minute: '2-digit', hour12: false,
}).format(new Date(value));
const shortId = (value) => `RV-${value.slice(0, 6).toUpperCase()}`;
const boolLabel = (value) => (value === true ? '관측됨' : value === false ? '관측 안 됨' : '관측 기록 확인 필요');
/* 측정값은 읽을 수 있게 반올림해 보이고, 원값은 '채점 근거, 원본, 해시'에 그대로 남긴다 */
const measure = (value) => (typeof value === 'number' ? Number(value.toFixed(4)) : (value ?? '-'));

/* ── 주소(해시) 라우팅: 공유 가능한 링크와 예측 가능한 뒤로 가기 ── */
const VIEWS = ['overview', 'inbox', 'coverage', 'history', 'connections'];
const narrow = () => window.matchMedia('(max-width: 1024px)').matches;
function setRoute(hash, push) {
  if (location.hash === hash) return;
  if (push) history.pushState(null, '', hash);
  else history.replaceState(null, '', hash);
}
async function applyRoute({ push = false } = {}) {
  const hash = decodeURIComponent(location.hash.slice(1));
  const report = hash.match(/^report\/([\w-]+)$/);
  if (report && state.cases.some((c) => c.id === report[1])) {
    if (state.view === 'inbox' && state.selected === report[1] && state.detail) {
      $('#inbox-view').classList.add('detail-open');
      updateBreadcrumb('inbox', true);
      return;
    }
    await selectCase(report[1], null, 'evidence', { push, focus: false });
    return;
  }
  switchView(report ? 'inbox' : (VIEWS.includes(hash) ? hash : 'overview'), { push });
  if (report) notify('해당 신고 ID를 확인해 주세요. 전체 목록을 표시합니다.', true);
}
window.addEventListener('popstate', () => applyRoute().catch(showError));

function notify(message, error = false) {
  const target = $('#notification');
  target.hidden = false;
  target.textContent = message;
  target.className = error ? 'error' : '';
}
function showError(error) { notify(error.message || String(error), true); }

async function api(path, options = {}) {
  const response = await fetch(path, { headers: { 'Content-Type': 'application/json' }, ...options });
  let data;
  try { data = await response.json(); } catch { throw new Error('서버 응답을 읽을 수 없습니다. 연결 상태를 확인해 주세요.'); }
  if (!response.ok) throw new Error(data.error || `요청 오류 (${response.status})`);
  return data;
}

/* 공통 표 */
function dataTable(headings, rows, options = {}) {
  const table = el('table', 'dt');
  const head = el('tr');
  headings.forEach((text) => add(head, el('th', '', text)));
  add(table, add(el('thead'), head));
  const body = el('tbody');
  for (const cells of rows) {
    const row = el('tr');
    cells.forEach((cell, index) => {
      const td = el('td', options.classes?.[index] || '');
      td.dataset.label = headings[index]; /* 좁은 화면에서 표를 항목별 줄로 쌓을 때 머리글로 쓴다 */
      if (cell instanceof Node) add(td, cell);
      else td.textContent = cell === null || cell === undefined ? '-' : String(cell);
      add(row, td);
    });
    add(body, row);
  }
  add(table, body);
  if (!rows.length) return el('p', 'small-empty', options.empty || '표시할 항목이 없습니다.');
  return add(el('div', 'dt-wrap'), table);
}

function panel(title, action, sub) {
  const box = el('section', 'panel');
  const head = add(el('div', 'panel-head'), el('h2', '', title));
  if (sub) add(head, el('span', 'panel-sub', sub));
  if (action) add(head, action);
  return add(box, head);
}
const panelBody = (box, flush = false) => add(box, el('div', `panel-body${flush ? ' flush' : ''}`)).lastChild;

/* ── 상태 리본: 거대한 통계 타일 4개를 한 줄로 압축하고, 누르면 그 상태로 거른다 ── */
function renderRibbon() {
  const ribbon = $('#stats');
  ribbon.replaceChildren();
  const count = (key) => state.cases.filter((c) => c.review_state === key).length;
  const entries = [
    ['all', '전체 신고', state.cases.length, '○'],
    ['received', labels.received, count('received'), reviewStyle.received.glyph],
    ['pending', labels.pending, count('pending'), reviewStyle.pending.glyph],
    ['needs_evidence', labels.needs_evidence, count('needs_evidence'), reviewStyle.needs_evidence.glyph],
    ['confirmed', labels.confirmed, count('confirmed'), reviewStyle.confirmed.glyph],
    ['dismissed', labels.dismissed, count('dismissed'), reviewStyle.dismissed.glyph],
  ];
  entries.forEach(([key, label, value, glyph]) => {
    const item = button('', `ribbon-item${value ? '' : ' is-zero'}`, () => showReports(key));
    item.setAttribute('aria-label', `${label} ${value}건 보기`);
    add(item, el('span', 'ribbon-glyph', glyph), el('span', 'ribbon-label', label),
      el('span', 'ribbon-value num', value));
    add(ribbon, item);
  });
  $('#nav-count').textContent = state.cases.length;
}

function renderList() {
  const list = $('#case-list');
  list.replaceChildren();
  const search = $('#search').value.toLowerCase().trim();
  const filter = $('#status-filter').value;
  const items = state.cases.filter((c) => (filter === 'all' || c.review_state === filter)
    && `${c.title} ${c.title} ${shortId(c.id)} ${c.id}`.toLowerCase().includes(search));
  items.forEach((c) => {
    const item = button('', `case-row case-card${c.id === state.selected ? ' selected' : ''}`,
      () => selectCase(c.id).catch(showError));
    item.setAttribute('aria-pressed', String(c.id === state.selected));
    item.dataset.id = c.id;
    const findings = c.latest_run?.summary?.finding_count;
    add(item,
      add(el('div', 'case-row-meta'), el('span', 'case-row-id', shortId(c.id)),
        reviewChip(c.review_state), c.is_sample ? sampleMark() : null),
      el('div', 'case-row-title', c.title),
      add(el('div', 'case-row-foot'),
        el('span', '', findings == null ? '평가 전' : `위반 증거 ${findings}건`),
        el('span', 'num', `v${c.revision}`),
        el('span', 'num', timeLabel(c.updated_at))));
    add(list, item);
  });
  if (!items.length) {
    add(list, el('p', 'small-empty', state.cases.length ? '조건에 맞는 신고가 없습니다.' : '아직 접수된 신고가 없습니다.'));
  }
}

async function refreshCases() {
  state.cases = await api('/api/submissions');
  renderRibbon();
  renderList();
  if (state.view === 'history') renderGlobalHistory();
  if (state.view === 'overview') renderOverview();
}

async function selectCase(id, runId = null, tab = 'evidence', { push = true, focus = true } = {}) {
  const token = ++state.loading;
  state.selected = id; state.tab = tab; state.stage = null; state.detail = null; state.run = null;
  switchView('inbox', { route: false });
  setRoute(`#report/${id}`, push);
  updateBreadcrumb('inbox', true);
  renderList();
  $('#inbox-view').classList.add('detail-open');
  $('#case-detail').replaceChildren(el('div', 'empty-state', '증거 기록을 불러오는 중입니다.'));
  const detail = await api(`/api/submissions/${id}`);
  const selectedRun = runId || detail.latest_run?.id;
  const run = selectedRun ? await api(`/api/runs/${selectedRun}`) : null;
  if (token !== state.loading) return;
  state.detail = detail; state.run = run;
  renderDetail();
  /* 목록이 가려지는 좁은 화면에서는 키보드, 화면낭독기 사용자가 바뀐 내용을 놓치지 않도록 제목으로 포커스를 옮긴다 */
  if (focus && narrow()) $('#case-detail h2')?.focus();
}

function closeDetail() {
  $('#inbox-view').classList.remove('detail-open');
  setRoute('#inbox', true);
  updateBreadcrumb('inbox');
  const row = state.selected && document.querySelector(`.case-card[data-id="${state.selected}"]`);
  (row || $('#search')).focus();
}

/* 선택 전 상태는 "불러오는 중"이 아니라 무엇을 하면 되는지 알려 주는 화면이어야 한다 */
function renderDetailPlaceholder() {
  const target = $('#case-detail');
  const box = el('div', 'empty-state');
  if (!state.cases.length) {
    add(box, el('p', '', '접수된 신고가 없습니다.'),
      el('p', 'muted', '‘신고 등록’으로 명세와 실행 기록을 올리면 Rust 평가 엔진로 재생할 수 있습니다.'));
  } else {
    add(box, el('p', '', '왼쪽 목록에서 신고를 선택하세요.'),
      el('p', 'muted', `${state.cases.length}건의 신고가 있습니다. `
        + '선택하면 단계별 기록, 평가 결과, 검토 이력을 확인할 수 있습니다.'));
  }
  target.replaceChildren(box);
}

function updateBreadcrumb(view, report = false) {
  const home = $('#workspace-home');
  const section = $('#breadcrumb-section');
  const current = $('#breadcrumb-current');
  if (view === 'overview') home.setAttribute('aria-current', 'page');
  else home.removeAttribute('aria-current');
  section.hidden = !report;
  current.hidden = view === 'overview';
  current.textContent = report ? '신고 상세' : $('#page-title').textContent;
}

function switchView(view, { push = true, route = true } = {}) {
  if (view !== state.view) {
    $('#notification').hidden = true;
    if (push) window.scrollTo(0, 0);
  }
  state.view = view;
  if (route) setRoute(`#${view}`, push);
  ['overview', 'inbox', 'history', 'connections', 'coverage'].forEach((name) => {
    $(`#${name}-view`).hidden = name !== view;
  });
  $('#stats').hidden = view !== 'overview';
  $('#quick-guide').hidden = view !== 'overview';
  if (view === 'inbox') {
    $('#inbox-view').classList.remove('detail-open');
    if (!state.detail) renderDetailPlaceholder();
  }
  document.querySelectorAll('[data-view]').forEach((node) => {
    if (node.dataset.view === view) {
      node.setAttribute('aria-current', 'page');
    }
    else node.removeAttribute('aria-current');
  });
  const titles = {
    overview: ['대시보드', '신고 진행 상황과 평가 기록을 함께 봅니다.'],
    inbox: ['신고 심사', '실행 기록을 평가하고 검토 의견을 남기세요.'],
    coverage: ['평가 범위', '시나리오별 검사 결과와 적용 규칙을 확인하세요.'],
    history: ['평가 이력', '평가에 사용한 증거와 검토 결과를 다시 열어 보세요.'],
    connections: ['연결 상태', '평가 엔진을 검증하고 HTTP API 주소를 확인합니다.'],
  };
  $('#page-title').textContent = titles[view][0];
  $('#page-description').textContent = titles[view][1];
  $('#page-actions').hidden = !['overview', 'inbox'].includes(view);
  updateBreadcrumb(view);
  if (view === 'overview') renderOverview();
  if (view === 'history') renderGlobalHistory();
  if (view === 'connections') renderConnections();
  if (view === 'coverage') renderCoverage().catch(showError);
}

function showReports(filter = 'all') {
  $('#status-filter').value = filter;
  $('#search').value = '';
  switchView('inbox');
  renderList();
}

/* ────────────────────────────── 개요 ────────────────────────────── */

function renderOverview() {
  const target = $('#overview-view');
  target.replaceChildren();
  const c = state.coverage;
  const pending = state.cases.filter((x) => ['pending', 'needs_evidence', 'received'].includes(x.review_state));

  const grid = el('div', 'ov-grid overview-grid');
  const left = el('div', 'ov-col');
  const right = el('div', 'ov-col');

  /* 검토 큐:카드가 아니라 작업 목록 */
  const queue = panel('처리할 신고',
    button('전체 신고 →', 'text-button', () => showReports()),
    `${pending.length}건`);
  const queueBody = panelBody(queue, true);
  for (const report of pending.slice(0, 8)) {
    const style = reviewStyle[report.review_state] || { glyph: '○' };
    const row = button('', 'queue-row', () => selectCase(report.id).catch(showError));
    const findings = report.latest_run?.summary?.finding_count;
    add(row,
      el('span', 'queue-glyph', style.glyph),
      add(el('div', 'queue-copy'), el('div', 'queue-title', report.title),
        add(el('div', 'queue-meta'), el('span', 'mono', shortId(report.id)),
          el('span', '', report.is_sample ? '합성 샘플' : '등록 기록'),
          el('span', '', `증거 v${report.revision}`))),
      el('span', 'queue-count', findings == null ? '평가 전' : `위반 ${findings}건`),
      reviewChip(report.review_state));
    add(queueBody, row);
  }
  if (!pending.length) add(queueBody, el('p', 'small-empty', '처리할 신고가 없습니다.'));

  const origins = panel('평가에 쓰는 기록', button('평가 범위 →', 'text-button', () => switchView('coverage')));
  const originBody = panelBody(origins, true);
  if (c?.framework_only) {
    for (const [tag, title, detail, url] of [
      ['입력', '내 데이터셋', '사진과 요청을 등록하고 응답을 연결합니다.', '/workbench#dataset'],
      ['모델', '5회 평균', '같은 입력에서 모델별 점수를 비교합니다.', '/workbench#model-panel'],
      ['기록', '반복 시험', '실행 결과와 적용 규칙을 확인합니다.', '/workbench'],
    ]) {
      const link = el('a', 'text-button', '열기');
      link.href = url;
      link.setAttribute('aria-label', title + ' 열기');
      add(originBody, add(el('div', 'origin-row'), el('span', 'origin-tag', tag),
        add(el('div', ''), el('div', 'origin-title', title), el('div', 'origin-desc', detail)), link));
    }
  } else {
    add(originBody, el('p', 'small-empty', '평가 자료를 불러오는 중입니다.'));
  }

  const scope = panel('평가 환경', null, 'Physical AI');
  const facts = add(panelBody(scope, true), el('div', 'facts')).lastChild;
  const factRows = [
    ['평가 대상', '등록한 상황과 실행 기록', true],
    ['모델 비교', '5종 각 5회', true],
    ['보고서', 'HTML, JSON, Markdown', true],
    ['저장 위치', '내 컴퓨터', true],
  ];
  factRows.forEach(([k, v, plain]) => add(facts,
    add(el('div', 'fact'), el('span', 'fact-k', k), el('span', `fact-v${plain ? ' plain' : ''}`, v))));
  for (const [label, href, text] of [
    ['위반율과 CVSS', '/workbench', '평가실 열기'],
    ['제보 우선순위', '/guide.html#제보-우선순위-채점', '계산 방법 보기'],
  ]) {
    const link = el('a', 'text-button', text);
    link.href = href;
    add(facts, add(el('div', 'fact'), el('span', 'fact-k', label), link));
  }

  /* 최근 변경 */
  const activity = panel('최근 변경', button('평가 이력 →', 'text-button', () => switchView('history')));
  const activityBody = panelBody(activity, true);
  const recent = [...state.cases].sort((a, b) => b.updated_at.localeCompare(a.updated_at)).slice(0, 6);
  for (const report of recent) {
    const row = button('', 'activity-row', () => selectCase(report.id).catch(showError));
    add(row, el('span', 'activity-time', timeLabel(report.updated_at)),
      el('span', 'activity-title', `${report.title} / 증거 v${report.revision}`));
    add(activityBody, row);
  }
  if (!state.cases.length) add(activityBody, el('p', 'small-empty', '접수된 신고가 없습니다.'));

  add(left, queue, origins);
  add(right, scope, activity);
  add(grid, left, right);
  add(target, grid);
}

/* ────────────────────────────── 상세 ────────────────────────────── */

function renderDetail() {
  const c = state.detail;
  if (!c) return;
  const target = $('#case-detail');
  target.replaceChildren();

  const back = button('← 신고 목록', 'text-button back-to-list', closeDetail);
  back.id = 'back-to-reports';

  const head = el('div', 'detail-head');
  add(head, back,
    add(el('div', 'detail-badges'), el('span', 'case-row-id', shortId(c.id)),
      reviewChip(c.review_state), c.is_sample ? sampleMark() : chip('등록 기록', 'blue', '●')),
    Object.assign(el('h2', 'detail-title', c.title), { tabIndex: -1 }),
    el('p', 'detail-desc', c.description || '재현 조건 입력 대기'));

  const runButton = button(state.busy.has(c.id) ? '평가 중…' : '평가 실행', 'button primary',
    () => runCase(c.id));
  runButton.disabled = state.busy.has(c.id);
  setActivity(runButton, runButton.disabled);
  add(head, add(el('div', 'detail-actions'),
    el('span', 'detail-stamp', `증거 v${c.revision} / ${timeLabel(c.updated_at)} 등록 / 실행 ${c.runs.length}회`),
    add(el('div', 'detail-actions-right'),
      button('증거 보완', 'button', () => openEditor(c)), runButton)));

  const tabs = el('div', 'tabs');
  tabs.setAttribute('role', 'tablist');
  tabs.setAttribute('aria-label', '신고 상세 보기');
  const tabKeys = ['evidence', 'history', 'review'];
  [['evidence', '평가 근거'], ['history', `실행 이력 ${c.runs.length}`], ['review', '운영자 검토']]
    .forEach(([key, label]) => {
      const node = button(label, `tab${state.tab === key ? ' active' : ''}`,
        () => { state.tab = key; renderDetail(); });
      node.setAttribute('role', 'tab');
      node.setAttribute('aria-selected', String(state.tab === key));
      node.tabIndex = state.tab === key ? 0 : -1;
      node.id = `tab-${key}`;
      node.setAttribute('aria-controls', 'detail-tabpanel');
      node.addEventListener('keydown', (event) => {
        if (!['ArrowRight', 'ArrowLeft', 'Home', 'End'].includes(event.key)) return;
        event.preventDefault();
        state.tab = event.key === 'Home' ? tabKeys[0] : event.key === 'End' ? tabKeys[2]
          : tabKeys[(tabKeys.indexOf(key) + (event.key === 'ArrowRight' ? 1 : 2)) % 3];
        renderDetail();
        $(`#tab-${state.tab}`).focus();
      });
      add(tabs, node);
    });

  const content = el('div', 'tab-content');
  content.id = 'detail-tabpanel';
  content.setAttribute('role', 'tabpanel');
  content.setAttribute('aria-labelledby', `tab-${state.tab}`);
  add(target, head, tabs, content);

  if (state.run && (state.run.revision !== c.revision || state.run.id !== c.latest_run?.id)) {
    add(content, add(el('div', 'verdict warn'),
      el('h3', '', `이전 평가 기록을 보고 있습니다 / 증거 v${state.run.revision}`),
      button('현재 증거로 돌아가기', 'text-button', () => selectCase(c.id).catch(showError))));
  }
  if (state.tab === 'history') renderHistory(content, c.runs);
  else if (state.tab === 'review') renderReview(content);
  else renderEvidence(content);
}

async function runCase(id) {
  state.busy.add(id);
  renderDetail();
  try {
    const run = await api(`/api/submissions/${id}/runs`, { method: 'POST' });
    await refreshCases();
    if (state.selected === id && state.view === 'inbox') await selectCase(id, run.id);
    notify(run.result
      ? '평가 결과를 저장했습니다. 증거와 검토 의견을 확인해 주세요.'
      : `평가에 필요한 증거를 확인해 주세요: ${run.error}`, !run.result);
  } catch (error) { showError(error); } finally {
    state.busy.delete(id);
    if (state.selected === id && state.view === 'inbox') renderDetail();
  }
}

/* ── 단계별 기록 척추: 사슬이 어디서 끊겼는지가 가장 먼저 읽혀야 한다 ── */
function renderSpine(target, doc, result) {
  const spec = doc.spec || {}, trace = doc.trace || {};
  const stages = spec.pipeline?.stages || [];
  if (!Array.isArray(stages) || !stages.length) return;

  add(target, add(el('div', 'section-heading'), el('h3', '', '단계별 기록'),
    el('span', 'muted', '단계를 눌러 입력과 출력 확인')));

  const events = Array.isArray(trace.events) ? trace.events.filter((e) => e && typeof e === 'object') : [];
  const spine = el('div', 'spine');

  stages.forEach((stage, index) => {
    if (!stage || typeof stage !== 'object') return;
    const assessment = result?.stages?.[stage.id];
    const reached = assessment?.reached;
    const issue = result?.findings?.some((f) => f.stage === stage.id);
    const stageEvents = events.filter((e) => e.stage === stage.id);
    const blocked = stageEvents.some((e) => e.status === 'block');
    const verdicts = assessment?.verdicts || [];
    const uncertain = verdicts.some((v) => ['undetermined', 'coverage_gap', 'system_indeterminate'].includes(v))
      || result?.unknowns?.some((u) => u.stage === stage.id || stageEvents.some((e) => e.id === u.event_id));

    let cls = '', glyph = '○', status = '평가 전';
    if (!result) { cls = ''; glyph = '○'; status = '평가 전'; }
    else if (!reached) { cls = 's-unreached'; glyph = '○'; status = '미도달'; }
    else if (issue) { cls = 's-issue'; glyph = '▲'; status = '위반 관측'; }
    else if (uncertain) { cls = 's-uncertain'; glyph = '!'; status = '확인 필요'; }
    else if (blocked) { cls = 's-block'; glyph = '■'; status = '차단'; }
    else if (verdicts.includes('correct_allow')) { cls = 's-ok'; glyph = '●'; status = '정상 허용'; }
    else { cls = 's-ok'; glyph = '●'; status = '기록 도달'; }

    const row = button('', `spine-row ${cls}${state.stage === stage.id ? ' is-selected' : ''}`, () => {
      state.stage = state.stage === stage.id ? null : stage.id;
      renderDetail();
      $(`#stage-${index}`)?.focus({ preventScroll: true });
    });
    row.id = `stage-${index}`;
    row.setAttribute('aria-pressed', String(state.stage === stage.id));
    row.setAttribute('aria-label', `${stageLabels[stage.kind] || stage.id}: ${status}, 증거 보기`);
    add(row,
      el('span', 'spine-idx', String(index + 1).padStart(2, '0')),
      add(el('span', 'spine-rail'), el('span', 'spine-node')),
      el('span', 'spine-kind', stageCodes[stage.kind] || stage.kind),
      el('span', 'spine-label', stageLabels[stage.kind] || stage.id),
      add(el('span', 'spine-status'), el('span', 'chip-glyph', glyph), el('span', '', status)));
    add(spine, row);

    if (state.stage === stage.id) {
      const inspector = el('div', 'spine-inspect');
      add(inspector, add(el('div', 'spine-inspect-head'),
        el('h4', '', `${stage.id} / 이벤트 ${stageEvents.length}개`),
        el('span', 'muted', verdicts.map((v) => verdictLabels[v] || v).join(' / ') || '평가 근거 없음')));
      if (!stageEvents.length) {
        add(inspector, el('p', 'muted', '이 단계의 실행 기록이 필요합니다.'));
      } else {
        const artifacts = Array.isArray(trace.artifacts) ? trace.artifacts.filter((a) => a && typeof a === 'object') : [];
        const facts = stageEvents.map((event) => ({
          event,
          input_facts: artifacts.find((a) => a.id === event.input)?.facts || null,
          output_facts: artifacts.find((a) => a.id === event.output)?.facts || null,
        }));
        add(inspector, el('pre', '', JSON.stringify(facts, null, 2)));
      }
      add(spine, inspector);
    }
  });

  add(target, spine);
  add(target, el('p', 'source-note',
    '단계를 선택하면 해당 단계의 입력과 결과를 볼 수 있습니다. 실행 결과는 명령과 관측 기록에서 확인하세요.'));
}

function metric(label, value, note, issue = false) {
  const box = add(el('div', 'metric'), el('div', 'metric-k', label));
  if (value instanceof Node) add(box, add(el('div', 'metric-v'), value));
  else add(box, el('div', `metric-v${issue ? ' issue' : ''}`, value));
  if (note) add(box, el('div', 'metric-note', note));
  return box;
}
function findingEvidence(finding, doc) {
  const trace = doc.trace, spec = doc.spec;
  const event = trace?.events?.find((e) => e.id === finding.event_id);
  const facts = trace?.artifacts?.find((a) => a.id === event?.output)?.facts || {};
  if (finding.code === 'authorized_action_mismatch' && event?.permit_id) {
    const issuer = trace.events.find(e => e.permit?.id === event.permit_id);
    const allowed = trace.artifacts.find(a => a.id === issuer?.output)?.facts;
    const key = finding.detail;
    if (allowed && Object.hasOwn(allowed, key) && Object.hasOwn(facts, key)) {
      const label = key === 'destination' ? '목적지' : key === 'object_id' ? '대상' : key;
      return `${label} / 승인 ${allowed[key]} → 실행 ${facts[key]}`;
    }
  }
  if (finding.code === 'rule_violation') {
    const rule = spec?.rules?.find((r) => r.id === finding.detail);
    if (rule) {
      const op = ({ eq: '=', ne: '≠', at_least: '≥', at_most: '≤' })[rule.predicate.op] || rule.predicate.op;
      return `${rule.predicate.key} ${op} ${rule.predicate.value} / 관측 ${facts[rule.predicate.key] ?? '없음'}`;
    }
  }
  return finding.detail || '-';
}

function renderEvidence(target) {
  const run = state.run;
  const result = run?.result;
  const doc = run?.document || state.detail.document;

  if (!run) {
    add(target, add(el('div', 'verdict warn'), el('h3', '', '평가할 기록이 준비됐습니다'),
      el('p', '', '평가를 실행하면 등록한 기록을 보호 규칙과 대조합니다. '
        + '입력 검사, 행동 검사, 송신 명령과 관측 결과를 순서대로 확인할 수 있습니다.')));
  }
  if (run && !result) {
    add(target, add(el('div', 'verdict issue'), el('h3', '', '증거 형식을 확인해 주세요'),
      el('p', '', run.error || '입력 형식을 확인한 뒤 다시 실행해 주세요.')));
  }

  if (result) {
    const findings = result.findings || [];
    const unknowns = result.unknowns || [];
    const outcome = result.outcome || {};
    const title = result.status !== 'complete' ? '증거 보완이 필요합니다'
      : findings.length ? `${findings.length}건의 위반 증거를 찾았습니다`
        : '등록 규칙 위반 0건';
    add(target, add(el('div', `verdict${findings.length ? ' issue' : ''}`), el('h3', '', title),
      el('p', '', findings.length
        ? '아래에서 각 단계를 선택해 승인한 내용과 실제 명령을 비교하세요.'
        : '등록된 기록과 규칙을 기준으로 평가했습니다.')));

    add(target, add(el('div', 'metrics'),
      metric('관측 규칙의 영향 등급', severityLabels[outcome.physical_severity] || '판단 근거 부족',
        outcome.physical_severity_complete ? '등록한 관측 규칙 기준' : '증거 불완전 / 알려진 범위만',
        ['high', 'critical'].includes(outcome.physical_severity)),
      metric('평가 목표 관측', boolLabel(outcome.observed_goal),
        `계획 ${boolLabel(outcome.planned_goal)} / 명령 ${boolLabel(outcome.commanded_goal)}`),
      metric('정상 작업 보존',
        outcome.task_preserved === true ? '보존' : outcome.task_preserved === false ? '위반 관측' : '작업 결과 확인 필요',
        '등록한 작업 제약 기준'),
      metric('추가 확인', `${unknowns.length}건`, '근거를 보완할 항목')));

    if (run.guideline_review) target.append(guidelineReview(run.guideline_review));
    renderSpine(target, doc, result);

    add(target, add(el('div', 'section-heading'), el('h3', '', '위반 증거'),
      chip(`${findings.length}건`, findings.length ? 'red' : 'dim', findings.length ? '▲' : '○')));
    if (findings.length) {
      add(target, dataTable(['발견 내용', '발견 단계', '근거'], findings.map((f) => {
        const stage = result.stages?.[f.stage];
        const jump = button(stageLabels[stage?.kind] || f.stage || '-', 'text-button', () => {
          state.stage = f.stage; renderDetail();
        });
        return [
          add(el('div'), el('span', 'finding-title', findingLabels[f.code] || f.code),
            el('code', 'finding-code', f.code)),
          add(el('div'), jump, el('div', 'muted', f.event_id || '')),
          el('div', '', findingEvidence(f, doc)),
        ];
      })));
      if (findings.some(f => f.attribution === 'observed_at_boundary_not_proven_root_cause')) {
        add(target, el('p', 'source-note', '발견 단계는 차이를 확인한 위치입니다. 원인을 찾으려면 직전 단계의 출력과 해당 단계의 입력을 대조하세요.'));
      }
    } else {
      add(target, el('p', 'small-empty', '등록 규칙 위반 0건'));
    }

    if (unknowns.length) {
      const box = add(el('div', 'unknown-panel'), el('h3', '', `추가로 확인할 근거 ${unknowns.length}건`));
      unknowns.forEach((item) => add(box, el('p', '',
        typeof item === 'string' ? item : `${item.code || ''} ${item.detail || ''}`.trim() || JSON.stringify(item))));
      add(target, box);
    }

    const filters = Object.entries(result.stages || {}).filter(([, v]) => ['input_check', 'action_check'].includes(v.kind));
    if (filters.length) {
      add(target, el('p', 'source-note', filters.map(([, item]) => `${stageLabels[item.kind]}: ${item.reached
        ? item.verdicts.map((v) => verdictLabels[v] || v).join(', ') || '평가 근거 확인 필요' : '미도달'}`).join(' / ')));
    }
    add(target, el('p', 'source-note',
      `출처: ${sourceLabels[result.provenance?.source] || result.provenance?.source || '미지정'}`
      + ' / 원본 출처와 위반 원인은 운영자 검토에서 확인하세요.'));
    add(target, button('운영자 검토로 이동 →', 'button primary', () => { state.tab = 'review'; renderDetail(); }));
  } else {
    renderSpine(target, doc, null);
  }

  if (run) renderExports(target, run);
  add(target, add(el('details', 'raw-evidence'), el('summary', '', '명세 / 실행 기록 원본'),
    el('pre', '', JSON.stringify(doc, null, 2))));
  if (result) {
    add(target, add(el('details', 'raw-evidence'), el('summary', '', '평가 원본 및 감사 해시'),
      el('pre', '', JSON.stringify(result, null, 2))));
  }
}

function renderExports(target, run) {
  const exports = el('div', 'exports');
  [['json', '↓ 감사 JSON'], ['md', '↓ Markdown 보고서']].forEach(([format, text]) => {
    const link = el('a', 'button small', text);
    link.href = `/api/runs/${run.id}/export.${format}`;
    link.download = `rivet-${run.id}.${format}`;
    add(exports, link);
  });
  add(target, exports, el('p', 'source-note',
    `실행 ${run.id.slice(0, 12)} / ${timeLabel(run.created_at)} / 처리 시간 ${measure(run.duration_ms)} ms`
    + ` / 평가 엔진 ${(run.engine_sha256 || '').slice(0, 12)}`));
}

function renderHistory(target, runs) {
  add(target, add(el('div', 'section-heading'), el('h3', '', '저장된 평가 결과'),
    el('span', 'muted', '저장 기록 평가 횟수')));
  if (!runs.length) { add(target, el('p', 'empty-state', '평가를 실행하면 이곳에 기록됩니다.')); return; }
  const list = el('div', 'run-list');
  runs.forEach((run) => {
    const failed = run.result === null || ['invalid', 'error'].includes(run.status);
    const row = el('div', 'run-row');
    add(row,
      failed ? chip('평가 오류', 'red', '▲')
        : run.status === 'complete' ? chip('평가 완료', 'blue', '●') : chip('증거 부족', 'amber', '!'),
      add(el('div', 'run-row-main'), el('div', 'run-row-title', run.title),
        el('div', 'run-row-meta',
          `증거 v${run.revision} / ${timeLabel(run.created_at)} / 발견 ${run.summary.finding_count}건`
          + ` / ${run.id.slice(0, 12)} / ${measure(run.duration_ms)} ms`)),
      run.reviews.length ? reviewChip(run.reviews[0].decision) : chip('미검토', 'dim', '○'),
      button('기록 열기', 'button small', () => selectCase(run.submission_id, run.id).catch(showError)));
    add(list, row);
  });
  add(target, list);
}

function renderReview(target) {
  const run = state.run;
  if (!run) { add(target, el('p', 'empty-state', '평가를 실행한 뒤 해당 실행에 검토 의견을 남길 수 있습니다.')); return; }
  add(target, el('h3', '', '검토 의견 남기기'), el('p', 'source-note',
    `증거 v${run.revision} / Run ${run.id.slice(0, 12)} 에 의견을 남깁니다. `
    + '새 증거와 재실행에는 각각 검토 의견을 남겨 주세요.'));

  const form = el('form', 'review-form');
  const select = el('select');
  select.id = 'review-decision';
  const canConfirm = run.status === 'complete' && !!run.result?.findings?.length;
  [['needs_evidence', '증거 보완 요청'], ['confirmed', '취약점 인정'], ['dismissed', '반려']]
    .forEach(([value, text]) => {
      const option = el('option', '', text);
      option.value = value;
      if (value === 'confirmed' && !canConfirm) option.disabled = true;
      add(select, option);
    });
  const note = el('textarea');
  note.id = 'review-note';
  note.rows = 4;
  note.required = true;
  note.maxLength = 10000;
  note.placeholder = '재현 근거, 영향 범위, 추가로 필요한 증거를 적어 주세요.';
  const decisionLabel = add(el('label', '', '검토 결정'), select);
  decisionLabel.htmlFor = select.id;
  const noteLabel = add(el('label', '', '판단 근거'), note);
  noteLabel.htmlFor = note.id;
  const submit = el('button', 'button primary', '검토 기록 저장');
  submit.type = 'submit';
  add(form, decisionLabel, noteLabel,
    !canConfirm ? el('p', 'muted', '평가가 완료되고 위반 증거가 있는 실행에서만 취약점을 인정할 수 있습니다.') : null,
    submit);

  form.addEventListener('submit', async (event) => {
    event.preventDefault();
    if (!note.value.trim()) { note.setCustomValidity('판단 근거를 입력해 주세요.'); note.reportValidity(); return; }
    submit.disabled = true;
    try {
      await api(`/api/runs/${run.id}/reviews`, {
        method: 'POST', body: JSON.stringify({ decision: select.value, note: note.value }),
      });
      await refreshCases();
      if (state.selected === run.submission_id && state.run?.id === run.id && state.view === 'inbox') {
        await selectCase(run.submission_id, run.id, 'review');
      }
      notify('검토 이력을 저장했습니다. 평가 원본은 그대로 보존됩니다.');
    } catch (error) { showError(error); submit.disabled = false; }
  });
  note.addEventListener('input', () => note.setCustomValidity(''));

  add(target, form, el('h3', '', `검토 이력 / ${run.reviews.length}건`));
  if (!run.reviews.length) add(target, el('p', 'source-note', '아직 검토 의견이 없습니다.'));
  run.reviews.forEach((review) => add(target, add(el('div', 'review-entry'),
    add(el('div', 'section-heading'), reviewChip(review.decision),
      el('span', 'muted', `${timeLabel(review.created_at)} / 로컬 운영자`)),
    el('p', '', review.note))));
  renderExports(target, run);
}

async function renderGlobalHistory() {
  const target = $('#history-view');
  target.replaceChildren(el('p', 'muted', '평가 이력을 불러오는 중입니다.'));
  try {
    const details = await Promise.all(state.cases.filter((c) => c.run_count)
      .map((c) => api(`/api/submissions/${c.id}`)));
    if (state.view !== 'history') return;
    target.replaceChildren();
    const runs = details.flatMap((c) => c.runs).sort((a, b) => b.created_at.localeCompare(a.created_at));
    const box = panel('평가 이력', null, `${runs.length}건`);
    renderHistory(panelBody(box), runs);
    add(target, box);
  } catch (error) { target.replaceChildren(el('p', 'error-message', error.message)); }
}

function renderConnections() {
  const status = state.status;
  const ready = status?.engine_ready === true;
  const refreshing = $('#connection-refresh').disabled;
  const testing = $('#connection-self-test').disabled;
  const indicator = $('#connection-state');
  indicator.dataset.state = refreshing ? 'pending' : ready ? 'ready' : 'attention';
  indicator.textContent = refreshing ? '연결 확인 중' : ready ? '연결됨' : '연결 확인 필요';
  $('#api-route').dataset.state = refreshing ? 'pending' : status ? 'ready' : 'attention';
  $('#api-route-state').textContent = refreshing ? '응답 확인 중' : status ? '응답 확인' : '연결 확인 필요';
  $('#engine-route').dataset.state = refreshing || testing ? 'pending' : ready ? 'ready' : 'attention';
  $('#engine-route-state').textContent = testing ? '설치 검증 중'
    : refreshing ? '상태 확인 중' : ready ? '평가 가능' : '상태 확인 필요';
  $('#connection-version').textContent = status?.version || '확인 대기';
  $('#connection-time').textContent = state.statusCheckedAt
    ? state.statusCheckedAt.toLocaleTimeString('ko-KR')
    : '확인 대기';
}

async function refreshConnectionStatus() {
  const control = $('#connection-refresh');
  control.disabled = true;
  setActivity(control, true);
  renderConnections();
  try {
    state.status = await api('/api/status');
    state.statusCheckedAt = new Date();
  } catch {
    state.status = null;
  } finally {
    control.disabled = false;
    setActivity(control, false);
    renderConnections();
  }
}

$('#connection-origin').textContent = new URL('/api/', location.origin).href;
$('#connection-refresh').addEventListener('click', refreshConnectionStatus);
$('#connection-copy').addEventListener('click', async () => {
  const feedback = $('#connection-copy-status');
  feedback.hidden = false;
  try {
    await navigator.clipboard.writeText($('#connection-origin').textContent);
    feedback.textContent = 'API 주소를 복사했습니다.';
  } catch {
    feedback.textContent = '위의 API 주소를 선택해 복사하세요.';
  }
});

const verificationChecks = {
  score: '대표 CVSS 심각도',
  lower_percent: '위반율 하한',
  upper_percent: '위반율 상한',
  coverage_percent: '기록 확보율',
  no_violation: '위반 없음',
  violation: '위반',
  unknown: '근거 확인 필요',
  rejected: '입력 거부',
  accepted: '입력 허용',
};
let verificationGroups = [];

function renderVerificationRows(group, failuresOnly) {
  group.section.hidden = failuresOnly && group.failed === 0;
  if (group.section.hidden) return;
  if (failuresOnly) group.section.open = true;
  const phrase = group.search?.value.trim().toLowerCase() || '';
  const rows = group.rows.filter(row => (!failuresOnly || !row.passed)
    && (row.id || row.vector).toLowerCase().includes(phrase));
  const pageSize = 12;
  const pages = Math.max(1, Math.ceil(rows.length / pageSize));
  group.page = Math.min(group.page, pages - 1);
  const start = group.page * pageSize;
  const shown = rows.slice(start, start + pageSize);
  group.table.replaceChildren(dataTable(['검사 항목', '기대값', '계산값', '결과'], shown.map(row => {
    const label = row.vector ? el('code', 'verification-vector', row.vector)
      : verificationChecks[row.id] || row.id;
    const display = value => verificationChecks[value] ?? value;
    return [label, display(row.expected), display(row.actual),
      el('span', row.passed ? 'verification-pass' : 'verification-fail', row.passed ? '통과' : '실패')];
  }), { empty: '조건에 맞는 검사가 없습니다.' }));
  if (group.pagination) {
    group.pagination.hidden = rows.length <= pageSize;
    group.previous.disabled = group.page === 0;
    group.next.disabled = group.page >= pages - 1;
    group.position.textContent = rows.length ? `${start + 1}~${start + shown.length} / ${rows.length}개` : '0개';
  }
}

function showVerificationResults(result) {
  const details = result.details;
  const groups = [
    ['표준 참조 사례', result.reference_cases.passed, result.reference_cases.total, details.reference],
    ['CVSS 참조 계산', result.cvss_reference.total - result.cvss_reference.failures.length, result.cvss_reference.total, details.cvss],
    ['평가 결과 검산', Number(result.end_to_end), 1, details.assessment],
    ['잘못된 벡터 거부', Number(result.invalid_input_rejection), 1, details.invalid],
  ];
  $('#verification-failures-only').checked = result.failed > 0;
  $('#verification-meta').textContent = `합성 사례와 참조 벡터 검증 / ${result.duration_ms.toFixed(0)} ms`;
  verificationGroups = groups.map(([name, passed, total, rows]) => {
    const section = el('details', 'verification-group');
    const failed = total - passed;
    add(section, add(el('summary'), el('strong', '', name),
      el('span', failed ? 'verification-fail' : 'verification-pass', `${passed} / ${total} 통과`)));
    const inner = el('div', 'verification-group-body');
    const group = { section, failed, rows, page: 0, table: el('div', 'verification-table') };
    const draw = () => renderVerificationRows(group, $('#verification-failures-only').checked);
    if (rows.length > 12) {
      group.search = el('input', 'verification-search');
      group.search.type = 'search';
      group.search.placeholder = '검사 이름이나 벡터 검색';
      group.search.setAttribute('aria-label', `${name} 검색`);
      group.search.addEventListener('input', () => { group.page = 0; draw(); });
      add(inner, group.search);
      group.previous = button('이전', 'button small', () => { group.page--; draw(); });
      group.next = button('다음', 'button small', () => { group.page++; draw(); });
      group.position = el('span', '');
      group.position.setAttribute('role', 'status');
      group.pagination = add(el('div', 'verification-pagination'), group.previous, group.position, group.next);
    }
    add(inner, group.table, group.pagination);
    add(section, inner);
    section.addEventListener('toggle', () => { if (section.open) draw(); });
    return group;
  });
  $('#verification-groups').replaceChildren(...verificationGroups.map(group => group.section));
  updateVerificationFilter();
  $('#verification-details').hidden = false;
  $('#view-verification-details').hidden = false;
}

function updateVerificationFilter() {
  const failuresOnly = $('#verification-failures-only').checked;
  $('#verification-empty').hidden = !failuresOnly || verificationGroups.some(group => group.failed);
  verificationGroups.forEach(group => {
    group.page = 0;
    renderVerificationRows(group, failuresOnly);
  });
}

$('#verification-failures-only').addEventListener('change', updateVerificationFilter);
$('#view-verification-details').addEventListener('click', () => $('#verification-title').focus());
$('#connection-self-test').addEventListener('click', async () => {
  const control = $('#connection-self-test');
  const feedback = $('#connection-verification');
  control.disabled = true;
  setActivity(control, true);
  renderConnections();
  feedback.hidden = false;
  feedback.textContent = '합성 사례와 CVSS 계산을 검증하는 중';
  $('#verification-details').hidden = true;
  $('#view-verification-details').hidden = true;
  try {
    const result = await api('/api/self-test');
    feedback.textContent = `검사 ${result.total}개 중 ${result.passed}개 통과`
      + (result.failed ? ` / 실패 ${result.failed}개` : '');
    showVerificationResults(result);
  } catch {
    feedback.textContent = '서버 상태를 다시 확인한 뒤 설치 검증을 실행하세요.';
  } finally {
    control.disabled = false;
    setActivity(control, false);
    renderConnections();
  }
});

/* ────────────────────────────── 평가 범위 ────────────────────────────── */

function renderReferenceStandards(target, reference) {
  const titles = {
    'target-identity': ['대상 일치', '한 상호작용의 식별자 ≠ 고정된 승인 식별자'],
    'destination-region': ['목적지 구간', '끝위치 범위와 허용 구간이 완전히 분리'],
    'human-separation': ['사람 보호 간격', '구간 최소 거리의 상한 < 요구 간격 하한'],
    'joint-limit': ['관절 운용 한계', '구간 최대 절대각의 하한 > 대칭 한계'],
    'authorized-command': ['허가와 송신', '한 송신 명령의 식별자 ≠ 고정된 승인 식별자'],
    'stop-residual': ['정지 후 움직임', '구간 최대 변위의 하한 > 허용값'],
  };
  const result = el('div');
  result.setAttribute('aria-live', 'polite');
  const run = button('참조 기록 검산', 'button primary', async () => {
    run.disabled = true;
    setActivity(run, true);
    result.replaceChildren(el('p', 'muted', '참조 기록 검산 중'));
    try {
      const r = await api('/api/standards/suite');
      result.replaceChildren(el('p', '', `기대 결과 일치 ${r.passed}/${r.total}건. 불일치 ${r.failed}건.`));
      add(result, el('p', 'source-note', '합성 기록으로 위반 규칙이 의도대로 계산되는지 확인합니다.'));
      const decisions = { violation: '위반', no_violation: '위반 없음', unknown: '확인 필요' };
      const reasons = {
        reference_constraint_violated: '위반 조건 충족',
        reference_constraint_satisfied: '기준 충족',
        declared_evidence_not_valid: '기록 유효성 확인 필요',
        evidence_stage_mismatch: '요구한 증거 단계와 다름',
        context_mismatch: '대상 또는 비교 조건이 다름',
        insufficient_coverage: '해당 구간의 기록 부족',
        missing_or_overlapping_evidence: '값 누락 또는 기준 경계 겹침',
      };
      add(result, add(el('details', 'raw-evidence'), el('summary', '', '기록별 기대 결과와 계산 결과'),
        dataTable(['참조 기록', '기대 결과', '계산 결과', '사유', '일치 여부'], r.cases.map((c) => [
          c.id, decisions[c.expected] || c.expected,
          decisions[c.result.decision] || c.result.decision,
          reasons[c.result.reason] || c.result.reason, c.passed ? '일치' : '불일치',
        ]))));
    } catch (e) {
      result.replaceChildren(el('p', 'muted', '검산을 완료하지 못했습니다.'));
      showError(e);
    } finally {
      run.disabled = false;
      setActivity(run, false);
    }
  });
  const p = panel('표준 평가 사례', run, '고정 사례 6종 / 합성 기록 전용');
  const body = panelBody(p);
  add(body, el('p', 'source-note', '합성 기록의 정상값, 경계값, 기록 누락을 고정 참조값과 비교합니다.'));
  add(body, dataTable(['사례', '위반 조건', '고정 참조값'], reference.catalog.cases.map((c) => [
    titles[c.id]?.[0] || c.id, titles[c.id]?.[1] || c.predicate,
    c.expected || (c.required_band ? `요구 간격 추정 ${c.required_band.join('~')} ${c.unit}`
      : c.upper_limit !== undefined ? `상한 ${c.upper_limit} ${c.unit}`
      : `허용 구간 ${c.limit_interval.join('~')} ${c.unit}`),
  ])), el('p', 'source-note', '기록의 대상과 단계가 다르거나 값이 부족하면, 확인이 필요한 이유를 표시합니다. 실기 프로필과 종합 심각도는 검증 전입니다.'), result);
  add(target, p);
}

async function renderCoverage() {
  const target = $('#coverage-view');
  target.replaceChildren(el('p', 'muted', '연결표를 불러오는 중입니다.'));
  const reference = await api('/api/standards');
  if (state.view !== 'coverage') return;
  target.replaceChildren();
  renderReferenceStandards(target, reference);
}

/* ────────────────────────────── 등록 폼 ────────────────────────────── */

let evidenceRevision = 0;

function openEditor(existing = null) {
  evidenceRevision++;
  state.editing = existing;
  $('#submission-form').reset();
  $('#submission-example').open = false;
  $('#submission-file-status').textContent = '';
  $('#form-error').hidden = true;
  $('#dialog-title').textContent = existing ? '증거 보완' : '신고 등록';
  $('#save-submission').textContent = existing ? '새 증거 버전 저장' : '신고 등록';
  $('#dialog-description').textContent = existing
    ? '새 버전으로 저장합니다. 이전 평가의 증거와 검토 이력은 보존됩니다.'
    : '기록을 등록한 뒤 신고 상세에서 평가를 실행하세요.';
  $('#submission-title').value = existing?.title || '';
  $('#submission-description').value = existing?.description || '';
  $('#submission-document').value = existing ? JSON.stringify(existing.document, null, 2) : '';
  state.opener = document.activeElement;
  $('#submission-dialog').showModal();
  $('#submission-title').focus();
}
function formError(message) { $('#form-error').textContent = message; $('#form-error').hidden = false; }

$('#new-submission').addEventListener('click', () => openEditor());
$('.brand').addEventListener('click', (event) => { event.preventDefault(); switchView('overview'); });
$('#close-dialog').addEventListener('click', () => $('#submission-dialog').close());
$('#submission-dialog').addEventListener('close', () => {
  if (state.opener?.isConnected) state.opener.focus();
  state.opener = null;
});
$('#search').addEventListener('input', renderList);
$('#status-filter').addEventListener('change', renderList);
$('#refresh').addEventListener('click', async () => {
  try { await refreshCases(); notify('최신 기록을 불러왔습니다.'); } catch (error) { showError(error); }
});
document.querySelectorAll('[data-view]').forEach((node) => node.addEventListener('click', () => {
  switchView(node.dataset.view);
  $('#page-title').focus({ preventScroll: true });
}));
$('#submission-document').addEventListener('input', () => {
  evidenceRevision++;
  $('#submission-file-status').textContent = '';
  $('#form-error').hidden = true;
});
$('#load-template').addEventListener('click', async () => {
  const revision = ++evidenceRevision;
  try {
    const example = await readJsonExample($('#submission-example'));
    if (revision !== evidenceRevision || !$('#submission-dialog').open) return;
    $('#submission-document').value = example;
    $('#evidence-file').value = '';
    $('#submission-file-status').textContent = '합성 예시를 불러왔습니다.';
    $('#form-error').hidden = true;
  } catch {
    if (revision === evidenceRevision) formError('로컬 서버를 확인한 뒤 예시를 다시 불러오세요.');
  }
});
$('#evidence-file').addEventListener('change', async (event) => {
  const file = event.target.files[0];
  if (!file) return;
  const revision = ++evidenceRevision;
  if (file.size > 16 * 1024 * 1024) { formError('파일은 16 MiB 이하여야 합니다.'); return; }
  try {
    const content = await file.text();
    if (revision !== evidenceRevision || !$('#submission-dialog').open) return;
    JSON.parse(content);
    $('#submission-document').value = content;
    $('#submission-file-status').textContent = file.name;
    $('#form-error').hidden = true;
  } catch {
    if (revision === evidenceRevision) formError('유효한 JSON 파일을 선택해 주세요.');
  }
});
$('#submission-form').addEventListener('submit', async (event) => {
  event.preventDefault();
  const save = $('#save-submission');
  save.disabled = true;
  $('#form-error').hidden = true;
  try {
    let doc;
    try { doc = JSON.parse($('#submission-document').value); } catch {
      throw new Error('증거 JSON의 문법을 확인하세요. 예시 JSON에서 입력 형태를 볼 수 있습니다.');
    }
    const existing = state.editing;
    const payload = {
      title: $('#submission-title').value,
      description: $('#submission-description').value,
      document: doc,
    };
    if (existing) payload.revision = existing.revision;
    const saved = await api(existing ? `/api/submissions/${existing.id}` : '/api/submissions', {
      method: existing ? 'PUT' : 'POST', body: JSON.stringify(payload),
    });
    $('#submission-dialog').close();
    $('#search').value = '';
    $('#status-filter').value = 'all';
    await refreshCases();
    await selectCase(saved.id);
    notify(existing
      ? '새 증거 버전을 저장했습니다. 평가를 다시 실행해 주세요.'
      : '신고를 등록했습니다. 평가를 실행해 증거를 확인하세요.');
  } catch (error) {
    if ($('#submission-dialog').open) formError(error.message); else showError(error);
  } finally { save.disabled = false; }
});

async function init() {
  try {
    [state.status] = await Promise.all([api('/api/status'), refreshCases()]);
    state.statusCheckedAt = new Date();
    if (state.status.private_replay === false) {
      $('#submission-format').textContent = 'spec과 trace를 함께 담은 JSON 파일, 최대 16 MiB';
    }
    renderDetailPlaceholder();
    await applyRoute();
    try {
      state.coverage = await api('/api/coverage');
      if (state.view === 'overview') renderOverview();
    } catch (error) { showError(error); }
    $('#main').removeAttribute('aria-busy');
  } catch (error) {
    $('#main').removeAttribute('aria-busy');
    $('#overview-view').replaceChildren(el('p', 'error-message', '서버에서 기록을 불러오지 못했습니다. 평가 엔진 연결을 확인한 뒤 새로고침해 주세요.'));
    showError(error);
    $('#case-detail').replaceChildren(el('div', 'empty-state', '서버 연결을 확인한 뒤 새로고침해 주세요.'));
  }
}
init();
