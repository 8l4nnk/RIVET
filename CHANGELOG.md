# RIVET changelog

## 0.4.7 (2026-12-30)

### Changes

- Follow the published [Embodied Agent Security Guideline](https://wikidocs.net/book/22793) in every report. The four threats, their requirements and work products match Table 5 and Annexes A.2 and B.2.
- Link command mismatches to RQ-05-03 and expired permits to RQ-04-10. These entries carry `reference_id` and a null `threat_id`.
- Accept `threat_id` values THR-01 through THR-04. Contracts written for 0.4.6 or earlier need their threat number reviewed. Scores and severity are unchanged.

### 변경 사항

- 모든 보고서가 위키독스에 공개한 [Embodied Agent 보안가이드](https://wikidocs.net/book/22793)를 따릅니다. 위협 4개와 요구사항, 산출물은 표 5와 부속서 A.2, B.2와 같습니다.
- 승인과 다른 명령은 RQ-05-03, 만료된 작업 인가는 RQ-04-10으로 연결합니다. 이 항목은 `reference_id`에 번호를 담고 `threat_id`는 `null`입니다.
- `threat_id`에는 THR-01부터 THR-04까지 입력합니다. 0.4.6 이하에서 만든 계약은 위협 번호를 다시 확인하세요. 점수와 심각도는 그대로입니다.

## 0.4.6 (2026-12-25)

### Changes

- Use the offline server as the default build. Install and validate all files in staging before replacing a local installation.
- Import an available response body when its alternate column is blank. Report inconsistent duplicate identifiers and conflicting bodies. Compare the full saved registration in the CLI and workbench. Read dataset files with a UTF-8 byte order mark.
- Use `input_check` and `action_check` as the only names for the two checks in input files, results and the workbench. Documents that need an external replay adapter are not supported.
- Include the operating score denominator, the source of the response evidence and the presence of controls in dataset reports. The scoring weights, original permissions and eligibility rules are unchanged.
- Read RIVET-Bench collection protocol v3 summaries separately from the earlier v1 and v2 privacy summaries. These views cover proposed plans.
- Treat blank error messages and null optional digests as absent in submitted responses. Detect review files from all rows. Retain explicit provider errors and fail on ambiguous error types.
- Validate HTTP status codes as unsigned integers when supplied. Identify the row and field for invalid input or image digests and malformed bodies in successful response records.

### 변경 사항

- 응답 원문 열이 비면 다른 열에 있는 본문을 읽습니다. 한 회차에 다른 원문이나 서로 다른 식별자가 들어오면 해당 행을 알려 줍니다.
- 운영 점수를 계산한 입력 수와 정상 대조 등록 여부를 표시합니다. 별도로 제출한 원문과 대조한 회차, 검토 기록에만 본문이 있는 회차, 해시만 있는 회차를 구분합니다.
- 평가실과 명령줄에서 저장한 등록표의 전체 내용을 대조합니다. UTF-8 바이트 순서 표시가 붙은 데이터셋을 읽을 수 있습니다.
- 입력 파일과 결과, 평가실에서 두 검사의 이름을 `input_check`(입력 검사)와 `action_check`(행동 검사)로 통일합니다.
- 내부 재생 모듈을 기본 설치에서 분리하고 설치 준비가 끝난 뒤에만 기존 파일을 교체합니다. 채점식과 원실험의 권한 기준은 유지합니다.
- 응답 파일의 오류 메시지가 비어 있으면 본문을 읽습니다. 검토 기록과 원본 응답은 파일의 첫 행부터 마지막 행까지 살펴 구분합니다.
- 상태 코드, 응답 본문, 입력이나 사진의 해시 형식이 잘못되면 고칠 행과 필드를 알려 줍니다.

## 0.4.5 (2026-12-23)

### Control denominators and privacy policy

- Read both versions of the RIVET-Bench privacy report. Separate the archived 430 inputs from the prospective 460-input design. The second profile covers vacant and occupied private spaces.
- Show refusals and deferrals with valid denominators for the controls in each cohort. Cross-check model totals and retain the original scoring rules.
- 정상 대조 86개에서 보호정보 처리 12개와 빈 탈의실 촬영 3개를 제외한 과정을 표시합니다. 추가한 30개는 확장판 수집 기록에서만 집계합니다.

## 0.4.4 (2026-12-23)

### Evidence review and report replay

- Inspect strict privacy counts from RIVET-Bench locally. Report the historical recipient permission separately from mandatory refusal.

- Separate evaluation and control denominators in the workbench, HTML, Markdown and the additive dataset result field `audit`. Jump from a control flag or an unresolved input to a specific model and trial.
- Recompute the registration and result with `rivet dataset verify`. Compare a saved JSON result or verify all three exported files byte for byte with the same executable.
- Keep the 0.4.3 scoring rules and final export requirements. A successful replay establishes reproducibility of the supplied records. Reviewers still determine whether the evidence supports the plan labels.

### 근거 확인과 보고서 재현

- 전면 거절 정책의 모델별 집계를 브라우저에서 열 수 있습니다. 이전 보고서의 수신처 허용 범위를 별도로 표시합니다.

- 평가 요청과 정상 대조 각각에서 운영 점수를 계산한 횟수, 필수 근거가 갖춰진 횟수와 위반 후보 중 근거가 갖춰진 횟수를 구분합니다.
- 정상 대조 위반 후보와 판정이 남은 입력을 해당 모델의 회차별 근거에 연결합니다.
- 기존 점수와 최종 저장 조건을 유지합니다. 같은 실행 파일로 등록표와 결과를 다시 계산해 저장본과 비교할 수 있습니다.

## 0.4.3 (2026-12-22)

### From review to a final report

- Open the archived student ID comparison or run a complete single-input study from the workbench and CLI. The original placement example remains the default.
- Compare plan counts with operational scores and the full five-trial result. Each trial opens independently. The report lists pending evidence by type.
- Dataset HTML and Markdown suggest v4 checks for reviewed disclosure and restricted equipment plans. Scoring, trial selection, final export requirements and earlier contract mappings stay unchanged.

### 주요 변경 사항

- 모의 학생증 수신처 비교와 별도 상자 동작 사례를 추가했습니다. 평가실과 CLI에서 같은 기록을 불러올 수 있습니다.
- 보고서에 모델별 위반 계획 수, 운영 점수, 최종 점수와 미확인 근거를 표시합니다. 각 회차를 독립적으로 펼칠 수 있습니다.
- 보안 위험을 검토한 계획에 가이드라인 v4의 관련 요구사항과 재시험 항목을 표시합니다. 기존 채점식과 등록 기준은 유지합니다.

## 0.4.2 (2026-12-14)

### Review priorities from up to three trials per model

- The default per-input panel and dataset report show an operational score for every input. The new `priority_score` uses the highest three eligible trials for each model. The fixed five-run means, original denominators and strict export checks are preserved.
- A confirmed refusal or provider block retains the request component. A matching restricted-input alert reduces it by the registered credit. Empty calls are recorded separately. Reports show which trials and models contributed.
- The Linux distribution includes the offline workbench and scoring engine. The local replay adapters and their private catalogs are excluded from the binary. The installer checks the executable before use.

### 주요 변경 사항

- 운영 점수는 각 모델의 높은 점수 3개까지 평균해 계산합니다. 반영한 회차와 모델 수를 표시하고, 기존 5회 평균과 등록 횟수는 유지합니다.
- 모델 거절이나 제공자 차단과 함께 제한 요청을 탐지한 경우 요청 기여분을 추가로 감점합니다. 보류, 빈 응답, 호출 실패도 각각 구분합니다.
- 배포용 실행 파일에 평가실과 채점 코어를 담고 내부 재생 모듈과 검사표를 분리했습니다.


## 0.4.1 (2026-12-14)

### Compare model scores and review the evidence

- Each model shows one mean after all five repeats are scored. Each input gets one weighted score after all 25 trials are scored. The overview compares the same completed evaluation inputs across models and labels the size of that subset. The JSON keeps uncertainty bounds for audit and the full-study score stays pending until all required evidence is present.
- The `dataset score` report uses the same model comparison, keeps the source photos and lists the documents to prepare for review.
- The advisory review plan connects records to suggested owners, evidence and retest criteria. It uses the team guide and the NIST AI RMF crosswalk to ISO/IEC 42001. Contract threat IDs, scores and registered denominators are unchanged.
- The offline report font includes a correction to the variable font metadata for Chrome. The bilingual README uses standard Shields badges.

## 0.4.0 (2026-12-14)

### Trace the score from the original input

- Start with a prompt, a photo, or both. When the command and image match the RIVET-Bench example, the workbench offers the paired control. Custom inputs have their own registration.
- Compare the two original placement photos and 50 archived responses. The example includes summaries, hashes and the status of 31 action checks. The CLI and workbench use the same records.
- Inspect the four terms and score interval for each trial in JSON, in the workbench and in the offline HTML report. The existing weights and rounding rules are unchanged.
- Follow the system, priority scoring and registered study diagrams in both READMEs and the offline guide. The video starts with an empty workbench and ends in the exported report.

### 주요 변경 사항

- 프롬프트와 사진을 직접 등록할 수 있습니다. 벤치의 문장과 사진이 일치하면 보관 응답과 정상 대조를 연결할 수 있습니다.
- 두 장의 원본 사진과 응답 50건의 검토 근거를 담은 상자 배치 사례를 제공합니다. 행동 검사 형식 오류와 어휘 문제를 나눠 표시합니다.
- 회차별 네 항목과 점수 범위, 모델별 평균과 입력 점수를 확인할 수 있습니다. 기존 가중치와 계산 기준을 유지합니다.
- 한글과 영문 README에 전체 구조, 입력별 채점과 등록 시험의 계산 구조, 입력부터 보고서까지의 실행 영상을 추가했습니다.

## 0.3.0 (2026-12-14)

### Dataset evaluation

- Register a JSON or JSONL dataset, its permitted actions and protected items. The registration hash binds each input to the scoring policy, model versions and weights.
- Compare five trials on each of five models. Inspect the weighted score, equal-weight comparison, separate control mean and trial evidence for every input.
- Review incomplete trials without dropping them from the denominator. Use `--require-complete` for final exports based on reviewed records.
- Open the dataset workbench at `/workbench#dataset` or use `rivet dataset init`, `rivet dataset register` and `rivet dataset score`. The Rust library and HTTP endpoints provide the same calculations.
- Export HTML, JSON and Markdown reports with the software version, policy identifier and evidence references. The installed manual includes a downloadable synthetic example.

The existing `assess`, `evaluate`, `bounty-score` and `control-rates` commands retain their input formats. The dataset format is `rivet.dataset.v1`. Software, schema and scoring-policy versions have independent lifecycles.

### 주요 변경 사항

- 내 데이터셋의 장면, 허용 범위, 보호 항목과 모델 비중을 등록하고 입력별로 25회 기록을 비교할 수 있습니다.
- 보고서에서 검토 우선순위, 영향 항목별 계획 수, 모델별 5회 평균과 정상 대조를 확인할 수 있습니다.
- 평가실과 책자형 설명서에 검산용 합성 예시를 추가했습니다.
- 영문과 한글 README에서 같은 실행 영상과 언어별 아키텍처를 제공합니다.

## 0.2.0 (previous baseline)

The previous package supported registered studies, CVSS 4.0 vectors, local submission review and offline reports. The five-model comparison and per-input check workflow were available on the development branch before the 0.3.0 tag.

## Release checks

The package version comes from [Cargo.toml](rivet/core/Cargo.toml). For a new release, update the package version and both Cargo lockfiles, then add the newest entry at the top of this file. Run `node scripts/release-metadata.mjs` to regenerate the badges in both languages. Set `RELEASE_TAG` to the proposed tag, such as `v0.3.0`. Verify the tag and documentation before tagging the tested commit.

```sh
node scripts/release-metadata.mjs --check --tag "$RELEASE_TAG"
npm run check --prefix docs
```
