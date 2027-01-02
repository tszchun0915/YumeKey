<div align="center">

<img src="assets/icon.png" width="88" alt="YumeKey Logo" />

# ✨ YumeKey

**하드웨어 브랜드 제약 없는 초간편 Windows 시각적 키보드·마우스 매크로 엔진**

🌐 [English](README.md) | [正體中文](README.zh-TW.md) | [简体中文](README.zh-CN.md) | **한국어** | [ภาษาไทย](README.th.md)

[![Release](https://img.shields.io/github/v/release/tszchun0915/YumeKey?color=a855f7&style=for-the-badge&logo=github)](https://github.com/tszchun0915/YumeKey/releases/latest)
[![Platform](https://img.shields.io/badge/Windows-10%20%2F%2011-0078D6?style=for-the-badge&logo=windows)](https://github.com/tszchun0915/YumeKey/releases/latest)
[![Built with Rust](https://img.shields.io/badge/Built%20with-Rust-f97316?style=for-the-badge&logo=rust)](#소스에서-빌드)
[![Buy Me a Coffee](https://img.shields.io/badge/Buy%20Me%20a%20Coffee-FFDD00?style=for-the-badge&logo=buy-me-a-coffee&logoColor=black)](https://buymeacoffee.com/tszchun091x)
[![License: MIT](https://img.shields.io/badge/License-MIT-6366f1?style=for-the-badge)](LICENSE)

<br />

<table>
  <tr>
    <td align="center" width="50%">
      <img src="assets/preview_light.jpg" alt="YumeKey 5가지 라이트 테마" /><br />
      <sub><b>☀️ 라이트 테마 5종</b> — 핑크 · 시바 골드 · 민트 · 스카이 블루 · 드림 바이올렛</sub>
    </td>
    <td align="center" width="50%">
      <img src="assets/preview_dark.jpg" alt="YumeKey 5가지 다크 테마" /><br />
      <sub><b>🌙 다크 테마 5종</b> — 퓨어 블랙 · 그레이 캣 · 다크 리퍼 · 그린 페퍼 · 나이트 레인</sub>
    </td>
  </tr>
</table>

</div>

---

## 💡 YumeKey란?

**YumeKey**는 순수 Rust로 제작된 무설치 Windows 매크로 및 백그라운드 오토클리커입니다. 사무용 키보드, 커스텀 기계식 키보드, 노트북, 게이밍 마우스 등 **어떤 브랜드의 장비에서도** 무거운 전용 드라이버나 코딩 없이 플래그십급 시각적 매크로 기능을 바로 사용할 수 있습니다.

### 주요 활용 사례
| 활용 분야 | YumeKey로 할 수 있는 일 |
| :--- | :--- |
| 🎮 **게임 콤보 & 연타** | **누르기 유지 / 토글 / 1회 실행**과 1ms ScanCode 엔진, 스마트 키 핸드오프로 키 씹힘 없이 부드럽게 작동합니다. |
| 🖱️ **백그라운드 오토클리커** | `PostMessageW` 기반으로 내 마우스 커서를 방해하지 않고 대상 창에 다중 좌표 자동 클릭을 수행합니다. |
| 💼 **업무 자동화 & 상용구** | 한글/다국어 문구 클립보드 자동 복원 붙여넣기, 정확한 Windows 입력기(IME) 전환, 앱/URL 원클릭 실행을 지원합니다. |
| 🤝 **공유 가능한 게임 프로필** | **[키 설정]**에 게임 키를 매핑하고 트리거를 연동하면, 친구가 `.json` 프로필을 가져와 키만 바꿔도 모든 매크로가 자동 동기화됩니다. |

---

## 🆚 왜 YumeKey인가요?

| 항목 | ✨ YumeKey | 🖱️ 게이밍 브랜드 드라이버 | 📜 AutoHotkey / 스크립트 |
| :--- | :---: | :---: | :---: |
| **모든 브랜드** 키보드·마우스 지원 | ✅ 완벽 지원 | ❌ 자사 제품 한정 | ✅ 지원 |
| **시각적 편집기** (코딩 불필요) | ✅ 실시간 키보드 + 타임라인 | ⚠️ 단순 목록 | ❌ 직접 코딩 필요 |
| **미니 플로팅 모드** + 항상 위 고정 | ✅ `320×440` 미니 오버레이 | ❌ 무겁고 큰 창 | ❌ 직접 제작 필요 |
| **1U 전체 키맵 미리보기** (넘패드·마우스) | ✅ 클릭으로 이동/바인딩 | ⚠️ 자사 모델만 | ❌ 없음 |
| **백그라운드 오토클리커** | ✅ 내장 (다중 좌표) | ❌ 포그라운드 전용 | ⚠️ 스크립트 작성 |
| **Windows TSF 정밀 IME 전환** | ✅ 개별 입력기 프로필 지정 | ❌ 없음 | ⚠️ 복잡한 Win32 API |
| **무설치 / 로그인 불필요 / 광고 없음** | ✅ 단일 `.exe` 파일 | ❌ 계정 필수 + 무거움 | ✅ 지원 |

---

## 📸 YumeKey만의 차별화된 기능

<table>
  <tr>
    <td align="center" width="33.3%">
      <img src="assets/feature_mini.jpg" alt="미니 플로팅 모드" /><br />
      <sub><b>🪟 미니 플로팅 모드 + 항상 위</b><br />게임 화면을 가리지 않고 구석에서 매크로를 즉시 제어합니다.</sub>
    </td>
    <td align="center" width="33.3%">
      <img src="assets/feature_keymap.jpg" alt="1U 전체 키맵 개요" /><br />
      <sub><b>⌨️ 1U 인터랙티브 키맵</b><br />풀 키보드·넘패드·마우스 바인딩을 한눈에 보고 클릭으로 즉시 편집.</sub>
    </td>
    <td align="center" width="33.3%">
      <img src="assets/feature_clicker.jpg" alt="백그라운드 오토클리커" /><br />
      <sub><b>🖱️ 백그라운드 오토클리커</b><br /><code>PostMessageW</code> 기반으로 내 마우스 커서를 자유롭게 유지합니다.</sub>
    </td>
  </tr>
</table>

---

## 🚀 핵심 기능

### 🪟 미니 플로팅 모드 & 항상 위 고정
- 제목 표시줄의 **미니 모드** 버튼으로 `320×440` 크기의 깔끔한 플로팅 창으로 축소할 수 있습니다(`280×340`까지 자유 축소 가능). 프로필 전환, 메인 스위치, 매크로 목록, 오토클리커 조준선 및 하단 보호 옵션만 간결하게 유지합니다.
- **항상 위(📌)** 와 함께 사용하면 게임 화면을 가리지 않고 즉시 제어할 수 있습니다.

### 🎛️ 시각적 편집기, 실시간 미리보기 & 1U 키맵
- **직관적인 편집**: 다중 선택, `Ctrl+드래그` 영역 선택, 드래그 정렬, 실행 취소/다시 실행을 지원하며 깔끔한 단일 행 툴바(`+ ▾` 확장 메뉴)로 구성되어 있습니다.
- **실시간 타임라인 미리보기**: 단계를 클릭하거나 타임라인을 재생해 눌린 키, 마우스 버튼, 상대 이동 조이스틱 방향을 눈으로 확인합니다.
- **1U 정밀 키맵**: 15U 메인 키보드 + 풀 넘패드(`2U +`, `2U Ent`, `Num.`) + 미니멀 마우스 도식. 연결된 키를 클릭해 편집기로 바로 이동하거나 빈 키를 즉시 바인딩합니다.

### 🔗 게임 키 연동 & 트리거 자동 동기화
- **[키 설정]**에서 논리적 게임 동작(예: *회피*, *스킬 1*)을 정의하고 매크로 단계와 **트리거 키**(`🔗 스킬 1`)를 모두 연동할 수 있습니다. 연동 메뉴를 숨긴 상태에서도 동기화가 유지되어 프로필 공유에 최적입니다.

### ⚙️ 하드웨어 스캔코드 엔진 & 풍부한 액션
- **1ms ScanCode + 스마트 키 핸드오프**: 매크로 종료 시 실제 물리 키 상태를 동기화해 방향키가 씹히거나 고정되지 않습니다.
- **상대 이동 (정확한 픽셀 / 3D 원본)**: 기본 **정확한 픽셀** 모드는 Windows 마우스 가속의 영향을 받지 않아 순간 이동과 부드러운 이동 거리가 100% 일치하며, FPS 시점 회전용 **3D 원본** 모드도 제공합니다.
- **Windows TSF 네이티브 IME 전환**: 동일 언어 내 개별 입력기 프로필과 한/영 모드를 정확히 전환합니다.
- **텍스트 전송**: 구형 게임에서도 깨지지 않는 클립보드 자동 복원 **붙여넣기** 모드와 **타이핑** 모드를 지원합니다.
- **백그라운드 오토클리커 / Auto 자동 프로필 전환 / 타이핑 일시 정지 / 13종 테마 & 자동 업데이트** 내장.

---

## 🧭 3단계 빠른 시작

1. **다운로드 및 실행**: [**GitHub Releases**](https://github.com/tszchun0915/YumeKey/releases/latest)에서 `YumeKey.exe`(또는 `YumeKey.zip`)를 받아 원하는 폴더에서 바로 실행하세요.
2. **프로필 및 매크로 설정**: 상단에서 프로필을 선택하거나 생성한 뒤 **Auto**를 켜 게임 창을 자동 인식시키고, 필요 시 **[키 설정]** 및 **[편집기]**에서 단계를 구성하세요.
3. **메인 스위치 켜기**: 오른쪽 상단 메인 스위치를 켜면 즉시 적용됩니다. 미니 오버레이가 필요하면 **미니 모드 + 항상 위(📌)**를 클릭하세요.

---

## 📌 핵심 설정 가이드 & 주의사항

| 항목 | 권장 설정 및 팁 |
| :--- | :--- |
| 🛡️ **게임에서 매크로가 작동하지 않을 때** | 게임이 관리자 권한으로 실행 중이면 **YumeKey도 관리자 권한으로 실행**하세요(*설정 → 시스템 및 시작*에서 자동 권한 상승 가능). |
| 🎯 **상대 이동: 정확한 픽셀 vs. 3D 원본** | 2D 화면이나 정확한 픽셀 이동에는 기본 **정확한 픽셀** 모드를 사용하세요(Windows 가속 무시, 순간/부드러운 이동 거리 100% 동일). FPS 시점 회전 시에만 **3D 원본**으로 전환하세요. |
| 💬 **채팅 중 오작동 방지** | 좌측 **타이핑 일시 정지**를 켜고 채팅 키(예: `Enter`)를 지정하면 채팅 중 자동으로 매크로가 멈추거나 전용 프로필로 전환됩니다. |
| 🔄 **Auto 자동 매칭 우선순위** | **정확한 `.exe` / 다중 앱** > **와일드카드(`*` / `!제외`)** > **정규식(Regex)** 순으로 적용되며, 빈 대상은 자동 매칭되지 않습니다. |
| 🔒 **Alt+Tab 잠금 vs. 허용** | **해제 시**: `Alt+Tab`을 누르면 매크로를 즉시 멈추고 창을 전환합니다. **체크 시**: 실수로 창이 전환되는 것을 완전히 차단합니다. |

### 🚨 긴급 단축키 *(항상 강제 작동)*
| 단축키 | 동작 |
| :--- | :--- |
| `Ctrl + Alt + Shift + X` | 모든 매크로 즉시 중지 및 키 해제 |
| `Ctrl + Alt + Shift + Q` | YumeKey 즉시 강제 종료 |

### 📁 포터블 데이터 구조 (`YumeKey_Date/`)
- `settings.json` — 환경설정, 테마, 배율 및 언어
- `profiles/*.json` — 매크로 프로필, 게임 키 설정 및 메모
- `clickers/*.json` — 백그라운드 오토클리커 프리셋
- `notes_assets/` — 메모 탭에 삽입된 이미지

---

## 🛠️ 소스에서 빌드

Windows 10/11 및 Rust 툴체인(`cargo`)이 필요합니다:

```bash
git clone https://github.com/tszchun0915/YumeKey.git
cd YumeKey
cargo build --release
```

빌드된 실행 파일은 `target/release/YumeKey.exe`에 생성됩니다.

---

## ☕ 후원 & 프로젝트 소개

- YumeKey가 유용했다면 [**Buy Me a Coffee**](https://buymeacoffee.com/tszchun091x)로 개발자를 응원해 주세요!
- **100% AI 제작**: 아키텍처 설계, Win32 엔진, UI 개선 및 5개 국어 문서까지 모두 AI 협업으로 제작되었습니다.

---

## 📄 라이선스

MIT License — 자세한 내용은 [LICENSE](LICENSE)를 참조하세요.
