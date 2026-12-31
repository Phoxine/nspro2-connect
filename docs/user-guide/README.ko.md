[English](README.md) · [繁體中文](README.zh-Hant.md) · [简体中文](README.zh-Hans.md) · [日本語](README.ja.md) · [한국어](README.ko.md)

# NSPro2 Connect 사용 설명서

[프로젝트 README](../../README.ko.md) · [다운로드 및 실행](#다운로드-및-실행) · [처음 연결하기](#컨트롤러를-처음-연결하기) · [WinUHid 설치](#winuhid-setup) · [Steam에서 확인하기](#steam에서-컨트롤러-확인하기) · [문제 해결](#문제-해결)

이 설명서는 Windows 11 x64용 일반 버전을 기준으로 합니다.

| 목적 | 선택할 모드 | 준비물 |
| --- | --- | --- |
| 앱 미리 보기 | **시뮬레이션** | 마우스 또는 키보드 |
| 실제 컨트롤러 테스트 | **입력 테스트** | Windows Bluetooth와 Nintendo Switch 2 Pro 컨트롤러 1대 |
| Steam에서 Xbox 컨트롤러로 사용 | **게임 연결** | 컨트롤러와 Bluetooth, 호환 WinUHid 드라이버, 계정 접근 권한과 짝이 맞는 SDK DLL 두 개 |

## 다운로드 및 실행

첫 사전 빌드 EXE는 아직 공개되지 않았습니다. 공개되면 [GitHub Releases](https://github.com/Phoxine/nspro2-connect/releases)에서 `NSPro2-Connect-v0.1.0-windows-x64-standard.exe`, `NSPro2-Connect-v0.1.0-windows-x64-standard.exe.sha256`, `LICENSE`, `THIRD-PARTY-NOTICES.txt` 네 파일을 다운로드하세요. 먼저 사용해 보거나 개발에 참여하려면 [소스 빌드 안내](../../README.ko.md#빠른-시작)를 참고하세요.

일반 버전 EXE를 실행하려면 Microsoft Visual C++ 재배포 가능 패키지(x64)가 필요합니다. 필요하면 지원되는 최신 x64 패키지를 설치하거나 해당 버전으로 업데이트한 후 EXE를 실행하세요. [Microsoft 다운로드](https://learn.microsoft.com/en-us/cpp/windows/latest-supported-vc-redist?view=msvc-170#latest-supported-redistributable-version)

다운로드 폴더에서 PowerShell을 열고 아래 명령을 실행하세요. 표시된 SHA-256을 `NSPro2-Connect-v0.1.0-windows-x64-standard.exe.sha256`의 값과 비교하세요. 일치하면 파일 탐색기에서 EXE를 두 번 클릭해 실행합니다.

```powershell
Get-FileHash -Algorithm SHA256 -LiteralPath .\NSPro2-Connect-v0.1.0-windows-x64-standard.exe
```

릴리스 EXE에서는 **톱니바퀴 → 타사 라이선스**에서 오프라인으로 라이선스 고지를 읽을 수 있습니다. GitHub Releases에서도 같은 내용의 `THIRD-PARTY-NOTICES.txt`를 제공합니다.

화면을 살펴보려면 **시뮬레이션 모드**, 컨트롤러를 연결하려면 **입력 테스트**를 선택하세요. Steam에서 Xbox 컨트롤러로 사용하려면 별도로 [WinUHid 설정](#winuhid-setup)을 완료하세요.

## 컨트롤러를 처음 연결하기

1. Windows에서 Bluetooth를 켜고 앱 오른쪽 위에서 **입력 테스트**를 선택합니다.
2. 플레이어 표시등이 깜박일 때까지 **SYNC** 버튼을 길게 누릅니다. 사용할 컨트롤러 한 대만 페어링 상태로 두고 **연결**을 누릅니다. [닌텐도의 SYNC 버튼 안내](https://www.nintendo.com/en-gb/Support/Troubleshooting/How-to-Pair-the-Nintendo-Switch-2-Pro-Controller-to-Nintendo-Switch-2-2881586.html#button-pairing-or-wireless-pairing)
3. **연결됨**이 표시되면 양쪽 스틱을 약 1초 동안 중앙에 둡니다. 버튼을 누르고 스틱을 움직여 화면의 버튼과 값이 반응하는지 확인합니다.

![오른쪽 위에 연결 버튼이 있고 아래에 스틱 값이 표시되는 입력 테스트 화면](images/ko/input-test.png)

<a name="winuhid-setup"></a>

## WinUHid 설치 안내

**아직 설치 패키지가 없나요?** 일반 빌드와 호환되는 공개 다운로드는 아직 확인되지 않았습니다. 우선 **입력 테스트**로 컨트롤러를 확인할 수 있습니다. 테스트 PC에서 직접 빌드하려면 [로컬 빌드 절차](#winuhid-local-build)를 참고하세요.

**호환 패키지가 있나요?** Windows 11 x64용 서명된 WinUHid `0.1.0.0` 드라이버와 일반 빌드의 검증을 통과하는 `WinUHid.dll`, `WinUHidDevs.dll` 한 쌍이 필요합니다.

1. 관리자가 패키지 제공자의 안내에 따라 드라이버를 설치합니다. 시작 메뉴를 마우스 오른쪽 버튼으로 눌러 **장치 관리자**를 열고 WinUHid가 오류 없이 표시되는지 확인합니다. Windows가 서명을 확인하지 못하거나 설치 과정에서 테스트 모드 또는 보호 설정 완화를 요구하면 중단하고 제공자에게 확인합니다. [Microsoft 드라이버 서명 안내](https://learn.microsoft.com/en-us/windows-hardware/drivers/install/signature-categories-and-driver-installation)
2. 평소 게임에 사용하는 Windows 계정에 WinUHid 접근 권한을 부여합니다. 해당 로컬 그룹에 방금 추가되었다면 로그아웃 후 다시 로그인합니다.
3. 쓰기 권한이 제한된 한 폴더에 검증된 DLL 두 개만 넣습니다. 일반 권한으로 프로그램을 실행한 뒤 **톱니바퀴 → 드라이버 설정 → 찾아보기**에서 **WinUHidDevs.dll**을 선택하고 **닫기**를 누릅니다. SDK 경로는 계정별로 저장됩니다.

![드라이버 설정 화면 오른쪽에서 찾아보기를 눌러 WinUHidDevs.dll을 선택](images/ko/settings-driver.png)

<details>
<summary>소스 코드 및 검증 자료</summary>

- [WinUHid 소스 코드](https://github.com/lurebat/WinUHid)와 [업스트림 릴리스](https://github.com/lurebat/WinUHid/releases).
- [드라이버 준비](../driver-setup.md#driver-preparation), [패키지 검증](../driver-setup.md#read-only-driver-review), [일반 빌드 SDK의 SHA-256 값](../driver-setup.md#sdk-hashes).

</details>

<a name="winuhid-local-build"></a>

### 테스트 PC에서 소스로 빌드하고 서명 및 설치하기

복원할 수 있는 Windows 11 x64 테스트 PC에서 진행합니다. 이 절차의 WDK NuGet은 개발 및 테스트 용도로 제한되며 DevGen은 테스트용입니다. Windows의 기존 부팅 설정과 보호 기능을 유지합니다. [WDK NuGet 사용 조건](https://www.nuget.org/packages/Microsoft.Windows.WDK.x64/10.0.26100.6584/License) · [Microsoft DevGen 안내](https://learn.microsoft.com/en-us/windows-hardware/drivers/devtest/devgen)

NSPro2 Connect 저장소의 루트에서 같은 [유지 관리 스크립트](../../scripts/Invoke-WinUHidTestMaintenance.ps1)를 실행하고 `-Action`으로 단계를 선택합니다.

| 작업 | 스크립트가 하는 일 | 사용자가 해야 하는 일 |
| --- | --- | --- |
| `Build` | 입력을 검증하고 DLL 세 개를 빌드합니다. | 개발 도구를 설치하고 아래 파일 세 개를 받습니다. 일반 권한의 x64 개발 환경을 사용합니다. |
| `Prepare` | 설치 전 상태를 기록하고 지정 계정의 전용 로컬 그룹을 만듭니다. | 계정 SID를 확인하고 관리자 권한으로 작업을 승인합니다. |
| `Sign` | INF와 CAT를 만든 뒤 로컬 테스트 인증서로 서명하고 해시를 저장합니다. | 권한을 부여한 계정으로 로그인하고 Windows 개인 키 확인에 응답합니다. |
| `Install` | 패키지와 신뢰 상태를 확인하고 장치를 만들어 드라이버를 설치합니다. | 직접 만든 테스트 인증서를 확인해 가져온 뒤 관리자 권한으로 설치를 승인합니다. |

#### 1. 개발 도구와 파일 준비

다운로드한 세 파일을 `C:\WinUHidTest`처럼 쓰기 권한이 있는 폴더에 둡니다.

| 준비물 | 출처 |
| --- | --- |
| Visual Studio 2022 C++ x64 도구와 Windows SDK `10.0.26100.0` | **C++를 사용한 데스크톱 개발** 워크로드와 해당 SDK를 선택합니다. TraceWPP와 SignTool이 필요합니다. [Microsoft의 25H2 도구 목록](https://learn.microsoft.com/en-us/windows-hardware/drivers/other-wdk-downloads) |
| `microsoft.windows.wdk.x64.10.0.26100.6584.nupkg` | **Download package**를 선택합니다. 스크립트가 고정 버전의 UMDF 2.15 헤더와 라이브러리, StampInf 및 InfVerif를 추출합니다. [WDK NuGet 패키지](https://www.nuget.org/packages/Microsoft.Windows.WDK.x64/10.0.26100.6584) |
| `1c3f6986ba821501fd034bb4a8ae537b.cab`, `df4751bef4fb9442625389fc81d63c30.cab` | Windows 11 25H2 WDK `26100.6584` 독립 설치 프로그램에서 다른 PC에 설치하기 위한 다운로드를 선택한 뒤 `Installers`에서 두 파일을 찾습니다. 첫 번째는 Inf2Cat과 종속 파일, 두 번째는 DevGen용입니다. [Microsoft WDK 다운로드](https://learn.microsoft.com/en-us/windows-hardware/drivers/other-wdk-downloads) |

#### 2. 드라이버와 SDK 빌드

일반 권한으로 **x64 Native Tools Command Prompt for VS 2022**를 열고 `powershell`을 실행한 다음 프로젝트 루트로 이동합니다.

```powershell
.\scripts\Invoke-WinUHidTestMaintenance.ps1 -Action Build -InputDirectory C:\WinUHidTest
```

스크립트는 [WinUHid C/C++ 소스 코드](https://github.com/lurebat/WinUHid)의 `d880a9f3a42580ea7f6b96d37201f965feb4b310`을 받습니다. 입력 폴더의 `source`에 기존 Git 체크아웃이 있으면 해당 커밋을 확인한 뒤 사용합니다. 다운로드할 수 없으면 `core.autocrlf=false`로 같은 커밋을 체크아웃해 그 위치에 둘 수 있습니다.

| 출력 위치 | 용도 |
| --- | --- |
| `local\wdk-audit\`, `local\sdk-d880\`, `local\wdk-official\` | 소스, INF 템플릿, 검증된 WDK 도구가 모이는 폴더입니다. |
| `local\wdk-audit\build\checked-<ID>\review\package\WinUHidDriver.dll` | `Sign`에서 사용할 드라이버 DLL입니다. |
| `local\xone-<ID>\WinUHid.dll` 및 `WinUHidDevs.dll` | SDK 한 쌍입니다. 빌드에서 두 파일의 해시가 일반 빌드의 지정값과 같은지 확인합니다. |
| `local\winuhid-test-build.json` | 드라이버와 SDK의 출력 위치를 기록합니다. |

동일한 입력으로 다시 빌드하려면 `-InputDirectory` 없이 `-Action Build`를 실행합니다. 입력을 바꾸려면 준비된 폴더를 따로 보관하거나 새 작업 디렉터리를 사용합니다. 기존 PowerShell 실행 정책을 유지합니다.

#### 3. 계정에 접근 권한 부여

컨트롤러를 사용할 로컬 Windows 계정에서 `whoami /user`를 실행하여 SID를 기록합니다. **관리자 PowerShell**에서 프로젝트 루트로 이동하고 확인한 SID를 넣습니다.

```powershell
.\scripts\Invoke-WinUHidTestMaintenance.ps1 -Action Prepare -UserSid '로컬 사용자 SID'
```

스크립트는 선택한 사용자만 `NSPro2WinUHid`에 추가합니다. 설치 전 상태와 그룹 및 사용자 SID는 `%ProgramFiles%\NSPro2WinUHid\`의 `before.txt`, `group.txt`, `user.txt`에 저장됩니다. 이미 WinUHid 또는 같은 이름의 그룹이 있다면 기존 구성을 먼저 확인합니다.

#### 4. 패키지에 서명하고 인증서 신뢰 확인

3단계에서 권한을 부여한 계정의 Windows 데스크톱에서 **일반 권한 PowerShell**을 열고 실행합니다.

```powershell
.\scripts\Invoke-WinUHidTestMaintenance.ps1 -Action Sign
```

Windows에서 보호된 개인 키의 생성이나 사용을 묻는 창이 나오면 확인합니다. 중간에 취소한 경우 같은 계정으로 `Sign`을 다시 실행하면 기록된 후보 패키지와 서명자 정보를 재사용합니다.

| 출력 위치 | 용도 |
| --- | --- |
| `local\winuhid-candidate\` | 드라이버 DLL, 로컬 그룹으로 접근을 제한한 INF, 서명한 CAT가 들어 있습니다. INF 또는 DLL을 바꾸면 CAT를 다시 생성하고 서명해야 합니다. |
| 현재 사용자의 개인 인증서 저장소 | 테스트 인증서와 내보낼 수 없는 개인 키를 보관합니다. |
| `local\<지문>.cer` | 공개 인증서입니다. 스크립트가 경로와 **SignerThumbprint**를 표시합니다. |
| `local\winuhid-test-signer.json`, `local\winuhid-test-signing.json` | 다시 시도하거나 설치·제거할 때 확인하는 서명자 정보와 서명된 CAT의 SHA-256입니다. |

표시된 `.cer`를 열고 지문이 **SignerThumbprint**와 일치하는지 확인합니다. 직접 생성한 인증서를 신뢰하기로 했다면 **인증서 설치 → 로컬 컴퓨터 → 신뢰할 수 있는 루트 인증 기관**을 선택합니다. 이 작업은 테스트 PC 전체의 신뢰 설정을 변경합니다. 확인한 지문을 다음 단계에 사용합니다. [Microsoft 테스트 인증서 설치 안내](https://learn.microsoft.com/en-us/windows-hardware/drivers/install/installing-test-certificates)

#### 5. 드라이버 설치 및 연결 확인

**관리자 PowerShell**로 돌아가 확인한 지문을 넣고 작업을 승인합니다. 스크립트가 저장된 SID와 CAT 해시를 읽고 패키지와 신뢰 상태를 검증한 뒤, DevGen으로 `Root\WinUHid` 장치를 만들고 PnPUtil로 드라이버를 설치합니다.

```powershell
.\scripts\Invoke-WinUHidTestMaintenance.ps1 -Action Install -SignerThumbprint '확인한 인증서 지문'
```

`%ProgramFiles%\NSPro2WinUHid\`의 `root-added.txt`에는 새로 확인한 루트 인증서가 기록됩니다. `hashes.txt`, `signer.txt`, `instance.txt`, `oem.txt`로 설치한 패키지, 서명자, 장치를 확인할 수 있습니다. 예상치 못한 신뢰 변경으로 작업이 중단되면 `trust-changes.csv`, `devgen.log`, `install.log`와 장치 상태를 확인한 뒤 진행합니다.

**장치 관리자**에서 WinUHid가 시작되었으며 버전이 `0.1.0.0`인지 확인합니다. 권한을 부여한 계정에서 로그아웃 후 다시 로그인합니다. 검증된 SDK DLL 두 개를 접근이 제한된 같은 폴더에 넣고 일반 권한으로 앱을 실행해 **드라이버 설정**에서 `WinUHidDevs.dll`을 선택합니다.

#### 로컬 테스트 설치 제거

1. NSPro2 Connect를 종료합니다. **관리자 PowerShell**에서 필요한 경우 `-Action Audit`로 먼저 기록을 확인한 뒤 아래 명령을 실행하고 제거를 승인합니다.

   ```powershell
   .\scripts\Invoke-WinUHidTestMaintenance.ps1 -Action Remove
   ```

2. `certlm.msc`를 열고 `root-added.txt`의 지문과 일치하는, 4단계에서 추가한 루트 인증서만 제거합니다. 이어 전용 그룹을 제거하고 최초 상태와 비교합니다.

   ```powershell
   .\scripts\Invoke-WinUHidTestMaintenance.ps1 -Action RemoveGroup
   ```

`remove.log`와 생성된 경우 `delete.log`를 보관합니다. 공유 장치, 기록 불일치 또는 예상치 못한 신뢰 변경이 발견되면 먼저 기록을 확인합니다. 개인 키와 설치 기록은 보존됩니다.

## Steam에서 컨트롤러 확인하기

1. **입력 테스트**에 연결되어 있으면 **연결 해제**한 뒤 **게임 연결**로 바꿉니다.
2. PC 소리를 컨트롤러로 보내지 않으려면 **헤드폰으로 소리 전송**을 끕니다. 컨트롤러를 다시 페어링 상태로 만든 다음 **연결**을 누르고 스틱을 중앙에 둡니다. 화면에서 가상 Xbox의 상태를 확인합니다.
3. 일반 권한으로 Steam을 실행하고 **설정 → 컨트롤러**에서 감지된 컨트롤러의 입력 테스트를 엽니다. 이전 실측에서는 **Xbox One Controller**로 표시되었습니다. 기본 위치 기준 배치에서는 Nintendo **A**를 누르면 Xbox **B**가 반응합니다.

![가상 Xbox 상태와 헤드폰, 게임 진동 옵션이 표시되는 게임 연결 화면](images/ko/game-controls.png)

## 자주 쓰는 기능

- **헤드폰**　3.5 mm 헤드폰을 컨트롤러에 꽂습니다. 게임 연결에서는 기본으로 헤드폰 출력이 켜져 있고 게인은 5%입니다. 알림과 통화를 포함한 Windows 기본 출력의 모든 소리가 전달됩니다. 낮은 게인에서 확인하고, 연결 중에는 **중지** 또는 **재생 재개**을 사용합니다.
- 헤드폰 오디오 자동 재시도 메시지가 표시되는 동안에는 게임을 계속하거나 **중지**를 눌러 재시도를 취소할 수 있습니다. 대기 시간은 1, 2, 4, 8, 16, 32초 순으로 늘어나며 이후에는 60초 간격으로 최대 5번 재시도합니다. 마지막 시도도 실패하면 **헤드폰으로 소리 전송**을 켜고 다시 연결하세요.
- **진동**　오른쪽 위 **게임 진동**으로 전환합니다. 연결되어 있고 진동을 사용할 수 있으면 **진동 테스트**로 짧게 시험합니다.
- **Steam 스크린샷**　Capture는 기본적으로 F12를 한 번 누릅니다. Steam 오버레이를 켜고 두 프로그램의 단축키를 맞춥니다.
- **버튼 설정**　**버튼 설정**에서 ABXY의 **위치 기준**이나 **이름 기준**을 고르고, 각 버튼의 메뉴에서 출력을 지정합니다. GL, GR, C는 **추가 버튼** 분류에 있습니다. 변경하거나 **기본값 복원**을 한 뒤에는 **적용**을 누릅니다.

![위쪽에서 ABXY 배치를 선택하고 오른쪽 아래에서 적용하는 버튼 설정 화면](images/ko/button-mapping.png)

최소화한 창은 시스템 트레이 아이콘을 두 번 눌러 복원합니다. 창을 닫아도 연결을 유지하려면 버튼 설정에서 **닫을 때 시스템 트레이로 최소화**를 켭니다. 프로그램을 끝내려면 트레이에서 **종료**를 선택합니다.

## 문제 해결

| 상황 | 확인할 사항 |
| --- | --- |
| 컨트롤러를 찾지 못하거나 여러 대를 찾음 | Bluetooth를 켜고 한 대만 페어링 상태로 만든 뒤 **다시 연결**을 누릅니다. 먼저 **입력 테스트**로 확인할 수 있습니다. |
| SDK DLL이 없거나 검증에 실패함 | 오류 창에서 **드라이버 설정**을 열고 같은 폴더에 있는 두 파일과 해시를 확인한 뒤 `WinUHidDevs.dll`을 다시 선택합니다. |
| WinUHid가 없거나 장치 오류 및 버전 불일치 | 장치 관리자와 드라이버 버전을 확인합니다. [WinUHid 설치](#winuhid-setup) |
| WinUHid 접근 거부 | 관리자에게 사용하는 계정의 권한을 확인해 달라고 요청합니다. 그룹에 새로 추가된 경우 다시 로그인합니다. |
| `VCRUNTIME140.dll` 또는 `VCRUNTIME140_1.dll` 누락 | 패키지의 런타임 요구 사항을 확인합니다. [Microsoft Visual C++ x64 다운로드](https://learn.microsoft.com/en-us/cpp/windows/latest-supported-vc-redist?view=msvc-170#latest-supported-redistributable-version) |
| Windows에 `VCRUNTIME140.dll` 또는 `VCRUNTIME140_1.dll`이 없음 | 패키지의 런타임 요구 사항을 확인합니다. [Microsoft Visual C++ x64 다운로드](https://learn.microsoft.com/en-us/cpp/windows/latest-supported-vc-redist?view=msvc-170#latest-supported-redistributable-version) |
| Steam에 Xbox 컨트롤러가 나타나지 않음 | **게임 연결**이 선택되어 있고 가상 Xbox가 연결됐는지 확인한 뒤 Steam의 **설정 → 컨트롤러**로 돌아갑니다. |
| 절전 또는 연결 해제 후 자동으로 돌아오지 않음 | 정리가 완료될 때까지 기다린 뒤 **연결** 또는 **다시 연결**을 누릅니다. |

![드라이버 설정으로 이동하거나 오류 요약을 복사할 수 있는 DLL 누락 오류 화면](images/ko/sdk-error.png)

오류를 신고할 때는 **오류 요약 복사**를 선택하고 Windows 버전, 실행 순서, 예상한 결과를 함께 적습니다. 톱니바퀴의 **파일 위치**에서 설정, 백업, 로그 폴더를 열 수 있습니다. 공유하기 전에 계정명, 경로와 장치 ID가 들어 있는지 확인합니다. [테스트](../testing.md) · [개발](../development.md)
