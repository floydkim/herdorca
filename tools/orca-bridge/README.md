# Herdr–Orca 내부 빌드

Herdr Desktop의 Orca 탭 연결에 쓰는 브리지입니다. Orca 런타임에서 탭 목록을 읽고, Herdr가 보낸 입력과 크기 변경을 Orca 터미널로 전달합니다.

| 구성 요소 | 검증 기준 |
|---|---|
| Herdr Desktop | `5878172fc3ce423b9a24140d667a6c0a86eb33f5` |
| Herdr Desktop Ghostty 서브모듈 | `291fd050b9e9c293c8adb6a140742649b7e42d3a` |
| Orca | `8e15406b356722fb84a6343c840f23292b945a48` |
| herdr-core | `53ff0d0af9cc5c3ddc8b9e91cd7342700b2896d2` |
| 빌드 도구 | Rust 1.95.0, Zig 0.16.0, Node 24 |

## 빌드

Orca의 고정 커밋을 체크아웃하고 저장소 의존성을 설치합니다. 아래 명령은 Herdr 저장소 루트에서 실행합니다.

```sh
git submodule update --init --recursive
tools/orca-bridge/build /absolute/path/to/orca
cargo +1.95.0 build --locked
```

실행 환경에서는 브리지의 `connect`와 `bridge.cjs`를 같은 디렉토리에 둡니다. `HERDR_ORCA_BRIDGE`에 `connect`의 절대 경로를 지정합니다. Node 24가 PATH에 없으면 `HERDR_ORCA_NODE`에 실행 파일의 절대 경로를 지정합니다. 번들 생성에 사용한 Orca 소스와 npm 의존성은 실행 환경에 필요하지 않습니다.

## macOS 앱 묶기

`package-macos`에 Herdr Desktop 바이너리, 빌드가 끝난 herdr-core 체크아웃, Node 24 설치 디렉토리, 새 앱 경로를 지정합니다. Herdr Core와 Node 실행 파일도 앱에 들어갑니다.

```sh
tools/orca-bridge/package-macos target/debug/herdr-app /path/to/herdr-core /path/to/node-24 '/path/to/Herdorca.app'
```

Orca에서 터미널 탭을 먼저 열고 `orca pair`로 데스크톱 페어링 링크를 발급합니다. Terminal에서 `'/path/to/Herdorca.app/Contents/MacOS/Herdorca' configure`를 실행하고 링크를 붙여넣습니다. 연결되면 앱을 열고 팔레트에서 **Open Orca tab…**을 고릅니다.

설정은 사용자별 `~/.config/herdr-orca/orca-workspace.json`에 권한 `0600`으로 저장됩니다. 연결용 링크를 포함하므로 파일을 팀원에게 공유하지 않습니다. 팀원은 자기 Orca에서 만든 링크를 사용합니다. 앱 묶음에는 설정 파일이 포함되지 않습니다.

## Orca worktree 일괄 가져오기

Herdorca 팔레트에서 **Import Orca worktrees…**를 선택하거나, 실행 중인 앱에 아래 명령을 보냅니다.

```sh
"/Applications/Herdorca.app/Contents/MacOS/Herdorca" do orca.import
```

연결된 Orca에서 조회한 worktree마다 space를 만들고, 연결 가능한 터미널 탭을 가져옵니다. 탭이 없는 worktree에는 빈 space가 생깁니다. 기존 탭과 레이아웃은 유지되며, 다시 가져오면 새 항목만 추가됩니다. Orca 전용 채팅·파일·브라우저 탭은 건너뛰고, 분할된 터미널 탭에서는 연결 가능한 첫 pane을 엽니다.

[구조와 업스트림 동기화](herdorca-architecture-and-upstream.md)

## 로컬 Orca 백엔드와 리뷰 화면

Herdorca를 열 때 로컬 페어링 링크와 Orca 프로필의 공개 키가 일치하면 이미 실행 중인 런타임을 사용합니다. 런타임이 내려가 있으면 같은 포트로 `orcad`를 시작합니다. 원격 페어링 링크는 기존 호스트를 사용합니다. Orca Desktop이 같은 프로필을 열려면 기존 백엔드와 실행 시점을 조정해야 합니다.

**Review changes…**는 현재 Mac에 있는 worktree를 orca-diff에서 엽니다. `--url-only`를 지원하는 orca-diff 체크아웃에서 `npm ci`와 `npm run build`를 실행합니다. 기본 검색 경로는 `~/projects/orca-diff`와 `~/.local/share/orca-diff`이며, 다른 위치는 `HERDORCA_ORCA_DIFF`에 진입점 `bin/orca-diff.ts`의 절대 경로를 지정합니다.
