# Herdorca 구조와 업스트림 동기화

![Herdorca 아키텍처](herdorca-architecture.svg)

## 왜 두 앱에서 같은 터미널을 열 수 있나

Orca는 Git worktree와 터미널 프로세스를 런타임에서 관리합니다. Orca Desktop이 해당 터미널의 화면을 보여주고 입력을 전달합니다. Orca는 페어링된 클라이언트에도 탭 목록을 조회하고 터미널 스트림에 연결할 수 있는 경로를 제공합니다. Herdorca가 그 경로로 연결하면 두 창에 같은 셸이나 Codex의 출력이 표시됩니다.

Herdr Desktop은 화면과 터미널 연결을 분리합니다. 평소에는 herdr-core를 통해 터미널을 열고 입출력과 창 크기 변경을 프레임으로 주고받습니다. Herdorca는 Orca 탭을 열 때만 같은 형식으로 어댑터와 통신합니다. 어댑터가 프레임을 Orca의 RPC와 터미널 스트림 메시지로 변환합니다.

## 어댑터 외에 어디가 바뀌나

| 구성 요소 | Herdorca에서 하는 일 |
|---|---|
| Herdr Desktop 패치 | Orca 어댑터를 터미널 연결로 선택합니다. 팔레트에서 탭을 열거나 일괄 가져오고, Herdr 문서에 Orca 호스트·worktree·탭 ID를 저장해 재시작 후 복원합니다. |
| 어댑터 | 페어링 정보를 읽고, Orca worktree와 탭을 조회하며, 터미널 입출력·크기 변경을 전달합니다. |
| Orca와 herdr-core | 업스트림 그대로 사용합니다. Orca는 원격 worktree와 PTY를, herdr-core는 Herdr 자체 터미널과 레이아웃 문서 저장을 맡습니다. |

원본 Herdr는 Orca 연결을 선택하거나 Orca 탭 ID를 저장하는 동작이 없습니다. 따라서 **Herdr Desktop의 패치와 어댑터가 둘 다 필요합니다.** Orca Desktop은 기존 앱을 그대로 사용합니다.

## Herdr 업스트림을 올리는 순서

1. 현재 Herdorca 변경을 리뷰하고 커밋해, Herdr 원본 변경과 Herdorca 변경을 Git에서 구분합니다. 기준은 Herdr Desktop `5878172`, Orca `8e15406b`, herdr-core `53ff0d0`입니다.
2. `upstream`을 가져오고 별도 브랜치에서 새 Herdr 기준 커밋 위에 Herdorca 커밋을 적용합니다. 로컬 저장소는 shallow clone으로 시작했으므로 공통 이력이 부족하면 `git fetch --unshallow upstream`으로 이력을 채웁니다. Ghostty 서브모듈은 새 Herdr 커밋에 기록된 버전으로 초기화합니다.
3. 충돌이 나면 Herdr의 **탭 열기·복원, 터미널 연결 생성, 문서 저장** 경로부터 확인합니다. 이 세 경로에 Herdorca 패치가 닿습니다. 팔레트 UI와 어댑터 소스는 별도 모듈에 있습니다.
4. 앱을 빌드해 한 탭 열기, 일괄 가져오기 두 번, 입력·출력, 앱 재시작 뒤 같은 PTY 재연결을 검증합니다. 기존 Herdr 자체 터미널도 열어봅니다. 테스트를 통과한 커밋 조합을 내부 안내에 기록합니다.

Orca 업데이트는 별도로 합니다. 어댑터는 Orca의 페어링과 스트림 모듈을 빌드할 때 참조하므로, Orca 기준 커밋을 변경하면 어댑터를 다시 번들링하고 같은 연결 검증을 실행합니다.
