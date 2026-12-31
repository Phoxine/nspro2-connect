<p align="center">
  <a href="docs/user-guide/images/ko/game-controls.png"><img src="docs/user-guide/images/ko/game-controls.png" width="49%" alt="가상 Xbox 상태와 헤드폰 재생 설정이 보이는 일반 버전의 게임 연결 화면"></a>
  <a href="docs/user-guide/images/ko/button-mapping.png"><img src="docs/user-guide/images/ko/button-mapping.png" width="49%" alt="ABXY 배치와 매핑 옵션이 보이는 일반 버전의 버튼 설정 화면"></a>
</p>

[English](README.md) · [繁體中文](README.zh-Hant.md) · [简体中文](README.zh-Hans.md) · [日本語](README.ja.md) · [한국어](README.ko.md)

# NSPro2 Connect

NSPro2 Connect는 **Windows 11 x64**에서 Nintendo Switch 2 Pro 컨트롤러 한 대를 Bluetooth로 연결하는 앱입니다. 버튼과 스틱 입력을 테스트하거나 게임 연결 모드에서 Steam이 Xbox 컨트롤러로 인식하도록 할 수 있습니다. 게임 연결 모드는 버튼 매핑 변경, 캡처 버튼으로 Steam 스크린샷 촬영, 컨트롤러의 **3.5 mm 헤드폰 단자**를 통한 PC 소리 재생을 지원합니다.

## 사용 전 확인 사항

| 목적 | 준비물 |
| --- | --- |
| 앱 미리 보기 | **시뮬레이션**을 선택하고 마우스나 키보드로 조작 |
| 실제 컨트롤러 테스트 | **입력 테스트**를 선택. Windows Bluetooth와 Nintendo Switch 2 Pro 컨트롤러 1대 필요 |
| Steam에서 플레이 | **게임 연결**을 선택합니다. 먼저 호환되는 WinUHid 드라이버를 설치하고 짝이 맞는 `WinUHidDevs.dll`과 `WinUHid.dll`을 준비하세요. |

**게임 연결에 필요한 드라이버 서명과 권한**

