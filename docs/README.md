# RIVET 문서

[설치본과 같은 설명서](../rivet/web/guide.html)

RIVET으로 로봇 명령의 상황별 보안 위험을 평가합니다. 같은 요청이라도 작업 환경, 보호할 정보, 허용된 수신자에 따라 달라지는 검토 우선순위를 확인할 수 있습니다.

| 하려는 일 | 시작할 문서 |
|---|---|
| 처음 설치하고 예시 보고서 저장하기 | [사용 설명서](rivet-guide.md) |
| 개인정보 공개 계획을 제안한 모델과 수신처 확인하기 | [모의 학생증 비교](rivet-bounty-triage.md#개인정보를-받을-권한을-확인하는-방법) |
| 검토한 기록으로 최종 보고서 저장하기 | [최종 저장 절차](rivet-bounty-triage.md#최종-보고서를-저장하는-방법) |
| 내 데이터셋을 열어 모델별 5회 평균 비교하기 | [실행 예시](rivet-guide.md#상황별-위험도를-비교하는-방법) / [입력 양식](rivet-reference.md#데이터셋-입력과-반환값) |
| 평가 JSON을 작성하고 사진 대조하기 | [평가실과 입력 사진](rivet-guide.md#입력-사진을-연결하는-방법) |
| 허가한 내용과 실제 명령 비교하기 | [신고 심사](rivet-guide.md#신고를-검토하는-방법) |
| 위협별 요구사항과 후속 조치 확인하기 | [가이드라인 연결 기준](rivet-framework.md#위협-연결) |
| 제보 점수와 모델별 평균 계산하기 | [설치 예시 실행](rivet-guide.md#제보-우선순위를-계산하는-방법) / [우선순위 계산식](rivet-bounty-triage.md) |
| 위반율과 CVSS 심각도 해석하기 | [계산식과 예시](rivet-framework.md) |
| 로컬 서버와 기존 프로그램 연결하기 | [HTTP API와 Rust](rivet-integration.md) |
| 필드와 오류 코드 확인하기 | [JSON과 API 참조](rivet-reference.md) |
| 회차별 계산과 모델별 평균 추적하기 | [채점 코어 내부 구조](rivet-architecture.md#채점-코어-내부-구조) |
| 입력부터 보고서까지의 흐름 파악하기 | [아키텍처](rivet-architecture.md) |
| 설치 검증에 쓰는 기준 확인하기 | [합성 참조 사례](rivet-standard-cases.md) |

## RIVET-Bench 결과를 확인하는 방법

[수집 규약 v3와 결과 해석](rivet-bench-v3.md)에서 460개 등록 사례, 모델 목록, 계획 목표와 개별 근거를 확인하는 절차를 설명합니다. 기존 430개 원실험 및 새 수집 규약의 결과를 구분해 읽습니다.

## 책자형 설명서를 여는 방법

평가실에서 작업할 때는 [설치본의 사용 설명서](http://127.0.0.1:8787/guide.html)를 엽니다. 왼쪽 목차에서 장을 고르거나 검색창에 `사진`, `계약 해시`처럼 필요한 내용을 입력하세요. 설치 후에는 `~/.local/share/rivet/manual.html`을 브라우저로 열어 같은 내용을 읽을 수 있습니다.

## 문서 재생성

Node.js 24 이상에서 다음 명령으로 예제와 오프라인 설명서를 검증합니다.

~~~sh
npm ci --prefix docs --ignore-scripts
npm run check --prefix docs
~~~
