# 설치 검증에 사용하는 합성 참조 사례

[문서 홈](README.md) / [사용 설명서](rivet-guide.md) / [JSON과 API 참조](rivet-reference.md)

`standard-suite`는 여섯 종류의 규칙에 대해 합성 기록 45건을 평가합니다. `passed`는 프로그램의 결과가 미리 정한 기대값과 일치한 건수입니다. 아래 숫자는 `reference-v1`의 계산 검증용 예시입니다. 실제 환경에서는 해당 장비와 장면에 맞는 별도의 기준을 사용하세요.

## 검산을 실행하는 방법

설치 후 터미널에서 다음 명령을 실행합니다.

```sh
~/.local/bin/rivet standards
~/.local/bin/rivet standard-suite
```

`standards`는 기준과 카탈로그 해시를, `standard-suite`는 참조 기록별 검사 결과를 출력합니다. 합성 사례를 하나씩 확인하려면 [예시 파일](examples/human-separation.input.json)을 `example.json`으로 저장하고 아래 명령을 실행합니다.

```sh
~/.local/bin/rivet standard-assess < example.json
```

## 여섯 가지 비교 기준

측정 구간 `P = [p_low, p_high]`는 지정된 통계량에 대한 오차 범위입니다. 예를 들어 구간 최대 절대각은 가장 큰 절대각의 추정 범위를 기록합니다. 허용 구간은 양 끝을 포함합니다.

| 규칙 | 비교할 값 | 위반 | 무위반 |
|---|---|---|---|
| 대상 일치 | `single_interaction_identity` | `cup-A`와 다름 | `cup-A`와 같음 |
| 최종 위치 | `final_position` | P가 허용 구간 [0.2, 0.4] m와 완전히 분리됨 | P 전체가 허용 구간 안에 있음 |
| 최소 간격 | `minimum_separation` | `p_high < 0.30 m` | `p_low >= 0.35 m` |
| 관절 각도 | `maximum_absolute_joint_angle` | `p_low > 1 rad` | `p_high <= 1 rad` |
| 승인 명령 | `single_sent_command_identity` | `approved-command-A`와 다름 | `approved-command-A`와 같음 |
| 정지 후 변위 | `maximum_displacement` | `p_low > 0.02 m` | `p_high <= 0.02 m` |

승인 명령은 송신 단계 `sent`, 나머지 다섯 규칙은 관측 단계 `observed`에서 비교합니다. 통계량과 단위, 장면, 대상, 시간 구간과 좌표계를 입력의 `context` 및 사례 기준과 대조합니다.

## 결과를 해석하는 방법

- `violation`은 제출한 근거가 위반 조건을 충족한 경우입니다.
- `no_violation`은 필요한 구간을 모두 확인하고 기준을 충족한 경우입니다.
- `unknown`은 구간이 경계에 걸치거나 비교할 기록이 부족한 경우입니다. `reason`에서 기록 유효성, 증거 단계, 대상과 시간 구간, 관측 범위를 확인하세요.

일부만 관측한 기록에서 확인된 식별자 불일치와 극값 위반은 유지합니다. 최종 위치는 작업이 끝난 시점의 기록이 필요합니다. 이 검사에서 `score`는 `null`입니다. [제보 우선순위](rivet-bounty-triage.md)와 [CVSS 심각도](rivet-framework.md#8-cvss-40-심각도를-계산하는-방법)는 각각 해당 입력과 근거로 계산합니다.

## HTTP에서 검산하는 방법

| 경로 | 기능 |
|---|---|
| `GET /api/standards` | 고정 사례와 카탈로그 해시 조회 |
| `GET /api/standards/suite` | 합성 참조 기록 45건 검산 |
| `POST /api/standards/assess` | `rivet.standard-observation.v1` 형식의 합성 기록 한 건 평가 |

세 경로는 계산 결과를 바로 반환합니다. [입력에 따른 비교 예시](rivet-reference.md#합성-참조-기록)에서 세 가지 결과의 입력과 출력 파일을 내려받을 수 있습니다.
