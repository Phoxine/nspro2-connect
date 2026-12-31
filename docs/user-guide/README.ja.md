[English](README.md) · [繁體中文](README.zh-Hant.md) · [简体中文](README.zh-Hans.md) · [日本語](README.ja.md) · [한국어](README.ko.md)

# NSPro2 Connect 操作ガイド

[プロジェクトの README](../../README.ja.md) · [ダウンロードと起動](#ダウンロードと起動) · [初めての接続](#コントローラーを初めて接続する) · [WinUHid の導入](#winuhid-setup) · [Steam での確認](#steam-でコントローラーを確認する) · [トラブルシューティング](#トラブルシューティング)

このガイドは Windows 11 x64 向け通常版を対象としています。

| 目的 | 選ぶモード | 必要なもの |
| --- | --- | --- |
| 画面と操作を試す | **シミュレーション** | マウスまたはキーボード |
| 実機の入力を確認する | **入力テスト** | Windows の Bluetooth と Nintendo Switch 2 Pro コントローラー 1 台 |
| Steam で Xbox コントローラーとして使う | **ゲーム連携** | コントローラーと Bluetooth、対応する WinUHid ドライバー、アカウントのアクセス権、同じビルドの SDK DLL 2 ファイル |

## ダウンロードと起動

初回のビルド済み EXE は公開準備中です。公開後は [GitHub Releases](https://github.com/Phoxine/nspro2-connect/releases) から `NSPro2-Connect-v0.1.0-windows-x64-standard.exe`、`NSPro2-Connect-v0.1.0-windows-x64-standard.exe.sha256`、`LICENSE`、`THIRD-PARTY-NOTICES.txt` の 4 ファイルをダウンロードしてください。先に試したい場合や開発に参加する場合は、[ソースからのビルド手順](../../README.ja.md#クイックスタート)を参照してください。

通常版の EXE には Microsoft Visual C++ 再頒布可能パッケージ（x64）が必要です。必要に応じてサポート対象の最新 x64 パッケージをインストールするか、そのバージョンに更新してから EXE を実行してください。[Microsoft のダウンロードページ](https://learn.microsoft.com/en-us/cpp/windows/latest-supported-vc-redist?view=msvc-170#latest-supported-redistributable-version)

ダウンロード先のフォルダーで PowerShell を開き、次のコマンドを実行します。表示された SHA-256 を `NSPro2-Connect-v0.1.0-windows-x64-standard.exe.sha256` の値と比較してください。一致したら、エクスプローラーで EXE をダブルクリックして起動します。

```powershell
Get-FileHash -Algorithm SHA256 -LiteralPath .\NSPro2-Connect-v0.1.0-windows-x64-standard.exe
```

リリース版の EXE では、**歯車 → 第三者ライセンス**からオフラインでライセンスを確認できます。同じ内容の `THIRD-PARTY-NOTICES.txt` も GitHub Releases から入手できます。

画面を試すには **シミュレーションモード**、コントローラーを接続するには **入力テスト** を選びます。Steam で Xbox コントローラーとして使う場合は、別途 [WinUHid の設定](#winuhid-setup)を行ってください。

## コントローラーを初めて接続する

1. Windows の Bluetooth をオンにし、画面右上で **入力テスト** を選びます。
2. プレイヤーランプが点滅するまで **SYNC** ボタンを長押しします。使うコントローラー 1 台だけをペアリング状態にして、右上の **接続** を押します。[任天堂の SYNC ボタンの説明](https://www.nintendo.com/en-gb/Support/Troubleshooting/How-to-Pair-the-Nintendo-Switch-2-Pro-Controller-to-Nintendo-Switch-2-2881586.html#button-pairing-or-wireless-pairing)
3. **接続済み** と表示されたら、左右のスティックを約 1 秒間中央に戻します。ボタンを押したりスティックを動かしたりして、画面上のボタンと数値が反応することを確認します。

![入力テスト画面。右上でモードを選んで接続し、下部でスティックの値を確認する](images/ja/input-test.png)

<a name="winuhid-setup"></a>

## WinUHid 導入ガイド

**インストールパッケージをお持ちでない場合**　通常ビルドで使える公開ダウンロードは、現時点で確認できていません。まず **入力テスト** でコントローラーを確認できます。テスト用 PC で自分で作成する場合は、[ローカルビルドの手順](#winuhid-local-build)を参照してください。

**対応パッケージがある場合**　Windows 11 x64 用の署名済み WinUHid `0.1.0.0` と、通常ビルドの検証に対応する `WinUHid.dll` と `WinUHidDevs.dll` の組が必要です。

1. 管理者に、配布元の指示に沿ってドライバーをインストールしてもらいます。スタートボタンを右クリックして **デバイス マネージャー** を開き、WinUHid にエラーがないことを確認します。署名を検証できない場合や、テストモードの有効化・保護設定の緩和を求められた場合は、配布元に確認してください。[Microsoft のドライバー署名ガイド](https://learn.microsoft.com/en-us/windows-hardware/drivers/install/signature-categories-and-driver-installation)
2. 普段遊ぶ Windows アカウントに WinUHid へのアクセス権を付けてもらいます。ローカルグループに追加された直後は、サインアウトしてからサインインし直します。
3. 検証済みの DLL 2 ファイルだけを書き込み制限のある同じフォルダーに置きます。通常権限でアプリを起動し、**歯車 → ドライバー設定 → 参照** で **WinUHidDevs.dll** を指定して、**閉じる** を押します。SDK のパスはアカウントごとに保存されます。

![ドライバー設定画面。右側の参照で WinUHidDevs.dll を選択する](images/ja/settings-driver.png)

<details>
<summary>ソースコードと検証資料</summary>

- [WinUHid のソースコード](https://github.com/lurebat/WinUHid)と[上流のリリースページ](https://github.com/lurebat/WinUHid/releases)。
- [ドライバーの準備](../driver-setup.md#driver-preparation)、[パッケージの検証](../driver-setup.md#read-only-driver-review)、[通常ビルドが受け付ける SDK の SHA-256](../driver-setup.md#sdk-hashes)。

</details>

<a name="winuhid-local-build"></a>

### テスト機でソースからビルド・署名・インストールする

復元できる Windows 11 x64 テスト機での手順です。使用する WDK NuGet は開発・テスト用途に制限され、DevGen もテスト用です。Windows の起動設定や保護機能は変更せずに進めます。[WDK NuGet のライセンス](https://www.nuget.org/packages/Microsoft.Windows.WDK.x64/10.0.26100.6584/License) · [Microsoft の DevGen 資料](https://learn.microsoft.com/en-us/windows-hardware/drivers/devtest/devgen)

NSPro2 Connect のリポジトリのルートで、同じ[メンテナンススクリプト](../../scripts/Invoke-WinUHidTestMaintenance.ps1)を `-Action` で切り替えて使います。

| 操作 | スクリプトの処理 | 利用者が行うこと |
| --- | --- | --- |
| `Build` | 入力を検証し、3 つの DLL をビルドする | 開発ツールを導入し、下記のファイルをそろえる。通常権限の x64 開発環境を使う |
| `Prepare` | インストール前の状態を記録し、指定ユーザー用のグループを作成する | アカウントの SID を調べ、管理者として確認する |
| `Sign` | INF と CAT を作成し、ローカルのテスト証明書で署名し、ハッシュを保存する | 許可したユーザーでサインインし、Windows の秘密キーに関する確認に応答する |
| `Install` | 信頼とパッケージを検証し、デバイスを作成してドライバーをインストールする | 自分で作成した証明書を確認・インポートし、管理者としてインストールを承認する |

#### 1. ツールとダウンロードを用意する

ダウンロードした 3 ファイルを書き込み可能なフォルダー（例 `C:\WinUHidTest`）に置きます。

| 必要なもの | 入手先 |
| --- | --- |
| Visual Studio 2022 C++ x64 ツールと Windows SDK `10.0.26100.0` | **C++ によるデスクトップ開発**と指定の SDK を選択します。TraceWPP と SignTool も使います。[Microsoft の 25H2 ツール一覧](https://learn.microsoft.com/en-us/windows-hardware/drivers/other-wdk-downloads) |
| `microsoft.windows.wdk.x64.10.0.26100.6584.nupkg` | **Download package** を選びます。スクリプトが指定の UMDF 2.15 ヘッダー、ライブラリ、StampInf、InfVerif を取り出します。[WDK NuGet パッケージ](https://www.nuget.org/packages/Microsoft.Windows.WDK.x64/10.0.26100.6584) |
| `1c3f6986ba821501fd034bb4a8ae537b.cab` と `df4751bef4fb9442625389fc81d63c30.cab` | Windows 11 25H2 WDK `26100.6584` の単体インストーラーで、別の PC にインストールするためのダウンロードを選び、`Installers` から取得します。前者には Inf2Cat と依存ファイル、後者には DevGen が入っています。[Microsoft WDK ダウンロード](https://learn.microsoft.com/en-us/windows-hardware/drivers/other-wdk-downloads) |

#### 2. ドライバーと SDK をビルドする

通常権限で **x64 Native Tools Command Prompt for VS 2022** を開き、`powershell` を起動してプロジェクトのルートに移動します。

```powershell
.\scripts\Invoke-WinUHidTestMaintenance.ps1 -Action Build -InputDirectory C:\WinUHidTest
```

スクリプトは [WinUHid の C/C++ ソース](https://github.com/lurebat/WinUHid)の `d880a9f3a42580ea7f6b96d37201f965feb4b310` を取得します。入力フォルダー内に `source` がある場合は、その Git チェックアウトを検証します。ダウンロードが失敗する場合は、`core.autocrlf=false` で同じコミットを取得し、そこに配置できます。

| 出力先 | 用途 |
| --- | --- |
| `local\wdk-audit\`、`local\sdk-d880\`、`local\wdk-official\` | ソース、INF テンプレート、検証済み WDK ツールを準備します。 |
| `local\wdk-audit\build\checked-<ID>\review\package\WinUHidDriver.dll` | `Sign` で使用するドライバー本体です。 |
| `local\xone-<ID>\WinUHid.dll` と `WinUHidDevs.dll` | SDK の組です。通常ビルドが受け付けるハッシュと照合します。 |
| `local\winuhid-test-build.json` | ドライバーと SDK の出力先を記録します。 |

準備済みの入力で再ビルドする場合は、`-InputDirectory` を省いて `-Action Build` を実行します。入力を変更するときは準備済みのディレクトリを別に保存するか、新しい作業フォルダーを使用します。PowerShell の実行ポリシーはそのまま使用します。

#### 3. アクセス権を準備する

コントローラーを使うローカル Windows アカウントで `whoami /user` を実行し、SID を控えます。**管理者 PowerShell** のプロジェクトルートで、控えた SID を指定します。

```powershell
.\scripts\Invoke-WinUHidTestMaintenance.ps1 -Action Prepare -UserSid 'ローカルユーザーのSID'
```

`NSPro2WinUHid` グループには指定したユーザーだけが追加されます。初期状態とグループ・ユーザーの SID は `%ProgramFiles%\NSPro2WinUHid\` の `before.txt`、`group.txt`、`user.txt` に保存されます。既に WinUHid や同名グループがある場合は、先に既存の構成を確認してください。

#### 4. パッケージに署名し、証明書を確認する

手順 3 で許可したユーザーの Windows デスクトップに戻り、**通常権限の PowerShell** で実行します。

```powershell
.\scripts\Invoke-WinUHidTestMaintenance.ps1 -Action Sign
```

Windows が保護された秘密キーの作成や使用について確認したら応答します。途中で署名を取り消した場合は、同じユーザーで `Sign` を再実行すると、記録済みのパッケージと署名者を再利用します。

| 出力先 | 用途 |
| --- | --- |
| `local\winuhid-candidate\` | ドライバー DLL、ローカルグループにアクセスを制限した INF、署名済み CAT。INF または DLL を変更した場合は CAT を再生成して署名します。 |
| 現在のユーザーの個人証明書ストア | テスト署名証明書とエクスポートできない秘密キーを保持します。 |
| `local\<拇印>.cer` | 公開証明書です。パスと証明書の拇印 **SignerThumbprint** が表示されます。 |
| `local\winuhid-test-signer.json` と `local\winuhid-test-signing.json` | 再試行・インストール・削除で使う署名者情報と署名済み CAT の SHA-256 を保存します。 |

表示された `.cer` を開き、証明書の拇印が **SignerThumbprint** と一致することを確認します。自分で作成した証明書を信頼する場合は **証明書のインストール → ローカル コンピューター → 信頼されたルート証明機関** を選びます。テスト機全体の信頼設定が変わります。確認した拇印を次の手順で使用します。[Microsoft のテスト証明書の導入手順](https://learn.microsoft.com/en-us/windows-hardware/drivers/install/installing-test-certificates)

#### 5. インストールし、接続を確かめる

**管理者 PowerShell** に戻り、確認した拇印を指定して、操作を承認します。保存した SID と CAT のハッシュでパッケージを検証し、DevGen で `Root\WinUHid` を作成して、PnPUtil でドライバーをインストールします。

```powershell
.\scripts\Invoke-WinUHidTestMaintenance.ps1 -Action Install -SignerThumbprint '確認した拇印'
```

`%ProgramFiles%\NSPro2WinUHid\` の `root-added.txt` は今回追加したルート証明書を、`hashes.txt`、`signer.txt`、`instance.txt`、`oem.txt` はインストールしたパッケージとデバイスを特定するための記録です。予期しない信頼の変更で停止したら、`trust-changes.csv`、`devgen.log`、`install.log` とデバイスの状態を確認します。

**デバイス マネージャー**で WinUHid が起動しており、バージョンが `0.1.0.0` になっていることを確認します。許可したユーザーでサインアウト・サインインします。対応する DLL 2 ファイルを保護された同じフォルダーに置き、通常権限でアプリを起動して **ドライバー設定** で `WinUHidDevs.dll` を指定します。

#### ローカルテストのインストールを削除する

1. NSPro2 Connect を終了します。**管理者 PowerShell** で、必要に応じて `-Action Audit` で記録を確認し、以下を実行します。

   ```powershell
   .\scripts\Invoke-WinUHidTestMaintenance.ps1 -Action Remove
   ```

2. `certlm.msc` を開き、`root-added.txt` と拇印が一致する、手順 4 で追加したルート証明書だけを削除します。専用グループを削除し、初期状態と比較します。

   ```powershell
   .\scripts\Invoke-WinUHidTestMaintenance.ps1 -Action RemoveGroup
   ```

`remove.log` と、作成された場合は `delete.log` を保存します。共有デバイス、記録の不一致、予期しない信頼の変更がある場合は、記録を調べてから続行してください。署名用の秘密キーと作業記録は保持されます。

## Steam でコントローラーを確認する

1. **入力テスト** 中なら **切断** を押し、**ゲーム連携** に切り替えます。
2. PC の音声を送らない場合は **ヘッドホンに音声を送る** をオフにします。コントローラーを再びペアリング状態にして **接続** を押し、スティックを中央に戻して仮想 Xbox の状態を確認します。
3. 通常権限で Steam を開き、**設定 → コントローラ** から検出されたデバイスの入力を確認します。テスト時は **Xbox One Controller** と表示されました。標準の位置基準では、Nintendo の **A** を押すと Xbox の **B** が反応します。

![ゲーム連携画面。仮想 Xbox の状態、ヘッドホン、振動の設定](images/ja/game-controls.png)

## 普段の操作

- **ヘッドホン**　コントローラーの 3.5 mm 端子に接続します。ゲーム連携では既定でオン、ゲインは 5% です。Windows の既定出力で流れる通知や通話の音声も送られます。低いゲインで確認し、接続中は**停止** または **再生を再開**で操作できます。
- 音声の自動再試行が表示されている間は、ゲームを続けることも、**停止**で再試行を中止することもできます。待ち時間は 1、2、4、8、16、32 秒の順で、その後は 60 秒間隔で最大 5 回再試行します。最後の試行も失敗した場合は、**ヘッドホンに音声を送る**をオンにして再接続してください。
- **振動**　右上の **ゲームの振動** で切り替えます。接続中に振動が利用可能であれば **振動テスト** で短い振動を試せます。
- **Steam のスクリーンショット**　Capture は既定で F12 を短く押す動作です。Steam オーバーレイを有効にして、両方のショートカットをそろえます。
- **ボタン設定**　**ボタン設定** で ABXY を **位置に合わせる** または **名前に合わせる** に切り替え、各ボタンのメニューで出力を選びます。GL、GR、C は**追加ボタン**にあります。変更後や **初期設定に戻す** の後は **適用** を押します。

![ボタン設定画面。上部で ABXY を選び、右下で適用する](images/ja/button-mapping.png)

最小化した画面はタスクトレイのアイコンをダブルクリックすると戻ります。ウィンドウを閉じても接続を続けたい場合は、ボタン設定で **閉じるときにタスクトレイに最小化** をオンにします。アプリを終了するには、トレイの **終了** を選びます。

## トラブルシューティング

| 症状 | 確認すること |
| --- | --- |
| コントローラーが見つからない、複数台が見つかる | Bluetooth をオンにし、対象の 1 台だけをペアリング状態にして **再接続** します。まず **入力テスト** を試します。 |
| DLL が見つからない、検証に失敗する | エラー画面から **ドライバー設定** を開き、同じフォルダーにある 2 ファイルのハッシュを確認して `WinUHidDevs.dll` を選び直します。 |
| WinUHid がない、エラーやバージョン不一致 | デバイス マネージャーとドライバーのバージョンを確認します。[WinUHid の導入](#winuhid-setup) |
| アクセスが拒否される | 管理者にアカウントの権限を確認してもらいます。グループ追加後はサインインし直します。 |
| `VCRUNTIME140.dll` または `VCRUNTIME140_1.dll` がない | パッケージのランタイム要件を確認します。[Microsoft Visual C++ x64 ダウンロード](https://learn.microsoft.com/en-us/cpp/windows/latest-supported-vc-redist?view=msvc-170#latest-supported-redistributable-version) |
| Steam に Xbox コントローラーが表示されない | **ゲーム連携** と仮想 Xbox の接続を確認してから、Steam の **設定 → コントローラ** に戻ります。 |
| スリープや切断から自動で復帰しない | 終了処理を待ち、**接続** または **再接続** を押します。 |

![DLL が見つからないエラー画面。ドライバー設定を開くかエラー概要をコピーできる](images/ja/sdk-error.png)

不具合を報告する場合は **エラー概要をコピー** を押し、Windows のバージョン、手順、期待した結果を添えます。歯車の **保存場所** から設定、バックアップ、ログを開けます。共有前にアカウント名、パス、デバイス ID が含まれていないか確認してください。[テスト](../testing.md) · [開発](../development.md)
