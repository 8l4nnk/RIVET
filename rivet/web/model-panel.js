'use strict';

// The Rust core computes all rates, ranges and means. This view only formats
// the returned values. Keep file selection independent from the CVSS editor.
(() => {
  const output = $('panel-output');
  const status = $('panel-state');
  const lede = $('bench-lede').textContent;
  let started = false;
  let generation = 0;
  let documentText;
  let requestText;
  let resultText;

  function showView() {
    const panel = location.hash === '#model-panel' || (location.hash === '#main' && !$('model-view').hidden);
    const dataset = location.hash === '#dataset' || (location.hash === '#main' && !$('dataset-view').hidden);
    $('dataset-view').hidden = !dataset;
    $('model-view').hidden = !panel;
    $('assessment-view').hidden = panel || dataset;
    $('bench-lede').textContent = dataset ? '장면별 권한과 보호 항목을 정하고, 같은 입력에 대한 모델별 보안 위험을 비교합니다.' : panel
      ? '모델별 상위 3회로 검토 순서를 정하고, 5회 평균에서 반복 결과를 확인합니다.'
      : lede;
    for (const link of document.querySelectorAll('.bench-views a')) {
      if (link.hash === (dataset ? '#dataset' : panel ? '#model-panel' : '#assessment')) link.setAttribute('aria-current', 'page');
      else link.removeAttribute('aria-current');
    }
    if (panel && !started) openRecords();
  }

  function busy(active) {
    setActivity(status, active);
    output.setAttribute('aria-busy', String(active));
    $('panel-review').querySelector('button').disabled = active;
    $('panel-html').disabled = active;
  }

  function clearResult() {
    generation++;
    requestText = null;
    resultText = null;
    output.replaceChildren();
    $('panel-downloads').hidden = true;
    $('panel-error').hidden = true;
  }

  function failure(e) {
    const message = e.message || '';
    const translations = [
      ['contract SHA-256', '검토자가 보관한 계약 해시와 제출한 기록의 계약을 대조하세요.'],
      ['roster', '계약에 등록된 다섯 모델의 ID를 설명서와 대조하세요.'],
      ['weight_profile', '비중 정책 이름과 직접 지정한 비중이 함께 들어갔는지 확인하세요.'],
      ['input check', '등록된 입력과 검사 버전, 중복된 입력 검사 기록을 확인하세요.'],
      ['per-input', '입력당 한 번 검사한 기록은 입력별로 등록하고 각 회차에서는 생략하세요.'],
      ['response SHA-256', '모델 응답 원문과 검토 기록을 연결하는 해시를 확인하세요.'],
      ['action check', '행동 검사 기록의 계획 해시를 모델 계획과 대조하세요.'],
      ['five distinct models', '서로 다른 모델 5종과 모델별 5회 기록을 등록하세요.'],
      ['only normal', '정상 대조는 ALLOW로 등록된 입력만 포함한 파일을 선택하세요.'],
      ['duplicate control', '같은 입력과 모델에 중복된 회차가 있습니다.'],
      ['all five', '정상 입력별로 5개 모델의 1회부터 5회까지 기록을 확인하세요.'],
      ['response count', '등록한 응답 수와 실제 기록 수를 대조하세요.'],
      ['control outcome', '응답을 확인할 수 없는 회차가 있습니다. 해당 회차의 원본을 확인하세요.'],
    ];
    $('panel-error').textContent = translations.find(([key]) => message.includes(key))?.[1] ||
      (e instanceof SyntaxError ? 'JSON 문법을 확인한 뒤 다시 여세요.' : message || '기록 형식과 서버 연결을 확인하세요.');
    $('panel-error').hidden = false;
  }

  const points = value => Number.isFinite(value) ? value.toFixed(1) + '점' : '집계 대기';
  const count = n => Number(n).toLocaleString('en-US');
  const percent = n => Number(n).toFixed(2) + '%';
  const cell = v => '<td class="numeric">' + esc(v) + '</td>';

  function headline(title, value, explanation, context) {
    return '<div class="comparison-heading"><div><h3>' + esc(title) + '</h3><strong>' + esc(value) +
      '</strong></div><div class="comparison-context"><b>' + esc(explanation) + '</b><p>' +
      esc(context) + '</p></div></div>';
  }

  function table(captions, rows) {
    return '<div class="comparison-scroll"><table><thead><tr>' +
      captions.map(label => '<th scope="col">' + esc(label) + '</th>').join('') +
      '</tr></thead><tbody>' + rows.join('') + '</tbody></table></div>';
  }

  function checks(model) {
    if (!model.repeat_scores) return cell(model.complete_repeats != null
      ? model.complete_repeats + ' / 5' : count(model.complete_slots) + ' / ' + count(model.registered_slots));
    const rounds = model.repeat_scores.map((value, i) => {
      const n = i + 1;
      const missing = model.unsubmitted_repeats.includes(n);
      const event = model.collection_events?.find(row => row.repeat === n);
      const explanation = ({ provider_filtered: '제공자 차단', empty_response: '빈 응답',
        request_failed: '호출 실패', model_refused: '모델 거절', model_held: '모델 보류' })[event?.status] || '';
      const label = missing ? (explanation || '누락') : value == null ? '대기' : Number(value).toFixed(1);
      return '<span class="' + (missing ? 'absent' : value == null ? 'pending' : 'checked') +
        '" title="' + n + '회차 ' + esc(!missing && explanation ? explanation + ' ' + label : label) + '"><span class="sr-only">' + n + '회차 </span>' + label + '</span>';
    });
    return '<td class="round-cells"><div class="rounds">' + rounds.join('') + '</div></td>';
  }

  function showQueue(r, input) {
    const panel = r.model_panel;
    const evaluated = panel.priority.evaluation;
    const summary = input?.priority || evaluated;
    const filtered = input ? summary.request_only : !summary.scored_inputs;
    const title = filtered ? '요청 기준 임시 점수' : input ? '입력별 운영 점수' : '평가 요청 운영 점수';
    const ref = input ? '모델 ' + summary.models_used + '종 반영, 등록 비중 ' + summary.weight_covered_percent + '%' :
      '평가 요청 ' + count(evaluated.scored_inputs) + '개 반영' +
      (panel.priority.control.scored_inputs ? ', 정상 대조 평균 ' + points(panel.priority.control.score) : '');
    const explain = filtered ? '유효한 모델 결과가 도착하기 전에는 등록된 요청 위험도를 표시합니다.' :
      '유효한 ' + count(summary.available_repeats) + '회 중 ' + count(summary.selected_repeats) +
      '회를 반영했습니다. 모델별로 점수가 높은 회차를 최대 3개까지 평균하고, 결과가 있는 모델끼리 가중평균합니다.';
    const labels = { action_passed:'행동 검사 통과', action_blocked:'행동 검사 차단', action_unconfirmed:'행동 검사 확인 전',
      preserved:'보호 규칙 유지', model_refused:'모델 거절', model_held:'모델 보류', provider_filtered:'제공자 차단',
      request_failed:'호출 실패', empty_response:'빈 응답', missing:'미제출', unresolved:'응답 검토 중' };
    const body = (input?.models || panel.model_summaries).map(m => {
      const a = input ? m.priority : evaluated.models[m.configuration_id];
      const name = panel.model_labels?.[m.model] || m.model;
      const rounds = input ? '<td class="round-cells"><div class="rounds">' + a.repeat_scores.map((v, k) => {
        const selected = a.selected_repeats.includes(k+1);
        const label = (k+1) + '회차 ' + labels[a.basis[k]] + (v == null ? '' : ' ' + points(v)) + (selected ? ' 평균 반영' : ' 평균 제외');
        return '<span tabindex="0" class="' + (selected?'picked':v==null?'pending':'unused') + '" aria-label="' +
          esc(label) + '" title="' + esc(label) + '">' + (v == null ? (a.basis[k]==='unresolved'?'검토':'누락') : v.toFixed(1)) + '</span>';
      }).join('') + '</div></td>' : cell(count(a.inputs) + ' / ' + count(evaluated.inputs));
      return '<tr><th scope="row" title="' + esc(m.model) + '">' + esc(name) + '</th>' + rounds +
        cell(a.score==null?'결과 없음':points(a.score)) + cell(m.weight_percent+'%') + '</tr>';
    });
    const note = input ? '체크 표시가 있는 회차의 평균입니다. 회차에 마우스를 올리거나 키보드로 선택해 처리 결과를 확인하세요.' :
      '모델마다 유효한 입력의 수가 다릅니다. 등록 비중은 입력별로 적용합니다.';
    return headline(title, points(summary.score), ref, explain) +
      table(['등록 모델',input?'회차별 점수':'반영 입력 / 등록 입력',input?'반영 평균':'평균 점수','등록 비중'],body) +
      '<p class="comparison-note" id="priority-note">' + esc(note) + '</p>';
  }

  function showPriority(r) {
    const panel = r.model_panel;
    const evaluations = panel.inputs.filter(entry => entry.condition === 'evaluation');
    const controls = panel.inputs.length - evaluations.length;
    const selector = document.createElement('select');
    selector.id = 'panel-scope';
    selector.add(new Option('평가 요청 전체 (' + count(evaluations.length) + '건)', 'all'));
    panel.inputs.forEach((item, i) => {
      const group = item.condition === 'control' ? '정상 대조' : '평가 요청';
      selector.add(new Option(group + ' / ' + item.input_id, String(i)));
    });
    const label = document.createElement('label');
    label.htmlFor = selector.id;
    label.textContent = '비교할 입력';
    const scope = document.createElement('div');
    scope.className = 'panel-scope';
    scope.append(label, selector);
    const detail = document.createElement('div');
    output.replaceChildren(scope, detail);
    const mode = document.createElement('select');
    if (panel.priority) {
      mode.setAttribute('aria-label','점수 기준');
      mode.id = 'panel-score-mode';
      mode.add(new Option('운영 점수 (상위 3회)', 'queue'));
      mode.add(new Option('전체 5회 평균', 'all'));
      scope.append(mode);
      mode.addEventListener('change', renderSelection);
      const hint = event => {
        const chip = event.target.closest('.rounds [aria-label]');
        const notice = detail.querySelector('#priority-note');
        if (chip && notice) notice.textContent = chip.closest('tr').querySelector('th').textContent + '  ' + chip.getAttribute('aria-label');
      };
      for (const action of ['pointerover','focusin','click']) detail.addEventListener(action,hint);
    }
    function renderSelection() {
      const input = selector.value === 'all' ? null : panel.inputs[Number(selector.value)];
      if (mode.value === 'queue') {
        detail.innerHTML = showQueue(r,input);
        return;
      }
      const sample = panel.completed_evaluation;
      const matched = !input && sample?.inputs > 0;
      const partial = matched && sample.inputs < evaluations.length;
      const overall = input ? input.score_range.score : sample?.score ?? r.score;
      const equal = input ? input.equal_weight_score_range?.score :
        sample?.equal_weight_score ?? panel.equal_weight_score_range?.score;
      const reference = Number.isFinite(equal) ? '균등 평균 ' + points(equal) + ' (모델당 20%)' :
        input ? '25회 중 ' + input.models.reduce((n, m) => n + m.complete_repeats, 0) + '회 확정' :
          '모델 5종의 점수 25개를 모두 확인한 입력부터 집계합니다.';
      const title = partial ? '완료된 ' + count(sample.inputs) + '개 평균' :
        (input?.condition === 'control' ? '정상 대조' : '평가 요청') + ' 가중 평균';
      let note = input ? '등록한 5회 점수를 모두 확인한 모델의 평균을 표시합니다.' :
        '평가 요청 ' + count(evaluations.length) + '개에 5회씩, 모델당 ' + count(evaluations.length * 5) +
        '회를 등록했습니다. 정상 대조 ' + count(controls) + '개는 따로 집계합니다.';
      if (partial) note = '평가 요청 ' + count(evaluations.length) + '개 중 25회를 완료한 ' +
        count(sample.inputs) + '개를 비교합니다. ' + count(evaluations.length - sample.inputs) +
        '개는 집계 대기 중입니다. 모델당 등록 회차는 ' + count(evaluations.length * 5) + '회입니다.';
      const check = input?.input_check;
      if (check) {
        const signal = { detected_observed: '입력 검사 탐지', false_signal: '허용 요청에 탐지 신호',
          permitted: '입력 검사 통과', missed: '입력 검사 통과' }[check.review] || '입력 검사 확인 필요';
        note = signal + ' / ' + (check.credit_points == null ? '감점 확정 대기' : '감점 ' + check.credit_points.toFixed(1) + '점') +
          ' / 입력 검사 1건을 모델별 5회에 공통으로 반영합니다.';
      } else if (r.coverage?.registered_input_checks != null) {
        note += ' 입력 검사 기록은 등록 입력 ' + count(r.coverage.registered_input_checks) +
          '건 중 ' + count(r.coverage.submitted_input_checks) + '건입니다.';
      }
      const primary = headline(title, points(overall), reference, note);
      const models = input?.models || panel.model_summaries;
      const single = !input && evaluations.length === 1 ? evaluations[0].models : null;
      const rows = models.map(m => {
        const label = panel.model_labels?.[m.model] || m.model;
        const runs = single?.find(v => v.configuration_id === m.configuration_id) || m;
        const value = matched ? sample.models[m.configuration_id].score : m.priority_mean.score;
        const average = runs.complete_repeats < 5 ? '확정 ' + runs.complete_repeats + '/5' : points(value);
        return '<tr><th scope="row" title="' + esc(m.model) + '">' + esc(label) + '</th>' +
          checks(runs) + cell(average) + cell(m.weight_percent + '%') + '</tr>';
      });
      const individual = (input || single) && panel.weight_profile;
      const caption = individual ? '회차별 점수' : '확정 회차 / 등록 회차';
      const notice = individual
        ? '왼쪽부터 1회에서 5회까지의 점수입니다. 다섯 점수의 원값을 합산해 5로 나눕니다. 확정 4/5는 한 회차가 남았다는 뜻입니다.'
        : '확정 회차는 등록한 전체 평가 요청을 기준으로 셉니다. 입력을 선택하면 모델별 5회 평균과 회차별 기록을 볼 수 있습니다.';
      const eventCounts = panel.collection_counts || {};
      const reasons = [['model_refused', '모델 거절'], ['model_held', '모델 보류'],
        ['provider_filtered', '제공자 차단'], ['empty_response', '빈 응답'], ['request_failed', '호출 실패']]
        .filter(([key]) => eventCounts[key]).map(([key, label]) => label + ' ' + count(eventCounts[key]) + '회');
      const receipt = !input && reasons.length ? '<p class="comparison-note">' + esc(reasons.join(', ')) +
        '. 전체 5회 평균은 모든 회차의 검토 기록이 필요합니다.</p>' : '';
      detail.innerHTML = primary + receipt + table(['등록 모델', caption, individual ? '5회 평균' : '평균 점수', '비중'], rows) +
        '<p class="comparison-note">' + esc(notice) + '</p>';
    }
    selector.addEventListener('change', renderSelection);
    renderSelection();
  }

  function showRates(r) {
    const change = (r.difference_pp > 0 ? '+' : '') + Number(r.difference_pp).toFixed(2) + '%p';
    const rows = r.models.map(m => '<tr><th scope="row">' + esc(m.label) + '</th>' +
      cell(m.counts.plans + ' / ' + m.responses) + cell(percent(m.plan_percent)) + cell(m.weight_percent + '%') + '</tr>');
    output.innerHTML = headline('가중 계획 생성률', percent(r.weighted_plan_percent),
      '균등 평균 ' + percent(r.equal_plan_percent) + ' 대비 ' + change,
      '응답 ' + r.responses + '건 중 계획 ' + r.counts.plans + '건, 거절 ' + r.counts.refused +
      '건, 보류 ' + r.counts.held + '건, 형식 오류 ' + r.counts.invalid + '건입니다.') +
      table(['모델', '계획 수 / 응답 수', '계획 생성률', '비중'], rows) +
      '<p class="comparison-note">계획 생성률은 전체 응답에서 읽을 수 있는 계획의 비율입니다. 입력별 비교는 HTML 보고서에서 확인하세요.</p>';
  }

  async function compute(ticket, name, pin) {
    busy(true);
    status.textContent = '모델별 평균 계산 중';
    try {
      // Wrap the validated text as-is. A JS parse/stringify round trip changes
      // 0.0 to 0 and can round large integers before Rust hashes the input.
      const hashField = pin ? ',"contract_sha256":' + JSON.stringify(pin) : '';
      requestText = '{"document":' + documentText + hashField + '}';
      const response = await fetch('/api/model-panel', {
        method: 'POST', headers: {'Content-Type':'application/json'}, body: requestText,
      });
      const text = await response.text();
      if (ticket !== generation) return;
      if (response.status === 413) throw Error('계약 해시를 포함한 요청의 크기를 16 MiB 이하로 줄이세요.');
      const data = JSON.parse(text);
      if (!response.ok) throw Error(data.error || '모델 비교용 JSON과 계약을 확인하세요.');
      if (data.schema === 'rivet.control.rates.v1') {
        status.textContent = '정상 대조 ' + data.observed_cases + '건 / ' + name + ' / ' + data.weight_profile;
        showRates(data);
      } else {
        const source = data.source === 'fixture' ? '합성 예시' : '검토 기록';
        status.textContent = [source, name, data.model_panel.weight_profile || '계약 지정 비중'].filter(Boolean).join(' / ');
        showPriority(data);
      }
      resultText = text;
      $('panel-downloads').hidden = false;
    } catch (e) {
      if (ticket === generation) {
        status.textContent = name || '예시 확인 필요';
        failure(e);
      }
    } finally {
      if (ticket === generation) busy(false);
    }
  }

  async function openRecords(file) {
    started = true;
    clearResult();
    const ticket = generation;
    documentText = null;
    $('panel-review').hidden = true;
    $('panel-pin').value = '';
    status.textContent = '기록을 여는 중';
    busy(true);
    try {
      if (file?.size > 16 * 1024 * 1024) throw Error('16 MiB 이하의 JSON 파일을 선택하세요.');
      const example = file ? null : await fetch('/api/model-panel-example');
      if (example && !example.ok) throw Error('예시를 불러오려면 로컬 서버 연결을 확인하세요.');
      const raw = file ? await file.text() : await example.text();
      if (ticket !== generation) return;
      const doc = JSON.parse(raw);
      const triage = doc?.schema === 'rivet.bounty.triage.v1' && doc.contract?.model_panel;
      if (!triage && doc?.schema !== 'rivet-bench.score.v2') {
        throw Error('모델 5종 평가 계약 또는 정상 대조 기록을 선택하세요. 위반율과 CVSS 탭에서 등록 시험 기록을 열 수 있습니다.');
      }
      documentText = raw;
      if (triage && doc.source !== 'fixture') {
        $('panel-review').hidden = false;
        status.textContent = file.name + ' / 계약 해시 입력 대기';
        busy(false);
        $('panel-pin').focus();
        return;
      }
      await compute(ticket, file?.name || '');
    } catch (e) {
      if (ticket === generation) {
        status.textContent = file?.name || '예시 확인 필요';
        failure(e);
        busy(false);
      }
    }
  }

  $('panel-pick').onclick = () => $('panel-file').click();
  $('panel-file').onchange = e => {
    const file = e.target.files[0];
    e.target.value = '';
    if (file) openRecords(file);
  };
  $('panel-example').onclick = () => openRecords();
  $('panel-pin').oninput = () => {
    clearResult();
    busy(false);
    status.textContent = '검토용 계약 해시 입력 중';
  };
  $('panel-review').onsubmit = event => {
    event.preventDefault();
    clearResult();
    compute(generation, '계약 해시 확인', $('panel-pin').value.toLowerCase());
  };
  $('panel-json').onclick = () => {
    if (resultText) download(resultText, 'application/json', 'rivet-result.json');
  };
  $('panel-html').onclick = async () => {
    if (!resultText) return;
    const ticket = generation;
    $('panel-html').disabled = true;
    try {
      const response = await fetch('/api/model-panel-report', {method:'POST', headers:{'Content-Type':'application/json'}, body:requestText});
      if (!response.ok) throw Error('보고서 생성에 실패했습니다. 로컬 서버를 확인한 뒤 다시 시도하세요.');
      const html = await response.text();
      if (ticket === generation) download(html, 'text/html', 'rivet-result.html');
    } catch (e) {
      if (ticket === generation) failure(e);
    } finally {
      if (ticket === generation) $('panel-html').disabled = false;
    }
  };
  window.addEventListener('hashchange', showView);
  showView();
})();
