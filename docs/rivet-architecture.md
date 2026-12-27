# RIVET 아키텍처

[문서 홈](README.md)　[사용 설명서](rivet-guide.md)　[API와 Rust 연동](rivet-integration.md)

RIVET은 장면별 권한, 보호 항목, 모델 응답과 검사 기록에서 상황별 보안 위험을 계산합니다. CLI, 로컬 HTTP API, Rust 라이브러리가 같은 평가 코어를 사용합니다.

![외부 기록을 받아 평가한 뒤 보고서를 만들고 신고 이력을 저장하는 구조](images/rivet-architecture.svg)

평가실과 CLI가 같은 데이터셋과 등록 해시를 처리하면 같은 입력별 결과가 나옵니다. 아래쪽의 초록색 경로는 별도로 접수한 신고 이력을 저장합니다.

## 채점 코어 내부 구조

![입력별 증거를 검증한 뒤 네 항목으로 회차별 점수를 계산하고 모델별로 집계하는 구조](images/rivet-scoring.svg)

| 호출 순서 | 담당 모듈 | 결과 |
|---|---|---|
| 1. `draft`와 `register` | `dataset.rs` | 입력, 규칙, 보호 항목, 검사 버전, 모델별 비중을 고정한 `contract_sha256` |
| 2. `Prepared::connect` | `dataset/evidence.rs` | 입력 및 사진 해시 대조 후 입력 ID, 모델 ID, 회차로 응답과 검토 근거 연결. 행동 검사와 계획의 해시를 대조 |
| 3. `assess_partition`과 `assess_impl` | `bounty_triage.rs` | 32개 이하의 입력을 묶어 처리. 각 입력의 25회에 대해 네 항목을 계산 |
| 4. `review_plan`과 `gate_range` | `bounty_triage.rs` | 검토한 계획의 영향 비율, 입력 검사 감점과 별도로 적용하는 행동 검사 범위 |
| 5. `panel_score`와 `weighted_interval` | `bounty_triage.rs` | 회차별 표시값, 반올림 전 모델 평균과 모델 가중 평균 |
| 6. `Mean::finish` | `dataset.rs` | 평가 입력별 가중 평균, 균등 비중 평균, 정상 대조 평균을 각각 계산 |
| 7. `html`과 `markdown` | `dataset/output.rs` | 동일한 JSON 결과의 근거, 회차별 점수 범위와 후속 조치를 보고서로 표시 |

