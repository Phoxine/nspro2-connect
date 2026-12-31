<p align="center">
  <a href="docs/user-guide/images/ja/game-controls.png"><img src="docs/user-guide/images/ja/game-controls.png" width="49%" alt="通常版のゲーム連携画面。仮想 Xbox の状態とヘッドホン再生の設定"></a>
  <a href="docs/user-guide/images/ja/button-mapping.png"><img src="docs/user-guide/images/ja/button-mapping.png" width="49%" alt="通常版のボタン設定画面。ABXY の配置と割り当ての選択肢"></a>
</p>

[English](README.md) · [繁體中文](README.zh-Hant.md) · [简体中文](README.zh-Hans.md) · [日本語](README.ja.md) · [한국어](README.ko.md)

# NSPro2 Connect

NSPro2 Connect は **Windows 11 x64** で Nintendo Switch 2 Pro コントローラー 1 台を Bluetooth 接続できるアプリです。ボタンとスティックの入力を確認したり、ゲーム連携で Steam に Xbox コントローラーとして認識させたりできます。ゲーム連携では、ボタンの割り当て変更、キャプチャーボタンによる Steam のスクリーンショット撮影、コントローラーの **3.5 mm ヘッドホン端子**での PC 音声再生に対応しています。

## ご利用の前に

| 目的 | 必要なもの |
| --- | --- |
| 画面と操作を試す | **シミュレーション**を選び、マウスまたはキーボードで操作 |
| 実機の入力を確認する | **入力テスト**を選択。Windows の Bluetooth と Nintendo Switch 2 Pro コントローラー 1 台 |
| Steam でプレイする | **ゲーム連携**を選択。事前に互換性のある WinUHid ドライバーをインストールし、同じビルドの `WinUHidDevs.dll` と `WinUHid.dll` を用意します。 |

**ゲーム連携に必要なドライバーの署名と権限**

