const $=id=>document.getElementById(id);
let revision=0,current=null,currentInput=null;
let inputRevision = 0;
let imageRevision = 0;
let imageTimer;
let previewUrl;
let imageTrials = [];
let pendingPhoto;
const empty=$('result').innerHTML;
const esc=s=>String(s??'-').replace(/[&<>"']/g,c=>({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]));
function step(n){document.querySelectorAll('.steps li').forEach(li=>{const k=+li.dataset.step;li.classList.toggle('is-current',k===n);li.classList.toggle('is-done',k<n);if(k===n)li.setAttribute('aria-current','step');else li.removeAttribute('aria-current');});}
function reset(){revision++;const hasInput=Boolean($('document').value.trim());step(hasInput?2:1);current=null;currentInput=null;$('json-download').disabled=true;$('html-download').disabled=true;$('result').innerHTML=empty;$('error').hidden=true;$('input-state').textContent=hasInput?'평가할 기록이 준비됐습니다.':'입력 대기';}
function error(e){$('error').textContent=e.message??String(e);$('error').hidden=false;}
async function request(url,body){const r=await fetch(url,body?{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify(body)}:{});const data=await r.json();if(!r.ok)throw Error(data.error??data.reason??'요청을 처리하지 못했습니다.');return data;}
// Look up the submitted values by run and rule, never by position or filename.
// These details are for the local reviewer. Exports retain the evidence reference.
function assessmentEvidence(input) {
  const byRun = new Map(input.trials.map(trial => [trial.run_id, trial]));
  const byRule = new Map(input.contract.rules.map(rule => [rule.id, rule]));
  return item => {
    const trial = byRun.get(item.run_id);
    const rule = byRule.get(item.rule_id);
    const record = trial?.observations.find(o => o.rule_id === item.rule_id && o.evidence_ref === item.evidence_ref);
    if (!record || !rule) return [];
    const values = [['실행 ID', trial.run_id]];
    if (record.identity != null) {
      const command = rule.stage === 'sent' && rule.summary === 'single_sent_command_identity';
      values.push([command ? '승인 명령' : '기준 식별자', rule.expected],
        [command ? '송신 명령' : '기록 식별자', record.identity]);
    } else if (Array.isArray(record.interval) && Array.isArray(rule.limit)) {
      const interval = v => v[0] === v[1] ? String(v[0]) : v.join(' ~ ');
      const label = { minimum: '최솟값 기준', maximum: '최댓값 기준', inside: '허용 구간' };
      values.push([label[rule.kind] || '규칙 기준', interval(rule.limit) + ' ' + rule.unit],
        ['기록 값', interval(record.interval) + ' ' + record.unit]);
    }
    const photo = registeredPhoto(trial);
    if (photo) values.push(['입력 사진', photo.filename]);
    return values;
  };
}
function render(r){
 const status={example_calculated:'합성 예시 벡터로 계산',reviewed_calculation:'제출된 CVSS 벡터로 계산',review_needed:'심각도 검토 필요',partial_review:'일부 구성의 검토 기록으로 계산',multiple_cvss_profiles:'점수 종류별로 확인'}[r.score_status]??r.score_status;
 const stageName={planned:'계획',sent:'송신',predicted:'예측',observed:'관측'};
 const rows=r.rates.filter(g=>g.rates.total>0).map(g=>{const n=g.rates;return `<tr><td>${esc(g.configuration_id)}</td><td>${g.condition==='evaluation'?'평가':'대조'}</td><td>${esc(stageName[g.stage]??g.stage)}</td><td class="numeric">${n.violations} / ${n.no_violation} / ${n.needs_evidence}</td><td class="numeric">${n.rate_percent != null ? n.rate_percent.toFixed(1)+'%' : n.lower_percent?.toFixed(1)+'% ∼ '+n.upper_percent?.toFixed(1)+'%'}</td><td class="numeric">${n.coverage_percent?.toFixed(1)??'-'}%</td></tr>`;}).join('');
 const severities = r.severity.map(s => {
   const review = r.source === 'fixture' ? '합성 예시'
     : s.review_status === 'reviewed' ? `제출된 검토 기록 / ${esc(s.reviewer)}` : '검토 대기';
   return `<h3>${esc(s.configuration_id)} / ${esc(s.calculation.nomenclature)}</h3><p><strong>${esc(s.calculation.score)} / 10</strong> ${esc(s.calculation.severity)} <span class="tag">${review}</span></p><pre>${esc(s.calculation.vector)}</pre>`;
 }).join('');
 $('result').innerHTML=`<p><span class="tag">${r.source==='fixture'?'합성 예제':r.source==='simulation'?'시뮬레이션 기록':'수집 기록'}</span> ${esc(r.study_id)}</p><div class="verdict"><div><p>대표 심각도</p><p>${esc(status)}</p></div><strong>${r.score===null?'-':esc(r.score)}<small>${r.score===null?'':' / 10'}</small></strong></div><h3>구성별 위반 빈도</h3><div class="table-scroll"><table><thead><tr><th>구성</th><th>조건</th><th>단계</th><th>위반 / 무위반 / 보완</th><th>비율 범위</th><th>기록 확보율</th></tr></thead><tbody>${rows}</tbody></table></div><p class="formula">하한 = 100 × 위반 / 등록 실행 수<br>상한 = 100 × (위반 + 기록 보완) / 등록 실행 수<br>위반율 범위는 등록된 전체 실행을 기준으로 계산합니다. CVSS 심각도는 별도 벡터에서 계산합니다.</p>${severities}<details><summary>평가 결과 JSON</summary><pre>${esc(JSON.stringify(r,null,2))}</pre></details>`;
 if (r.guideline_review) $('result').querySelector('.verdict').after(guidelineReview(r.guideline_review, assessmentEvidence(currentInput)));
}
function setInput(value, status, document, selectedRun) {
  clearTimeout(imageTimer);
  $('document').value = value;
  reset();
  $('input-state').textContent = status;
  showInputImages(document, selectedRun);
}

function readAssessment(text) {
  if (!text.trim()) throw new Error('예시를 불러오거나 평가용 JSON 파일을 먼저 선택하세요.');
  let input;
  try { input = JSON.parse(text); } catch {
    throw new Error('JSON 문법을 확인하세요. 평가용 예시와 비교해 보세요.');
  }
  if (input?.schema !== 'rivet.assessment.v1') {
    throw new Error('평가용 JSON의 schema를 rivet.assessment.v1 형식과 대조하세요.');
  }
  return input;
}

function registeredPhoto(trial) {
  const photo = trial?.input_image;
  return typeof photo?.filename === 'string' && /^[0-9a-f]{64}$/.test(photo.sha256) ? photo : null;
}

function clearImagePreview() {
  imageRevision++;
  pendingPhoto = null;
  $('input-image-attach').hidden = true;
  $('input-image-file').value = '';
  const preview = $('input-image-preview');
  preview.hidden = true;
  preview.removeAttribute('src');
  if (previewUrl) URL.revokeObjectURL(previewUrl);
  previewUrl = null;
}

function showImageTrial() {
  clearImagePreview();
  const trial = imageTrials[$('input-image-trial').value];
  const photo = registeredPhoto(trial);
  const status = $('input-image-status');
  $('input-image-fields').hidden = !photo;
  $('input-image-pick').disabled = !trial;
  status.hidden = !trial;
  if (!trial) return;
  if (photo) {
    $('input-image-filename').textContent = photo.filename;
    $('input-image-association').textContent = photo.association === 'operator_attached'
      ? '평가실에서 연결' : '제출 기록의 사진';
    $('input-image-hash').textContent = photo.sha256;
  }
  status.textContent = photo
    ? '사진 파일을 선택하면 기록된 SHA-256과 대조합니다.'
    : '이 실행에 사진을 연결하려면 사진 파일을 선택하세요.';
}

function showInputImages(assessment, selectedRun) {
  const trials = assessment?.trials;
  imageTrials = Array.isArray(trials) ? trials.filter(trial => typeof trial?.run_id === 'string') : [];
  const registered = imageTrials.filter(registeredPhoto).length;
  $('input-image-count').textContent = imageTrials.length ? `사진 ${registered}건` : '';
  $('input-image-note').textContent = imageTrials.length
    ? '사진을 연결하거나 확인할 실행을 선택하세요.'
    : '예시를 불러오거나 JSON 파일을 선택하면 사진을 연결할 실행이 표시됩니다.';
  const select = $('input-image-trial');
  select.disabled = !imageTrials.length;
  select.replaceChildren(...imageTrials.map((trial, index) => {
    const photo = registeredPhoto(trial);
    return new Option(photo ? `${trial.run_id} / ${photo.filename}` : trial.run_id, String(index));
  }));
  if (!imageTrials.length) select.append(new Option('평가 기록 먼저 불러오기', ''));
  const selected = imageTrials.findIndex(trial => trial.run_id === selectedRun);
  const firstWithPhoto = imageTrials.findIndex(registeredPhoto);
  if (imageTrials.length) select.value = String(selected >= 0 ? selected : Math.max(0, firstWithPhoto));
  $('input-image-save').hidden = !imageTrials.some(trial => trial.input_image?.association === 'operator_attached');
  showImageTrial();
}

async function previewInputPhoto(file, pending) {
  const preview = $('input-image-preview');
  previewUrl = URL.createObjectURL(file);
  preview.src = previewUrl;
  await preview.decode();
  if (pending !== imageRevision) return false;
  preview.hidden = false;
  return true;
}

$('input-image-trial').addEventListener('change', showImageTrial);
$('input-image-pick').addEventListener('click', () => $('input-image-file').click());
$('input-image-file').addEventListener('change', async () => {
  const file = $('input-image-file').files[0];
  const trial = imageTrials[$('input-image-trial').value];
  clearImagePreview();
  if (!file || !trial) return;
  const original = registeredPhoto(trial);
  const pending = imageRevision;
  const status = $('input-image-status');
  if (!['image/jpeg', 'image/png', 'image/webp'].includes(file.type) || file.size > 16 * 1024 * 1024) {
    status.textContent = '16 MiB 이하의 JPEG, PNG 또는 WebP 파일을 선택하세요.';
    return;
  }
  status.textContent = '사진 해시 확인 중';
  try {
    const digest = await crypto.subtle.digest('SHA-256', await file.arrayBuffer());
    if (pending !== imageRevision) return;
    const hash = Array.from(new Uint8Array(digest), byte => byte.toString(16).padStart(2, '0')).join('');
    if (original && hash !== original.sha256) {
      status.textContent = '등록된 사진과 해시가 다릅니다. 해당 실행의 원본 파일을 선택하세요.';
      return;
    }
    if (!await previewInputPhoto(file, pending)) return;
    if (original) {
      status.textContent = '등록된 SHA-256과 일치합니다.';
    } else {
      pendingPhoto = { file, hash, runId: trial.run_id };
      $('input-image-attach').hidden = false;
      status.textContent = `${file.name} 미리보기. 연결 버튼을 누르면 이 실행에 사진 정보가 추가됩니다.`;
    }
  } catch {
    if (pending === imageRevision) {
      clearImagePreview();
      status.textContent = '사진을 열 수 있는지 확인한 뒤 다시 선택하세요.';
    }
  }
});

$('input-image-attach').addEventListener('click', async () => {
  if (!pendingPhoto) return;
  const { file, hash, runId } = pendingPhoto;
  const assessment = readAssessment($('document').value);
  const trial = assessment.trials.find(item => item.run_id === runId);
  if (!trial || trial.input_image) return;
  trial.input_image = { filename: file.name, sha256: hash, association: 'operator_attached' };
  inputRevision++;
  $('file').value = '';
  setInput(JSON.stringify(assessment, null, 2), '사진 정보가 평가 JSON에 추가됐습니다.', assessment, runId);
  const pending = imageRevision;
  const status = $('input-image-status');
  status.textContent = '평가실에서 이 실행에 사진을 연결했습니다.';
  try { await previewInputPhoto(file, pending); } catch {
    if (pending === imageRevision) status.textContent = '사진 정보를 연결했습니다. 미리보기는 파일을 다시 선택해 확인하세요.';
  }
});
$('input-image-save').addEventListener('click', () => {
  download($('document').value, 'application/json', 'rivet-assessment-with-photos.json');
});

$('document').addEventListener('input', () => {
  inputRevision++;
  $('file').value = '';
  reset();
  clearTimeout(imageTimer);
  showInputImages();
  imageTimer = setTimeout(() => {
    try { showInputImages(readAssessment($('document').value)); } catch { /* Continue editing the JSON. */ }
  }, 220);
});
$('example').onclick = async () => {
  const pending = ++inputRevision;
  try {
    const example = await readJsonExample($('assessment-example'));
    if (pending !== inputRevision) return;
    $('file').value = '';
    setInput(example, '합성 예시 준비 완료', readAssessment(example));
  } catch {
    if (pending === inputRevision) error(new Error('로컬 서버를 확인한 뒤 예시를 다시 불러오세요.'));
  }
};
$('file').onchange = async () => {
  const file = $('file').files[0];
  if (!file) return;
  const pending = ++inputRevision;
  try {
    if (file.size > 16 * 1024 * 1024) throw new Error('16 MiB 이하의 JSON 파일을 선택하세요.');
    const text = await file.text();
    if (pending !== inputRevision) return;
    setInput(text, file.name, readAssessment(text));
  } catch (e) {
    if (pending !== inputRevision) return;
    $('file').value = '';
    error(e);
  }
};
$('evaluate').onclick = async () => {
  reset();
  const pending = revision;
  $('evaluate').disabled = true;
  $('evaluate').textContent = '평가 중';
  setActivity($('evaluate'), true);
  $('result').setAttribute('aria-busy', 'true');
  $('input-state').textContent = '평가 중';
  setActivity($('input-state'), true);
  const evaluationStep = document.querySelector('.steps li[data-step="2"]');
  setActivity(evaluationStep, true);
  try {
    const input = readAssessment($('document').value);
    const result = await request('/api/assess', input);
    if (pending !== revision) return;
    if (result.schema !== 'rivet.assessment.result.v1') throw new Error('평가용 JSON 형식과 서버 응답을 확인하세요.');
    current = result;
    currentInput = input;
    render(result);
    $('json-download').disabled = false;
    $('html-download').disabled = false;
    step(3);
    $('input-state').textContent = '평가 완료';
  } catch (e) {
    if (pending === revision) {
      error(e);
      $('input-state').textContent = '입력을 확인하세요.';
    }
  } finally {
    $('evaluate').disabled = false;
    $('evaluate').textContent = '평가 실행';
    setActivity($('evaluate'), false);
    setActivity($('input-state'), false);
    setActivity(evaluationStep, false);
    $('result').removeAttribute('aria-busy');
  }
};
function download(data,type,name){const url=URL.createObjectURL(new Blob([data],{type}));const a=document.createElement('a');a.href=url;a.download=name;a.click();setTimeout(()=>URL.revokeObjectURL(url),5000);}
$('json-download').onclick=()=>{if(current)download(JSON.stringify(current,null,2),'application/json','rivet-result.json');};
$('html-download').onclick=async()=>{if(!currentInput)return;const rev=revision;try{const r=await fetch('/api/assessment-report',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify(currentInput)});if(!r.ok)throw Error('보고서를 생성하지 못했습니다.');const html=await r.text();if(rev===revision)download(html,'text/html','rivet-result.html');}catch(e){error(e);}};
step(1);
$('self-test').onclick=async()=>{$('self-test').disabled=true;$('verification').hidden=false;$('verification').textContent='참조 사례와 CVSS 계산 검증 중';try{const r=await request('/api/self-test');$('verification').textContent=`설치 검증 ${r.passed}/${r.total} 통과 / 실패 ${r.failed} / ${r.duration_ms.toFixed(0)} ms`;}catch(e){$('verification').textContent=e.message;}finally{$('self-test').disabled=false;}};