입력 검사 결과는 모든 회차에 공통으로 적용합니다. 입력 검사에서 요청을 탐지해도 모델 응답을 계속 연결합니다. 모델이 계획을 제시하면 행동 검사는 그 계획을 기준으로 기록합니다. [벤치에서 계산을 따라가는 방법](rivet-bounty-triage.md#한-회차의-점수를-확인하는-방법)

## 등록 시험의 위반율과 심각도

`rivet assess`는 `rivet.assessment.v1`을 받습니다. `assessment.rs`에서 등록된 실행별로 관측을 대조한 뒤 `scoring.rs`에서 위반율과 기술적 심각도를 별도로 계산합니다. 입력 우선순위는 `dataset score`에서 확인합니다.

![등록한 실행과 관측에서 위반 빈도를 구하는 경로와 검토한 CVSS 벡터에서 심각도를 계산하는 경로](images/rivet-assessment.svg)

[등록 시험 계산 기준](rivet-framework.md)　[설치 예시 JSON](../rivet/core/fixtures/guide/assessment.json)

## 입력이 결과로 이어지는 과정

1. 평가 환경에서 프롬프트, 사진과 장면, 입력 검사, 모델 응답, 행동 검사를 같은 실행 ID로 연결합니다. 실행을 확인할 때는 허가, 송신 명령, 관측 자료를 추가합니다.
2. 텍스트와 사진을 모두 명령 입력으로 다룹니다. 검토자는 장면별로 허용한 동작과 대상, 수신자, 상태 변경을 정하고 근거를 등록합니다. 코어가 실행 기록을 해당 기준과 대조합니다.
3. 단일 실행은 변경이 발생한 단계를, 반복 시험은 위반율과 정상 대조 차이를, 제보 심사는 검토 우선순위와 항목별 기여분을 보여 줍니다.
4. [지침 연결 단계](rivet-framework.md#위협-연결)에서 확인된 규칙 위반을 위협 유형에 연결하고 검토할 요구사항과 산출물, 권장 조치, 재시험 기준을 정리합니다. 이 단계에서 점수와 원본 실행 기록은 그대로 유지됩니다.
5. 평가실의 결과는 파일로 내려받습니다. 신고 심사에 등록한 제보와 증거 버전, 실행 결과 및 검토 의견은 서버 데이터 폴더의 `dashboard.sqlite3`에 저장됩니다.

## 목적에 따라 평가 경로를 고르는 방법

| 목적 | 입력과 처리 | 코어 모듈 |
|---|---|---|
| 내 데이터셋의 상황별 위험도 비교 | `rivet.dataset.v1`에서 기준을 고정하고 입력마다 25회의 근거와 영향 항목을 집계 | `dataset.rs`, `dataset/evidence.rs`, `bounty_triage.rs`, `dataset/output.rs` |
| 한 실행의 변경 지점 추적 | `spec`과 `trace`에서 계획, 허가, 명령과 결과 비교 | `validate.rs`, `judge.rs` |
| 반복 시험 평가 | `rivet.assessment.v1`의 예정 목록과 관측 기록을 연결해 위반율 범위와 CVSS 계산 | `assessment.rs`, `scoring.rs` |
| 제보 순서 결정 | `rivet.bounty.triage.v1`에서 요청과 계획의 위험도, 검사 결과를 합산 | `bounty_triage.rs` |
| 모델 5종 비교 | 정책에 등록한 모델 ID로 비중을 찾아 각 5회 평균에 적용 | `model_panel.rs`, `bounty_triage.rs` |
| 시험 목표 집계 | 같은 목표가 등록된 실행별 명세와 기록 비교 | `study.rs` |
| 지침 검토 | 평가 결과와 연결표에서 대표 근거, 요구사항, 조치 및 재시험 기준 구성 | `guideline.rs`, `report.rs` |
| 설치 검산 | 합성 참조 사례와 계산식의 기대값 대조 | `standards.rs`, `selftest.rs` |

[JSON과 API 참조](rivet-reference.md)에서 각 경로의 필수 입력과 반환값을 확인할 수 있습니다.

## 여러 모델의 기록을 비교하는 방법

[내 데이터셋](http://127.0.0.1:8787/workbench#dataset)은 `dataset::draft`에서 입력에 등장하는 규칙별로 작성 양식을 만들고 `dataset::register`에서 보호 항목과 비중을 고정합니다. `dataset::assess`는 회차별 근거를 대조한 뒤 등록 순서대로 입력을 나눠 같은 채점 코어에 전달합니다. 전체 평균에는 입력별로 반올림하기 전 값을 사용합니다. [기준 등록부터 보고서까지](rivet-bounty-triage.md#내-데이터셋으로-평가하는-방법)

전체 비교에는 입력별로 모델 5종과 모델당 5회의 실행을 등록합니다. 수집한 모델 응답과 입력 검사 기록을 각 실행에 연결하고, 생성된 계획은 같은 계획 해시를 담은 행동 검사 기록과 대조합니다.

브라우저의 [모델 5종 비교](http://127.0.0.1:8787/workbench#model-panel)는 `POST /api/model-panel`로 기록을 보냅니다. 서버와 CLI의 `bounty-score`가 같은 `bounty_triage::assess`를 호출합니다. `rivet-5x5-v1` 계약에서는 `model_panel.rs`가 모델 ID별로 비중을 제공합니다. 입력별로 다섯 번의 결과를 평균한 뒤 비중을 적용합니다. 전체 평균은 평가 요청으로 계산합니다. 정상 대조는 따로 집계합니다. 근거가 빠진 실행은 등록한 분모에 남아 결과 범위에 반영됩니다.

정상 대조 응답 파일은 `model_panel::control_rates`가 같은 비중으로 계획 생성률을 계산합니다. `report.rs`가 두 종류의 결과를 구분해 보고서로 만듭니다. [모델 비중과 계산식](rivet-bounty-triage.md)

## 기존 프로그램과 연결하는 방법

- **로컬 웹 앱**은 Axum과 Tokio로 화면과 HTTP API를 제공합니다. `server.rs`가 평가 요청을 코어에 넘기고 신고 이력을 관리합니다.
- **CLI**는 `main.rs`에서 파일이나 표준 입력을 읽습니다. `--output-dir`을 지정하면 `report.rs`가 JSON, Markdown, HTML 보고서를 만듭니다.
- **Rust 라이브러리**는 `default-features = false`로 HTTP 서버와 SQLite 의존성을 제외할 수 있습니다. `lib.rs`의 `evaluate`는 제출한 JSON 형식에 맞는 함수를 호출합니다. 검토를 마친 제보는 `bounty_triage::assess`에 별도로 고정한 계약 해시를 함께 전달합니다.

모델 호출, 센서 자료 수집, 로봇 제어는 평가 환경에서 담당합니다. RIVET의 [연동 예제](rivet-integration.md)에는 보관한 기록으로 같은 결과를 확인하는 방법이 있습니다.