- **ドライバーの署名。** WinUHid ドライバーパッケージには、Windows が信頼する署名が必要です。互換性があり Windows が信頼するパッケージがあれば、そのままインストールできます。ソースからテスト用パッケージを作る場合、署名は標準ユーザー権限で行います。[ローカルテストの手順](docs/user-guide/README.ja.md#winuhid-local-build)
- **管理者権限が必要な作業。** WinUHid のインストールと削除、ドライバーへのアクセスを許可するグループの作成や普段使うアカウントへの権限付与は、Windows の管理者が行います。ローカルテストでテスト証明書を「ローカル コンピューター」の信頼ストアにインポートする場合も、管理者権限が必要です。
- **普段の利用は標準ユーザー権限。** ドライバーのインストールが済み、アカウントにアクセス権が付与されたら、NSPro2 Connect と Steam を標準ユーザー権限で起動します。NSPro2 Connect の **歯車 → ドライバー設定**で `WinUHidDevs.dll` を指定します。[WinUHid 導入ガイド](docs/user-guide/README.ja.md#winuhid-setup)

- ゲーム連携では、既定の Windows 出力の音声が、通知音や通話を含めてコントローラーにつないだヘッドホンに送られます。無効にするには、接続前に **ヘッドホンに音声を送る**のチェックを外してください。

## クイックスタート

初回リリースでは、Windows 11 x64 向け通常版 `NSPro2-Connect-v0.1.0-windows-x64-standard.exe` を [GitHub Releases](https://github.com/Phoxine/nspro2-connect/releases) で配布予定です。公開後は[ユーザーガイド](docs/user-guide/README.ja.md#ダウンロードと起動)に従って SHA-256 を確認し、アプリを起動してください。シミュレーションモードと入力テストはすぐに使えます。

初回のビルド済み EXE は公開準備中です。先に試したい場合や開発に参加する場合は、ソースからビルドできます。

<details>
<summary>ソースからビルドする</summary>

1. **ビルドツールを用意する。**

   | ツール | 用途 | 公式入手先 |
   | --- | --- | --- |
   | Rustup（Rust と Cargo をインストール） | x64 MSVC ツールチェーンで NSPro2 Connect をコンパイルします。Cargo が依存関係を取得してビルドを実行します。 | [Rust のインストールページ](https://rust-lang.org/tools/install/) |
   | Visual Studio Build Tools（MSVC x64 を含む） | C/C++ コンパイラーとリンカーを提供します。ヘッドホン再生に必要な libopus のコンパイルと Windows EXE のリンクに使います。 | [Microsoft のダウンロードページ](https://visualstudio.microsoft.com/downloads/) |
   | Windows SDK | Windows アプリのビルドに必要なシステムヘッダーとライブラリを提供します。 | Visual Studio Installer で選択。[Microsoft のコンポーネント一覧](https://learn.microsoft.com/en-us/visualstudio/install/workload-component-id-vs-build-tools#desktop-development-with-c) |
   | CMake | 同梱の音声コーデックライブラリ libopus のビルドを構成して実行します。 | Visual Studio Installer で **Windows 用 C++ CMake ツール**を選ぶか、[CMake 公式サイトからダウンロード](https://cmake.org/download/)します。 |
   | Git for Windows（任意） | `git clone` でソースを取得します。次の手順で ZIP をダウンロードすることもできます。 | [Git for Windows 公式サイト](https://gitforwindows.org/) |

   Visual Studio Installer で **C++ によるデスクトップ開発**を選び、MSVC x64 ツール、Windows SDK、CMake が選択されていることを確認します。インストール後、PowerShell で `cargo --version` と `cmake --version` を実行します。CMake が見つからない場合は、CMake の `bin` ディレクトリを `PATH` に追加し、PowerShell を開き直してください。[Windows のビルド環境](docs/development.md#windows-setup-and-preflight)

2. **EXE をビルドする。** GitHub からソースの ZIP をダウンロードして展開するか、Git でリポジトリをクローンします。`Cargo.toml` があるプロジェクトのルートで PowerShell を開き、次を実行します。

   ```powershell
   cargo build --locked --release
   ```

3. **アプリを起動する。** ビルドが完了したら、PowerShell で `.\target\release\nspro2-connect.exe` を実行するか、エクスプローラーでそのファイルをダブルクリックします。

</details>

[画像付き操作ガイド](docs/user-guide/README.ja.md)を見ながらシミュレーションを試すか、[コントローラーを初めて接続する](docs/user-guide/README.ja.md#コントローラーを初めて接続する)手順で入力を確認できます。

### 初めてゲーム連携を使う

1. **ドライバーをインストールする。** 管理者に、Windows が信頼する署名付きの Windows 11 x64 対応 WinUHid ドライバーをインストールしてもらいます。**デバイス マネージャー**で WinUHid がエラーなく動作していることを確認します。互換性を確認済みの公開ダウンロード先はまだありません。パッケージの要件やローカルテスト用のビルド、署名、インストール手順は [WinUHid 導入ガイド](docs/user-guide/README.ja.md#winuhid-setup)を参照してください。
2. **アカウントの権限を確認する。** 普段 Windows にサインインするアカウントで WinUHid を使えることを管理者に確認してもらいます。指定のローカルグループに追加された直後は、一度サインアウトしてサインインし直します。
3. **SDK を設定する。** 検証済みで同じビルドの `WinUHidDevs.dll` と `WinUHid.dll` を同じフォルダーに置きます。一般ユーザー権限で NSPro2 Connect を開き、**歯車アイコン → ドライバー設定 → 参照**から `WinUHidDevs.dll` を指定します。アプリはパスを記憶します。
4. **接続して動作を確かめる。** 入力テストで接続中なら、先に切断します。**ゲーム連携**に切り替え、コントローラーをペアリング状態にして **接続**を押します。その後、**Steam → 設定 → コントローラ**で入力をテストします。[画像付きの確認手順](docs/user-guide/README.ja.md#steam-でコントローラーを確認する)

## 今後の開発方針

| 項目 | 内容 | 調査状況と課題 |
| --- | --- | --- |
| 単一 EXE での配布 | 通常版の公開後、アプリ、WinUHid ドライバー、対応 SDK を 1 ファイルにまとめ、ドライバーの別途入手や DLL の手動選択を省けるようにします。 | ローカルでのパッケージ作成と短時間のゲーム動作テストを実施済みです。使用中の WDK NuGet 10.0.26100.6584 には評価、開発、テスト向けのプレリリース条項が付属し、本番環境で使うには別の Microsoft 契約による許諾が必要です。ドライバーは WDK の UMDF ライブラリをリンクしているため、そのコードを含むドライバーを EXE に同梱して公開配布できるか確認が必要です。公開用のドライバー署名と、クリーンな Windows 11 でのインストールおよびアンインストールも検証します。[WDK パッケージの条項](https://www.nuget.org/packages/Microsoft.Windows.WDK.x64/10.0.26100.6584/License) · [Windows ドライバー署名](https://learn.microsoft.com/en-us/windows-hardware/drivers/install/signature-categories-and-driver-installation) |
| ジャイロ対応 | コントローラーの動きをジャイロ照準などに使えるようにします。 | Bluetooth の入力レポートにはモーションデータが含まれます。現在のボタン割り当てや仮想 Xbox One 出力では使っていません。データの解析とキャリブレーションを検証し、Steam Input に渡せる仮想コントローラーモードを調べ、ゲーム内で照準操作を確認する必要があります。 |
| バッテリー残量のパーセント表示と低残量通知 | 残量をパーセントで表示し、少なくなったときに通知します。 | 現在は 0～9 の残量レベルと充電状態を取得でき、実機でレベル 8、7、6 を確認しました。Windows の Bluetooth 検出では標準の Battery Service はまだ見つかっていません。別途パーセント値を取得できるかを調べ、充電後から電池切れまでのレベル変化や、低残量時の値と更新タイミングを記録する必要があります。 |
| HD Rumble 2 | コントローラーでより細かな振動効果を表現できるようにします。 | 現在は Xbox ゲームが送るモーターの強さを固定周波数の Bluetooth 振動に変換し、振動の開始と停止を確認済みです。Steam やゲームからより詳しい振動データを受け取れるかを調べ、周波数、強さ、タイミングの違いを実機で検証する必要があります。 |

[機能候補一覧](docs/feature-backlog.md)

## ドキュメントと開発

[ドキュメント一覧](docs/index.md) · [開発ガイド](docs/development.md) · [アーキテクチャ](ARCHITECTURE.md)

## 謝辞

NSPro2 Connect は任天堂とは関係のない非公式プロジェクトであり、同社の公認を受けていません。

| プロジェクト | 作者またはアカウント | 参考にした内容 |
| --- | --- | --- |
| [WinUHid](https://github.com/lurebat/WinUHid/tree/d880a9f3a42580ea7f6b96d37201f965feb4b310) | Cameron Gutman / lurebat | Windows の仮想 HID ドライバーと Xbox One SDK |
| [Switch 2 Controller Research](https://github.com/ndeadly/switch2_controller_research/tree/a3306b473acff0d6844fb1e288883a3940df0baf) | ndeadly | BLE サービス、入力レポートの形式、ボタンのフィールド |
| [BetterJoy2](https://github.com/undecimer/BetterJoy2/tree/d601498cb2e3dd7350380bdfa413e40284e669ef) | undecimer | 振動パケット、ヘッドホンの初期化、音声転送のタイミング |
| [Switch2Connect](https://github.com/TommyWabg/Switch2Connect/tree/39df8dbaad6bdb97dd1266384a79209a0543b798) | TommyWabg | 振動データ形式の照合 |
| [switch2-pro-controller-windows](https://github.com/jony25/switch2-pro-controller-windows/tree/a0d619f812dbf055c6606805c8ef9b89af5902e7) | jony25 | 振動データのブロック構造と周波数の比較 |
| [Switch2 Native Bridge](https://github.com/JeremyDeJong/switch2-native-bridge/tree/2d9ef53c4ec07bce7fcbc68e4f355b2105392c07) | JeremyDeJong | ヘッドホン検出と音声実験 |

## ライセンス

本プロジェクトのオリジナル部分には MIT ライセンスが適用されます。第三者のコンポーネントには各ライセンス条項が適用されます。[MIT ライセンス](LICENSE) · [第三者ライセンスの通知](resources/licenses/README.md)
