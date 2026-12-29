'use strict';

function setActivity(control, running) {
  control.toggleAttribute('data-running', running);
}

for (const guide of document.querySelectorAll('[data-quick-guide]')) {
  const key = `rivet.quick-guide.${guide.dataset.quickGuide}`;
  try { guide.open = localStorage.getItem(key) !== 'closed'; } catch { /* Storage is optional. */ }
  guide.addEventListener('toggle', () => {
    try { localStorage.setItem(key, guide.open ? 'open' : 'closed'); } catch { /* Storage is optional. */ }
  });
}

const sampleRequests = new WeakMap();
function readJsonExample(example) {
  if (!sampleRequests.has(example)) {
    const request = fetch(example.dataset.jsonExample).then(response => {
      if (!response.ok) throw new Error('예시를 불러오려면 로컬 서버 연결을 확인하세요.');
      return response.json();
    }).then(data => JSON.stringify(data, null, 2)).catch(error => {
      sampleRequests.delete(example);
      throw error;
    });
    sampleRequests.set(example, request);
  }
  return sampleRequests.get(example);
}

for (const example of document.querySelectorAll('[data-json-example]')) {
  example.addEventListener('toggle', async () => {
    if (!example.open) return;
    const preview = example.querySelector('pre');
    preview.textContent = '예시를 불러오는 중입니다.';
    try {
      preview.textContent = await readJsonExample(example);
    } catch {
      preview.textContent = '로컬 서버를 확인한 뒤 예시를 다시 열어 주세요.';
    }
  });
}

// Both the inbox and workbench display the same advisory text as the report.
function guidelineReview(review, describeEvidence) {
  if (!review) return null;
  const element = (tag, value, className) => {
    const node = document.createElement(tag);
    if (className) node.className = className;
    if (value) node.textContent = value;
    return node;
  };
  const section = element('section', '', 'guideline-review');
  const header = element('div', '', 'guideline-heading');
  const help = element('a', '연결 기준 보기');
  help.href = '/guide.html#위협-연결';
  help.target = '_blank';
  help.rel = 'noopener';
  help.setAttribute('aria-label', '가이드라인 연결 기준 보기 (새 탭)');
  header.append(element('h3', '보안 검토와 후속 조치'), help);
  section.append(header);
  for (const item of review.items) {
    const card = element('article', '', 'guideline-item');
    const title = element('h4', item.title);
    title.prepend(element('span', item.reference_id));
    card.append(title, element('p', item.observation));
    const detail = element('details');
    detail.append(element('summary', '예상 영향, 권장 조치와 재시험 기준'));
    const fields = element('dl');
    const references = ids => ids.map(id => [id, review.reference_labels?.[id]].filter(Boolean).join(' ')).join('\n');
    for (const [name, value] of [
      ...(describeEvidence?.(item) ?? []),
      ['예상 영향', item.impact],
      ['권장 조치', item.owner + ' / ' + item.action],
      ['재시험 기준', item.retest],
      ['대표 근거', item.evidence],
      ['확인할 요구사항', references(item.requirement_ids)],
      ['남길 자료', references(item.work_product_ids)],
      ['연결 근거', item.basis === 'contract' ? '평가 계약에 지정' : '실행 근거로 연결'],
    ]) {
      fields.append(element('dt', name), element('dd', value));
    }
    detail.append(fields, element('p', review.title + '의 ' + review.section + '를 기준으로 RIVET이 제안한 검토 항목입니다.', 'guideline-caption'));
    card.append(detail);
    section.append(card);
  }
  for (const message of review.follow_up) section.append(element('p', message, 'guideline-note'));
  return section;
}
