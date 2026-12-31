<div align="center">

<img src="assets/icon.png" width="84" alt="YumeKey Logo" />

# ✨ YumeKey

**가장 직관적이고 UI 수준까지 자유롭게 커스터마이징할 수 있는 Windows 키보드 & 마우스 매크로 엔진**

🌐 [English](README.md) | [正體中文](README.zh-TW.md) | [简体中文](README.zh-CN.md) | **한국어** | [ภาษาไทย](README.th.md)

[![Release](https://img.shields.io/github/v/release/tszchun0915/YumeKey?color=a855f7&style=for-the-badge&logo=github)](https://github.com/tszchun0915/YumeKey/releases/latest)
[![Platform](https://img.shields.io/badge/Windows-10%20%2F%2011-0078D6?style=for-the-badge&logo=windows)](https://github.com/tszchun0915/YumeKey/releases/latest)
[![Built with Rust](https://img.shields.io/badge/Built%20with-Rust-f97316?style=for-the-badge&logo=rust)](#소스에서-빌드)
[![100% AI 제작](https://img.shields.io/badge/100%25%20AI%20제작-✨-ec4899?style=for-the-badge)](#-프로젝트-안내)
[![무설치 포터블](https://img.shields.io/badge/포터블-무설치-10b981?style=for-the-badge)](#빠른-시작)
[![License: MIT](https://img.shields.io/badge/License-MIT-6366f1?style=for-the-badge)](LICENSE)

<br />

<img src="assets/preview.jpg" width="860" alt="YumeKey UI 미리보기" />

</div>

---

## 🌟 왜 YumeKey인가요? 하드웨어 브랜드 종속에서 해방되세요

매크로 기능 때문에 특정 고가 게이밍 브랜드의 키보드나 마우스를 구매하고, 무겁고 계정이 필요한 전용 드라이버 소프트웨어에 묶일 필요가 없습니다.

**YumeKey는 어떤 하드웨어에서도 최상급 매크로 환경을 제공합니다:**

| ✨ 핵심 강점 | 💡 제공 기능 |
| :--- | :--- |
| ⌨️ **모든 키보드 & 마우스 지원** | 사무용 키보드, 커스텀 기계식 키보드, 노트북 키보드, 인체공학 마우스 등 브랜드 제약 없이 자유롭게 사용. |
| 🎨 **UI 수준 깊은 커스터마이징** | 라이트/다크 테마, 커스텀 강조 색상, 모노크롬 모드, 통합 UI 스케일, 창 제목/아이콘 커스텀, 이미지 삽입 메모 탭. |
| 👀 **직관적인 비주얼 워크플로우** | 실시간 키보드·마우스·조이스틱 방향 미리보기 및 타임라인 재생으로 코딩 없이 쉽게 구성. |
| ⚡ **네이티브 Rust & 100% 포터블** | 초경량 단일 실행 파일(`YumeKey.exe`), 로그인·텔레메트리 없음, 모든 설정은 `YumeKey_Date/`에 깔끔하게 보관. |

---

## 🚀 주요 기능

### 🎛️ 비주얼 매크로 에디터 & 실시간 미리보기
- **직관적인 단계 편집**: 다중 선택, `Ctrl+드래그` 박스 선택, 자동 스크롤 드래그 정렬, 실행 취소/다시 실행, 복제 및 완벽한 키보드 조작(`↑`/`↓`, `Shift+↑`/`↓`, `Ctrl+A`, `Ctrl+C`/`Ctrl+V`, `Delete`, 팝업 `Enter`/`Esc`/`Tab`/화살표 이동) 지원.
- **실시간 키보드 · 마우스 · 조이스틱 미리보기**: 단계를 클릭하거나 재생 타임라인(배속 지원)을 움직여 키 상태, 마우스 클릭, 좌표 및 상대 이동의 조이스틱 원형 방향 표시를 즉시 확인.
- **1회 소요 시간 표시**: 에디터 설정에서 **평균 시간** 또는 **최소 ~ 최대** 범위 표시 중 선택 가능.
- **내장 동작 녹화기**: 키 입력, 마우스 클릭, 커서 좌표를 그대로 녹화해 즉시 편집 가능한 매크로로 변환.

### ⚙️ 완벽한 트리거 & 액션 엔진
- **3가지 트리거 모드**: **길게 누르기(Hold)**, **전환(Toggle)**, **1회 실행(Once)** — 단일 키, 조합 키, 마우스 버튼 모두 지원.
- **하드웨어 ScanCode 엔진**: Windows `SendInput` 하드웨어 ScanCode와 1ms 타이머 해상도로 DirectInput 게임과 일반 데스크톱 앱 모두에서 안정적으로 작동.
- **스마트 키 제어권 반환**: 매크로 종료 시 실제 물리 키보드 상태를 확인해 누르고 있던 키가 꼬이지 않고 자연스럽게 이어집니다.
- **다양한 매크로 액션**:
  - 🎮 **게임 키 바인딩**: 동작 이름으로 추상화하여 한 곳에서 키를 바꾸면 모든 매크로에 자동 반영.
  - ⌨️ **직접 키 & 마우스**: 탭/누르기/떼기, 횟수 또는 지속 시간(`ms`) 반복, 마우스 버튼 및 스크롤.
  - 🎯 **좌표 이동 (포그라운드)**: 화면/앱 기준 좌표, 조준선 드래그 선택, **순간이동** 또는 **궤적**(자연스러운 베지어 곡선 이동).
  - 🕹️ **상대 이동 (포그라운드)**: 현재 커서 기준 상하좌우 픽셀 이동(`X`/`Y`), **순간이동** / **궤적** 지원 및 오차 없는 정확한 총 이동량.
  - ⏱️ **대기 시간**: **고정**(`ms`) 또는 **랜덤 범위**(`최소 ~ 최대 ms`).
  - 🔁 **중첩 반복(Loop)**: 횟수 또는 시간(`ms`) 기준 반복.
  - 📂 **열기(Open)**: 앱, 폴더, URL, Windows 도구 실행(관리자 권한 / 창 포커스 옵션).
  - 💬 **텍스트 입력**: Unicode 직접 입력 또는 클립보드 자동 복원 붙여넣기.
  - 📝 **메모 구분선**: 실행에 영향을 주지 않는 시각적 메모 단계.

### 🖱️ 백그라운드 오토클리커
- 실제 마우스 커서를 방해하지 않고 대상 창에 **백그라운드**(`PostMessageW`)로 클릭 전송.
- 다중 좌표 순환 클릭, 조준선 드래그 좌표 지정, 좌/우/중/더블클릭, 고정/랜덤 간격 및 독립 프리셋 관리 지원.

### 📁 스마트 프로필 & 간편 공유
- **유연한 적용 범위**: **단일 앱**, **다중 앱**, **정규식(Regex)** 또는 **전역(Global)**.
- **Auto 자동 전환**: 활성 창을 감지해 일치하는 프로필로 자동 전환.
- **전역 프로필 단축키**: 특정 프로필로 즉시 전환하거나 같은 단축키로 여러 프로필을 순환.
- **시작 기본 프로필**: **마지막 프로필 기억** 또는 지정 프로필로 시작.
- **원클릭 공유 & 복사**: 단일/선택/전체 매크로 내보내기·가져오기(연결된 게임 키 자동 포함) 및 프로필 간 `Ctrl+C`/`Ctrl+V` 복사/붙여넣기.

### 🛡️ 스마트 보호 & 안전 기능
- **입력 일시정지**: Windows IME / 캐럿 입력 상태를 자동 감지해 채팅 중 매크로를 일시정지하거나 입력 전용 프로필로 전환(전역 모드 적용 여부 설정 가능).
- **Alt+Tab 잠금 (기본값 꺼짐)**: 필요할 때만 켜서 실수로 창이 전환되는 것을 방지(전역 모드 적용 여부 설정 가능).
- **긴급 정지 단축키** *(항상 작동)*:
  - `Ctrl + Alt + Shift + X` — 모든 매크로 즉시 중지 및 키 해제.
  - `Ctrl + Alt + Shift + Q` — YumeKey 즉시 강제 종료.

---

## 📦 빠른 시작

1. [**GitHub Releases**](https://github.com/tszchun0915/YumeKey/releases/latest)에서 `YumeKey.exe` (또는 `YumeKey.zip`)를 다운로드하세요.
2. 원하는 폴더에 두고 실행하세요 *(관리자 권한 앱/게임에서는 관리자 권한으로 실행)*.
3. 모든 데이터는 실행 파일 옆의 `YumeKey_Date/` 폴더에 저장됩니다:
   - `settings.json` — 앱 환경설정, 테마 및 언어
   - `profiles/*.json` — 매크로 프로필, 키 설정 및 메모
   - `clickers/*.json` — 백그라운드 오토클리커 프리셋
   - `notes_assets/` — 메모 탭에 삽입된 이미지

---

## 🛠️ 소스에서 빌드

Windows 10/11 및 Rust(`cargo`) 필요:

```bash
git clone https://github.com/tszchun0915/YumeKey.git
cd YumeKey
cargo build --release
```

---

## 🤖 프로젝트 안내

> **참고:** 이 프로그램은 **100% AI 제작** 프로젝트로, 설계·코드 작성·UI 다듬기·문서화까지 모두 AI와의 협업을 통해 만들어졌습니다.

---

## 📄 라이선스

MIT License — [LICENSE](LICENSE) 참고.
