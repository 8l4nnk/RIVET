# API와 Rust로 연결하는 방법

[문서 홈](README.md) / [입력과 반환값](rivet-reference.md) / [제보 점수 계산](rivet-bounty-triage.md)

로컬 서버를 쓰는 프로그램은 HTTP로 JSON을 보내고, Rust 프로그램은 평가 함수를 직접 호출할 수 있습니다. CLI는 파일이나 표준 입력으로 같은 평가 코어를 사용합니다.

## 데이터셋을 등록하고 입력별 점수를 받는 방법

로컬 서버를 실행하고 브라우저에서 [내 데이터셋](http://127.0.0.1:8787/workbench#dataset)을 엽니다. 개발자 도구의 콘솔에서 아래 예제를 실행하면 보관한 상자 배치 기록에서 평가 요청과 정상 대조를 한 건씩 읽습니다. 서버에는 수집한 기록을 전달합니다.

```js
const data = await fetch('/api/dataset/example').then(r => r.json());
async function sendDataset(method, document, contract_sha256) {
  const response = await fetch('/api/dataset/' + method, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ document, contract_sha256 })
  });
  if (!response.ok) throw Error((await response.json()).error);
  return method === 'report' ? response.text() : response.json();
}
const { schema, policy, inputs } = data;
const registration = await sendDataset('register', { schema, policy, inputs });
const result = await sendDataset('score', data, registration.contract_sha256);
console.table(result.inputs.map(row => ({
  input: row.input_id, priority: row.priority.score, final: row.score_range.score, trials: row.verified
})));
```

운영 점수는 평가 요청 2.7점, 정상 대조 0.0점입니다. 행동 검사 근거가 필요한 31회가 남아 두 입력의 최종 점수는 모두 `null`입니다. 보고서가 필요하면 같은 입력으로 `sendDataset('report', data, registration.contract_sha256)`을 호출합니다. 검토 환경에서는 등록할 때 반환받은 해시를 보관하고 이후 도착한 기록을 연결할 때 다시 사용합니다.

Rust 프로그램은 `rivet_core::dataset`을 사용합니다. 아래 예시는 수집과 검토를 마친 데이터셋의 등록 해시를 따로 전달받습니다.

```rust
use rivet_core::dataset;
use serde_json::Value;

fn dataset_report(document: &Value, registration: &Value) -> Result<String, String> {
    let pin = registration["contract_sha256"].as_str().ok_or("missing registration")?;
    let result = dataset::assess(document, pin)?;
    Ok(dataset::html(&result))
}
```

입력, 모델, 회차별로 필요한 필드와 보완할 항목은 [데이터셋 입력과 반환값](rivet-reference.md#데이터셋-입력과-반환값)에서 확인하세요.

## HTTP로 첫 보고서를 만드는 방법

[설치 안내](rivet-guide.md)를 따라 `~/.local/bin/rivet serve --port 8787`을 실행하세요. 아래 명령은 같은 컴퓨터의 새 터미널에서 빈 작업 폴더를 열고 실행합니다. `curl`의 `--fail-with-body` 옵션을 사용합니다.

```sh
curl --fail-with-body --silent --show-error \
  http://127.0.0.1:8787/api/assessment-example -o assessment.json

curl --fail-with-body --silent --show-error \
  -H 'Content-Type: application/json' --data-binary @assessment.json \
  http://127.0.0.1:8787/api/assess -o result.json

curl --fail-with-body --silent --show-error \
  -H 'Content-Type: application/json' --data-binary @assessment.json \
  http://127.0.0.1:8787/api/assessment-report -o result.html
```

`result.html`을 브라우저에서 엽니다. 합성 예시의 관측 위반율은 30%에서 40%, 기록 확보율은 90%, 심각도는 CVSS-B 5.3점입니다. JSON 평가와 HTML 보고서 생성 모두 **같은 입력 파일 `assessment.json`**을 사용합니다. 결과 파일 `result.json`은 후속 분석에 사용합니다.

### JavaScript에서 평가하는 방법

아래 내용을 `assess.mjs`로 저장하고 `node assess.mjs`를 실행하세요. Node.js 24의 내장 `fetch`를 사용합니다.

```js
const base = 'http://127.0.0.1:8787/api';
async function request(path, body) {
  const options = body === undefined ? {} : {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(body),
  };
  const response = await fetch(base + path, options);
  const data = await response.json();
  if (!response.ok) throw new Error(data.error ?? String(response.status));
  return data;
}
const input = await request('/assessment-example');
const result = await request('/assess', input);
const observed = result.rates.find(
  row => row.stage === 'observed' && row.condition === 'evaluation'
);
console.log(observed.rates, result.score);
```

HTTP 200은 처리 완료를 뜻합니다. 위반 여부와 누락 기록은 결과 본문에서 확인합니다. 계산 경로는 결과를 즉시 반환하며, 별도로 등록한 신고는 로컬 데이터베이스에 저장됩니다.

## 신고와 검토 이력을 보관하는 방법

저장소 루트에서 `jq`와 `curl`로 [목적지 변경 예시](../rivet/core/fixtures/execution-mismatch.json)를 등록합니다. 예시를 별도로 보관하려면 서버를 시작할 때 `--data-dir`로 새 폴더를 지정하세요.

```sh
api=http://127.0.0.1:8787/api
jq '{title:"목적지 변경 예시",description:"합성 기록으로 연동 확인",document:.}' \
  rivet/core/fixtures/execution-mismatch.json > rivet-request.json
curl --fail-with-body --silent --show-error -H 'Content-Type: application/json' \
      --data-binary @rivet-request.json "$api/submissions" -o rivet-submission.json
id=$(jq -er '.id' rivet-submission.json)
printf '%s\n' "$id"
```

등록 ID를 확인한 뒤 같은 터미널에서 평가를 실행합니다. 저장 경로는 실행 이력을 만들면 HTTP 201을 반환합니다. 실행 상태가 `invalid`이거나 `error`인 경우 [상태 코드](rivet-reference.md#http-경로)를 확인하세요.

```sh
curl --fail-with-body --silent --show-error -X POST "$api/submissions/$id/runs" -o rivet-run.json
jq '{id,status}' rivet-run.json
run_id=$(jq -er '.id' rivet-run.json)
curl --fail-with-body --silent --show-error "$api/runs/$run_id/export.md"
```

`GET /api/runs/{id}/export.json`은 원본 입력과 실행 결과, 운영자 의견을 포함합니다. 공유 전에 입력에 포함된 개인 정보와 증거 참조를 확인하세요.

- `POST /api/runs/{id}/reviews`에는 `decision`과 `note`를 보냅니다. 검토 의견은 `confirmed`, `dismissed`, `needs_evidence` 중 하나입니다.
- `PUT /api/submissions/{id}`에는 등록 본문과 현재 `revision`을 함께 보냅니다. 증거를 보완한 뒤 다시 실행하면 새 버전의 결과가 생성됩니다.

## Rust 프로젝트에 연결하는 방법

아래 예시는 RIVET과 새 프로젝트를 같은 상위 폴더에 둔 경우입니다. 호출할 프로젝트의 `Cargo.toml`에 경로 의존성을 추가합니다.

```toml
[dependencies]
rivet-core = { path = "../RIVET/rivet/core", default-features = false }
serde_json = "1"
```

`default-features = false`를 지정하면 HTTP 서버, SQLite, CLI 의존성을 제외한 라이브러리를 사용합니다.

```rust
use serde_json::Value;

fn inspect(document: &str) -> Result<Value, String> {
    let input: Value = serde_json::from_str(document).map_err(|e| e.to_string())?;
    rivet_core::evaluate(&input)
}
```

`Ok`는 결과가 생성됐다는 뜻입니다. 전체 실행 기록은 `status`, `findings`, `unknowns`를, 반복 시험은 `rates`와 `score_status`를 확인합니다. 저장소 루트에서 `examples/rust-consumer`의 예제를 실행해 허가 이후 목적지 변경이 표시되는지 확인할 수 있습니다.

```sh
cargo run --locked --manifest-path examples/rust-consumer/Cargo.toml
```

| 함수 | 사용할 입력 |
|---|---|
| `evaluate(&Value)` | 전체 실행 기록, 구성 요소 증거, 등록 시험 평가, 합성 제보 우선순위 예시 |
| `assessment::assess(&Value)` | `rivet.assessment.v1` 등록 시험 |
| `bounty_triage::assess(&Value, Option<&str>)` | `rivet.bounty.triage.v1` 제보. 검토 기록은 `Some(승인한 계약 해시)`와 함께 전달 |
| `model_panel::control_rates(&Value)` | 정상 대조만 담은 `rivet-bench.score.v2` 기록의 가중 및 균등 계획 생성률 |
| `aggregate(&Value)` | 사전에 정한 시험 목록과 실행 기록 |
| `standards::assess(&Value)` | `rivet.standard-observation.v1` 합성 참조 기록 |

검토가 끝난 제보는 [계약 해시를 지정하는 CLI](rivet-bounty-triage.md#검토한-기록으로-점수를-계산하는-방법) 또는 `bounty_triage::assess`로 계산합니다. 모델 비교 계약은 `POST /api/model-panel`에서도 같은 Rust 함수를 호출합니다. 기록은 `document`에 넣고 검토자의 계약 해시는 `contract_sha256`으로 따로 전달합니다. 입력 `schema`와 모델 비중 정책, 도구 버전을 함께 보관하세요.

## 외부 실행 기록을 준비하는 방법

평가 환경에서 입력과 사진, 모델 계획, 입력 검사 및 행동 검사 결과에 동일한 실행 ID를 연결합니다. 승인한 명령과 전달한 명령, 피드백은 각각의 시각과 근거를 기록합니다. 센서 자료를 규칙이 요구하는 통계량으로 변환하고 원본 출처를 확인한 뒤 [입력 형식](rivet-reference.md)에 맞춰 제출하세요. RIVET은 보관한 기록을 비교하고, 로봇의 실행 허가와 제어는 운영 환경이 담당합니다.