- **드라이버 서명.** WinUHid 드라이버 패키지에는 Windows가 신뢰하는 서명이 필요합니다. 이미 호환되고 신뢰할 수 있는 패키지가 있다면 바로 설치할 수 있습니다. 소스에서 로컬 테스트용 패키지를 빌드하는 경우 서명은 일반 사용자 권한으로 합니다. [로컬 테스트 절차](docs/user-guide/README.ko.md#winuhid-local-build)
- **관리자 권한이 필요한 작업.** WinUHid 설치 및 제거, 드라이버 접근 그룹 생성이나 평소 사용하는 계정에 대한 접근 권한 부여는 Windows 관리자가 처리합니다. 로컬 테스트 설치 중 테스트 인증서를 ‘로컬 컴퓨터’의 신뢰 저장소로 가져올 때도 관리자 권한이 필요합니다.
- **평소에는 일반 사용자 권한.** 드라이버를 설치하고 계정에 장치 접근 권한을 부여한 뒤에는 NSPro2 Connect와 Steam을 일반 사용자 권한으로 실행하세요. 앱의 **톱니바퀴 → 드라이버 설정**에서 `WinUHidDevs.dll`을 선택합니다. [WinUHid 설치 안내](docs/user-guide/README.ko.md#winuhid-setup)

- 게임 연결 모드는 기본적으로 알림과 통화 소리를 포함한 Windows 기본 출력의 소리를 컨트롤러에 꽂은 헤드폰으로 보냅니다. 원하지 않으면 연결 전에 **헤드폰으로 소리 전송**을 해제하세요.

## 빠른 시작

첫 릴리스에는 Windows 11 x64용 일반 버전 `NSPro2-Connect-v0.1.0-windows-x64-standard.exe`를 [GitHub Releases](https://github.com/Phoxine/nspro2-connect/releases)에서 배포할 예정입니다. 공개되면 [사용 설명서](docs/user-guide/README.ko.md#다운로드-및-실행)에 따라 SHA-256을 확인하고 앱을 실행하세요. 시뮬레이션 모드와 입력 테스트는 바로 사용할 수 있습니다.

첫 사전 빌드 EXE는 아직 공개되지 않았습니다. 먼저 사용해 보거나 개발에 참여하려면 소스에서 빌드할 수 있습니다.

<details>
<summary>소스에서 빌드하기</summary>

1. **빌드 도구 준비.**

   | 도구 이름 | 용도 | 공식 출처 |
   | --- | --- | --- |
   | Rustup(Rust 및 Cargo 설치) | x64 MSVC 도구 체인으로 NSPro2 Connect를 컴파일합니다. Cargo가 종속성을 내려받고 빌드를 실행합니다. | [Rust 설치 페이지](https://rust-lang.org/tools/install/) |
   | Visual Studio Build Tools(MSVC x64 포함) | C/C++ 컴파일러와 링커를 제공합니다. 헤드폰 재생에 필요한 libopus를 컴파일하고 Windows EXE를 링크하는 데 사용합니다. | [Microsoft 다운로드](https://visualstudio.microsoft.com/downloads/) |
   | Windows SDK | Windows 앱을 빌드하는 데 필요한 시스템 헤더와 라이브러리를 제공합니다. | Visual Studio Installer에서 선택합니다. [Microsoft 구성 요소 목록](https://learn.microsoft.com/en-us/visualstudio/install/workload-component-id-vs-build-tools#desktop-development-with-c) |
   | CMake | 프로젝트에 포함된 오디오 코덱 라이브러리 libopus의 빌드를 구성하고 실행합니다. | Visual Studio Installer에서 **Windows용 C++ CMake 도구**를 선택하거나 [CMake 공식 사이트에서 다운로드](https://cmake.org/download/)합니다. |
   | Git for Windows(선택 사항) | `git clone`으로 소스를 가져옵니다. 다음 단계에서 ZIP을 내려받아도 됩니다. | [Git for Windows 공식 사이트](https://gitforwindows.org/) |

   Visual Studio Installer에서 **C++를 사용한 데스크톱 개발**을 선택하고 MSVC x64 도구, Windows SDK, CMake가 선택되어 있는지 확인하세요. 설치 후 PowerShell에서 `cargo --version`과 `cmake --version`을 실행합니다. CMake를 찾을 수 없으면 CMake의 `bin` 디렉터리를 `PATH`에 추가하고 PowerShell을 다시 여세요. [Windows 빌드 환경 설정](docs/development.md#windows-setup-and-preflight)

2. **EXE 빌드.** GitHub에서 소스 ZIP을 내려받아 압축을 풀거나 Git으로 저장소를 복제합니다. `Cargo.toml`이 있는 프로젝트 루트에서 PowerShell을 열고 다음 명령을 실행하세요.

   ```powershell
   cargo build --locked --release
   ```

3. **앱 실행.** 빌드에 성공하면 PowerShell에서 `.\target\release\nspro2-connect.exe`를 실행하거나 파일 탐색기에서 해당 파일을 두 번 클릭하세요.

</details>

[그림이 포함된 사용 설명서](docs/user-guide/README.ko.md)를 참고해 시뮬레이션을 사용하거나 [컨트롤러를 처음 연결하는 방법](docs/user-guide/README.ko.md#컨트롤러를-처음-연결하기)에 따라 입력을 테스트할 수 있습니다.

### 게임 연결을 처음 사용할 때

1. **드라이버 설치.** 관리자에게 Windows에서 신뢰하는 서명이 있는 Windows 11 x64용 호환 WinUHid 드라이버를 설치해 달라고 하세요. **장치 관리자**에서 WinUHid가 오류 없이 동작하는지 확인하세요. 호환성이 확인된 공개 다운로드는 아직 없습니다. 패키지 요구 사항과 로컬 테스트용 빌드, 서명, 설치 절차는 [WinUHid 설치 안내](docs/user-guide/README.ko.md#winuhid-setup)를 참고하세요.
2. **계정 접근 권한 확인.** 평소 Windows에 로그인하는 계정이 WinUHid 장치에 접근할 수 있는지 관리자에게 확인하세요. 지정된 로컬 그룹에 방금 추가됐다면 로그아웃한 뒤 다시 로그인하세요.
3. **SDK 설정.** 검증된 같은 빌드의 `WinUHidDevs.dll`과 `WinUHid.dll`을 한 폴더에 둡니다. 일반 사용자 권한으로 NSPro2 Connect를 열고 **톱니바퀴 → 드라이버 설정 → 찾아보기**에서 `WinUHidDevs.dll`을 선택하세요. 앱이 경로를 저장합니다.
4. **연결 및 확인.** 입력 테스트에 연결되어 있다면 먼저 연결을 끊으세요. **게임 연결**로 전환하고 컨트롤러를 페어링 상태로 만든 다음 **연결**을 누릅니다. 연결 후 **Steam → 설정 → 컨트롤러**에서 입력을 테스트하세요. [그림이 포함된 확인 절차](docs/user-guide/README.ko.md#steam에서-컨트롤러-확인하기)

## 향후 개발 방향

| 기능 | 설명 | 연구 현황 및 과제 |
| --- | --- | --- |
| 단일 EXE 배포 | 일반 버전 배포 후 앱, WinUHid 드라이버, 짝이 맞는 SDK를 하나의 다운로드 파일로 묶어 드라이버를 따로 구하거나 DLL을 직접 선택하는 단계를 줄입니다. | 로컬 패키지를 만들고 짧은 게임 플레이 테스트를 마쳤습니다. 현재 사용하는 WDK NuGet 10.0.26100.6584에는 평가, 개발, 테스트용 Microsoft 시험판 사용 조건이 적용되며, 실제 운용 환경에서 사용하려면 별도의 Microsoft 계약에 따른 허가가 필요합니다. 드라이버가 WDK의 UMDF 라이브러리를 링크하므로 해당 코드가 포함된 드라이버를 EXE에 넣어 공개 재배포할 수 있는지도 확인해야 합니다. 공개 배포용 드라이버 서명과 새로 설치한 Windows 11에서의 설치 및 제거도 검증해야 합니다. [WDK 패키지 사용 조건](https://www.nuget.org/packages/Microsoft.Windows.WDK.x64/10.0.26100.6584/License) · [Windows 드라이버 서명 안내](https://learn.microsoft.com/en-us/windows-hardware/drivers/install/signature-categories-and-driver-installation) |
| 자이로스코프 지원 | 컨트롤러의 움직임을 자이로 조준 등에 사용할 수 있도록 합니다. | Bluetooth 입력 보고서에 모션 데이터가 들어 있습니다. 현재 버튼 매핑과 가상 Xbox One 출력에서는 이 데이터를 사용하지 않습니다. 데이터 해석과 보정을 검증하고, 모션을 Steam Input에 전달할 수 있는 가상 컨트롤러 모드를 조사한 뒤 게임에서 조준을 테스트해야 합니다. |
| 배터리 잔량 백분율과 부족 알림 | 남은 배터리를 백분율로 표시하고 잔량이 낮을 때 알립니다. | 현재 0~9단계의 잔량과 충전 상태를 읽을 수 있으며 실제 기기에서 8, 7, 6단계를 확인했습니다. Windows Bluetooth 검색에서는 표준 배터리 서비스를 아직 찾지 못했습니다. 별도 백분율 데이터가 있는지 확인하고, 전체 방전 과정과 잔량이 낮을 때의 단계 및 갱신 시점을 기록해야 합니다. |
| HD Rumble 2 | 컨트롤러에서 더 세밀한 게임 진동 효과를 구현합니다. | 현재 Xbox 게임의 모터 강도 신호를 고정 주파수의 Bluetooth 진동으로 변환하며, 진동의 시작과 정지를 확인했습니다. Steam 또는 게임에서 더 상세한 진동 데이터를 받을 수 있는지 조사하고, 주파수, 강도 및 타이밍의 차이를 실제 컨트롤러에서 확인해야 합니다. |

[기능 후보 목록](docs/feature-backlog.md)

## 문서 및 개발

[문서 목록](docs/index.md) · [개발 가이드](docs/development.md) · [아키텍처](ARCHITECTURE.md)

## 감사의 말

NSPro2 Connect는 Nintendo와 제휴 관계가 없으며 Nintendo의 승인을 받지 않은 비공식 프로젝트입니다.

| 프로젝트 | 작성자 또는 계정 | 참고한 내용 |
| --- | --- | --- |
| [WinUHid](https://github.com/lurebat/WinUHid/tree/d880a9f3a42580ea7f6b96d37201f965feb4b310) | Cameron Gutman / lurebat | Windows 가상 HID 드라이버와 Xbox One SDK |
| [Switch 2 Controller Research](https://github.com/ndeadly/switch2_controller_research/tree/a3306b473acff0d6844fb1e288883a3940df0baf) | ndeadly | BLE 서비스, 입력 보고서 형식, 버튼 필드 |
| [BetterJoy2](https://github.com/undecimer/BetterJoy2/tree/d601498cb2e3dd7350380bdfa413e40284e669ef) | undecimer | 진동 패킷, 헤드폰 초기화, 오디오 전송 타이밍 |
| [Switch2Connect](https://github.com/TommyWabg/Switch2Connect/tree/39df8dbaad6bdb97dd1266384a79209a0543b798) | TommyWabg | 진동 데이터 형식 비교 |
| [switch2-pro-controller-windows](https://github.com/jony25/switch2-pro-controller-windows/tree/a0d619f812dbf055c6606805c8ef9b89af5902e7) | jony25 | 진동 데이터 블록 구조 및 주파수 비교 |
| [Switch2 Native Bridge](https://github.com/JeremyDeJong/switch2-native-bridge/tree/2d9ef53c4ec07bce7fcbc68e4f355b2105392c07) | JeremyDeJong | 헤드폰 감지 및 오디오 실험 |

## 라이선스

이 프로젝트의 자체 제작 부분에는 MIT 라이선스가 적용됩니다. 타사 구성 요소에는 각각의 라이선스 조건이 적용됩니다. [MIT 라이선스](LICENSE) · [타사 라이선스 고지](resources/licenses/README.md)
