# Bitfrost UI texts – Japanese (machine translation, to be reviewed)
# Every other file must have exactly the same message ids.
# Keys (F1, P, …) are not translated; only their descriptions.

## Language names (shown in the help overlay and when switching with F2)

lang-name-en = English
lang-name-cs = Čeština
lang-name-ja = 日本語
lang-name-de = Deutsch
lang-name-zh-CN = 简体中文
lang-name-es = Español
hud-lang-switched = 言語: { $lang }

## HUD

hud-net-line = 通信 { $pps } pps { $mbit } Mbit/s   ディスク { $iops } IOPS { $mbs } MB/s
hud-bar-net = 通信
hud-bar-disk = ディスク
hud-anomalies = !! 異常あり
hud-demo = DEMO
hud-promo = PROMO
hud-privacy = プライバシー: { $level }
hud-shown = 表示 1:{ $n }
hud-shown-ctrl = (SYN/FIN 1:{ $ctrl })
hud-frozen = 一時停止
hud-corner-hint = ? = ヘルプ   L = 凡例
hud-kiosk = KIOSK · { $scene } · { $why }
kiosk-why-rotation = ローテーション
kiosk-why-key = キーで選択
kiosk-why-anomaly = 異常: { $detector }
kiosk-cam-overview = 全体表示
kiosk-cam-new-device = 追跡中: 新しい機器
kiosk-cam-busiest = 追跡中: 最も多いフロー
kiosk-cam-anomaly = 追跡中: 発生源 – { $detector }
kiosk-quiet = 静音時間
state-on = オン
state-off = オフ

privacy-lab = ラボ
privacy-office = オフィス
privacy-stealth = ステルス
privacy-promo = プロモ

audio-muted = 音: ミュート
audio-quiet = 音: ミュート（静音時間）
audio-volume = 音 { $vol } %
audio-no-device = 音: デバイスなし
audio-error = 音: デバイスエラー
audio-unsupported = 音: 非対応

## F3 performance overlay

overlay-fps = fps { $fps }   cpu { $cpu } ms   gpu { $gpu }
overlay-events = イベント/秒 { $events }   破棄 { $dropped }   リング/フレーム { $drained }
overlay-kernel = カーネルで破棄 { $kernel }
overlay-particles = パーティクル { $particles }   ドロップ { $drops }  図形 { $shapes }  火花 { $sparks }
overlay-flows = フロー { $flows }   文字列/秒 { $strings }   生成破棄 { $spawns }
overlay-adapter = アダプタ { $adapter }
overlay-post = ブルーム { $bloom }  残像 { $trails }  走査線 { $scan }  CRT { $crt }

## Ticker tags (short, max. 4 characters)

tag-dns = dns
tag-sni = sni
tag-alpn = alpn
tag-mdns = mdns
tag-dhcp = dhcp
tag-bnr = bnr
tag-http = http
tag-arp = arp
tag-proc = proc
tag-anom = ANOM
tag-file = file
tag-ja4 = ja4
tag-vpn = vpn

## Ticker words (inserted into protocol text)

w-to-us = 自分宛て
w-from-us = 自分から
w-share = 共有
w-encrypted = 暗号化
w-opens = 開く
w-negotiated = ネゴシエート済み
w-looking-for = 検索中
w-registers = 登録
w-releases = 解放
w-empty = 空
w-service = サービス
w-leaving = 離脱
w-reply = 応答
w-wants = 要求
w-no-sni = SNIなし
w-port-scan = ポートスキャン
w-ports = ポート
w-new-unknown-mac = 新しい未知のMAC

## Traffic classes: short label (HUD bars) and description (legend)

class-plain = 平文
class-tls = tls
class-quic = quic
class-vpn = vpn
class-ssh = ssh
class-media = メディア
class-hi-ent = 高乱雑
class-bcast = 一斉送信
class-icmp = icmp
class-disk-r = 読込
class-disk-w = 書込
class-anom = 異常

class-desc-plain = 暗号化されていないデータ。途中の誰でも読めます(HTTP、DNS、FTP、平文)。
class-desc-tls = 暗号化されたウェブやアプリの通信(HTTPS などの TLS 接続)。
class-desc-quic = QUIC(HTTP/3)による暗号化されたウェブ通信。ブラウザや動画サービスが使います。
class-desc-vpn = トンネル(WireGuard、IPsec、OpenVPN):通信をまるごと包んで暗号化したもの。
class-desc-ssh = SSH によるリモート端末とファイルのコピー(暗号化)。
class-desc-media = メディアや圧縮データ:動画、画像、アーカイブ。
class-desc-hi-ent = ランダムに見える正体不明のデータ。おそらく暗号化か圧縮されています。
class-desc-bcast = ローカルネットワークの全員に向けたメッセージ(ARP、mDNS、DHCP、機器の探索)。
class-desc-icmp = ネットワークの制御メッセージ。例:ping や「宛先に到達できません」。
class-desc-disk-r = ディスクから読み込んだデータ。
class-desc-disk-w = ディスクに書き込んだデータ。
class-desc-anom = Watcher が見つけた、確認する価値のある異常（ポートスキャン、新しい機器、ARP なりすまし、不正 DHCP など）。

## Help overlay (? or F1)

help-title = キー操作
help-close = ? / F1 / Esc でヘルプを閉じる
help-group-view = 表示
help-group-privacy = プライバシー
help-group-effects = 映像エフェクト
help-group-sound = サウンド
help-group-app = アプリケーション
help-key-fullscreen = 全画面表示
help-key-hud = HUD の表示/非表示(この隅のヒントも含む)
help-key-overlay = パフォーマンス表示
help-key-labels = 図形の横にアドレスラベルを表示
help-key-legend = 凡例:画面上の各オブジェクトの意味
help-key-help = このヘルプ
help-key-language = 言語の切り替え({ $lang })
help-key-layout = パネル配置：1、2、1+2、2x2、3x3
help-key-privacy = プライバシーレベル:lab / office / stealth / promo(現在 { $level })
help-key-freeze = バレットタイム：全パネルを静止し、カメラが止まった瞬間の周りを回る
help-key-bloom = ブルーム(光のにじみ)
help-key-trails = 残像
help-key-scanlines = 走査線
help-key-crt = CRT の画面の湾曲と色ずれ
help-key-sound = 音のオン/オフ（起動時はオン、--mute でミュート起動）
help-key-volume = 音量
help-key-screenshot = スクリーンショット(PNG)
help-key-menu = ランチャーメニュー（Esc：カードやオーバーレイを閉じた後）
help-key-quit = 終了

## Legend (L)

legend-title = 凡例 – { $scene }
legend-close = L / Esc で凡例を閉じる
legend-section-rain = 雨
legend-section-shapes = パケットの形
legend-section-colors = 色 – 通信の種類
legend-section-hud = パネルとバッジ
scene-rain = 雨

legend-rain-column-title = 列
legend-rain-column-body = 1 本の列は 1 つの接続(「フロー」:2 つのプログラム間の 1 つの会話)に対応します。同じ接続はずっと同じ列を使います。接続が終わると、その列は静かになります。
legend-rain-drop-title = 落ちる雫
legend-rain-drop-body = 接続に届いたばかりのパケットです。雫が速いほど 1 秒あたりのデータが多く、尾が長いほど前の雫からのパケットが多く、明るいほどバイト数が多いことを表します。色は通信の種類です。
legend-rain-glyph-text-title = 読める文字
legend-rain-glyph-text-body = 暗号化されていないデータの実際のバイトを文字として表示したもの(ウェブページ、名前、コマンド)。
legend-rain-glyph-hex-title = 16 進数
legend-rain-glyph-hex-body = バイナリデータやパケットのヘッダーだけのもの。1 バイトを 2 桁で表します。
legend-rain-glyph-kana-title = カタカナ
legend-rain-glyph-kana-body = 暗号化された、またはランダムに見えるデータ。外から見る人にはバイトに意味がないため、カタカナで描きます。文字は新しいパケットが来たときだけ変わります。
legend-rain-text-drop-title = 落ちる言葉
legend-rain-text-drop-body = 通信の中で見つかった名前(ウェブアドレス、ファイル名、機器名)は、読める言葉として落ちてきます。長い言葉は読めるように少し速く落ちます。
legend-rain-white-head-title = 白い先頭
legend-rain-white-head-body = データが暗号化されていない平文のとき、雫の先頭の文字が白くなります。
legend-rain-shape-cube-solid-title = 塗りつぶしの立方体
legend-rain-shape-cube-solid-body = TCP のデータパケット(確実に届ける接続)。大きさ = パケットの長さ、速さ = 接続の転送量、回転 = 1 秒あたりのパケット数。上から来るものは受信、下から来るものは送信です。
legend-rain-shape-cube-wire-title = 線だけの立方体
legend-rain-shape-cube-wire-body = 新しい TCP 接続を開こうとしています(SYN)。接続の始まりに一度だけ現れます。
legend-rain-shape-sphere-title = 球
legend-rain-shape-sphere-body = UDP パケット(接続なしで送る手早いメッセージ)。例:DNS による名前の問い合わせ。大きさ・速さ・回転は立方体と同じです。
legend-rain-shape-needle-title = 針
legend-rain-shape-needle-body = QUIC パケット(最新の暗号化されたウェブ、HTTP/3)。進む方向を指し、自分の軸のまわりを回転します。
legend-rain-shape-crystal-title = 結晶
legend-rain-shape-crystal-body = TLS パケット(暗号化された接続)。接続が長く続くほど、結晶の面が増えます(4、6、8、12)。
legend-rain-shape-hex-title = 六角形
legend-rain-shape-hex-body = VPN トンネルのパケット。六角形が小さな球を飲み込んでいます – トンネルの中に隠された別の通信です。
legend-rain-shape-ring-title = リング
legend-rain-shape-ring-body = ICMP メッセージ(例:ping)。要求は外側へ広がり、応答は内側へ縮み、エラーは速く広がります。大きさ = メッセージの長さ、位置 = 通信している 2 台のコンピューターの組み合わせ。
legend-rain-fin-title = 崩れる立方体
legend-rain-fin-body = TCP 接続が正常に閉じられました(FIN)。立方体が縮んで火花になります。火花が多いほど接続が運んだパケットが多く、火花が速いほどデータが多かったことを表します。
legend-rain-rst-title = 赤い閃光
legend-rain-rst-body = TCP 接続が突然切断されました(RST)。火花を伴う赤い閃光です。
legend-rain-wave-title = 画面を横切る波
legend-rain-wave-body = ローカルネットワーク全体への一斉送信(例:ARP「このアドレスは誰のもの?」)。波が高いほど、直近 1 秒の一斉送信が多いことを表します。
legend-rain-glitch-title = グリッチ
legend-rain-glitch-body = 警報レベルの異常（例：ゲートウェイの ARP なりすましや不正な DHCP サーバー）が検出されると、画面が赤い帯状に乱れます。警告と情報では乱れません。約 0.5 秒で消えます。
legend-rain-labels-title = アドレスラベル(I)
legend-rain-labels-body = 最も活発な接続の図形の横に表示されます:相手のアドレス(1 行に 1 つの数字)、ポートとプロトコル、そして判明した名前。
legend-rain-ticker-title = ティッカー(左下)
legend-rain-ticker-body = 通信の中で見つかった名前やメッセージを、届いた順にタイプ表示します:名前の問い合わせ、ウェブアドレス、ファイル、機器。左のタグは情報の出どころを示します。
legend-rain-bars-title = 種類別バー(左上)
legend-rain-bars-body = 直近数秒のバイト数に占める各種類の通信の割合。ネットワークとディスクは別々に表示し、上に 1 秒あたりのパケット数とデータ量を示します。
legend-rain-anomaly-panel-title = 異常パネル(右下)
legend-rain-anomaly-panel-body = 異常 1 件につき 1 行：起動からの時間、重大度（○ 情報、◆ お知らせ、● 警告、▲ 警報）、何が起きたか、繰り返した場合は ×N。警報の後、パネルは数秒間大きくなります。行（またはパネル）をクリックすると証拠が表示されます。
legend-rain-notice-title = お知らせ（オレンジの ◆）
legend-rain-notice-body = 情報と警告の間：既知の機器が長い不在の後に戻りました（「電話 が戻りました。不在 2 h 14 min」）。セキュリティ上重要です：複製された MAC や、ネットワーク外から戻った機器の可能性があります。異常パネルとイベントログに表示され、柔らかなチャイムが鳴ります。警報音や画面の乱れはありません。時間は設定の [watch.return] で指定します。
legend-rain-sampling-title = 表示 1:N
legend-rain-sampling-body = 描ききれないほどパケットが多いときは、N 個に 1 個のパケットだけに図形を付けます(常に同じ規則で、ランダムではありません)。雫が間引かれることはありません。
legend-rain-demo-title = DEMO
legend-rain-demo-body = データは本物のネットワークではなく、内蔵のジェネレーターから来ています。home プロファイル（既定）は約10分のループを再生し、バッジがそのフェーズを示します（例:「DEMO · ポートスキャン」）。演出された攻撃は普通のパケットで、検知器が自力で見つける必要があります。
legend-quality-title = 品質プリセット
legend-quality-body = 低・中・高・ウルトラ。上位のプリセットほど実データを多く表示し（サンプリング比が低く、トリグラムの履歴が長い）、より鮮明に描画します（フル解像度、ブルーム。ウルトラは1.5倍で描いて縮小）。データのない効果は追加しません。既定では起動時に計測したGPU時間から選ばれ、フレームレートが30 fps未満のまま続くと1段階下がり、バッジに「低下」と表示されます。設定で固定できます。
legend-kiosk-title = KIOSK
legend-kiosk-body = ロビー画面向けのキオスクモード（--kiosk）：表示中のシーンと、それが選ばれた理由。「ローテーション」= 表示時間が過ぎた後のリストの次のシーン（[kiosk] playlist、dwell。データのないシーンは飛ばされます）。「異常: …」= 検出器の警告またはアラートにより、その発生源を強調するシーンに切り替わり、少なくとも anomaly_hold 秒表示されます。ランダムな選択はありません。データがなければ画面は静止します。
legend-kiosk-camera-title = ディレクターカメラ
legend-kiosk-camera-body = キオスクモードのみ（[kiosk] director_camera）：3D シーンでカメラは実在するものにだけ向かいます。現在の異常の発生源、新しい機器、または直近 10 秒でバイトの 4 分の 1 以上を運んだ最も多いフローです。それがなければ全体表示で静止します。動きはゆっくりで、各対象は少なくとも 12 秒（異常の発生源は 20 秒）保持されます。キオスクのバッジが追跡対象を示します（「追跡中: …」「全体表示」）。シーンが描かない対象の場合は全体表示のままです。
legend-quiet-title = 静音時間
legend-quiet-body = データではなく画面の保護です：キオスクモードでは静音時間中（[kiosk] quiet_hours、現地時刻、既定 22:00–07:00）画面全体が quiet_brightness まで暗くなり、音はミュートされます。バッジに「静音時間」と表示されます。異常は表示され、保持時間中は通常の明るさに戻り、その後また暗くなります。
legend-burnin-title = 焼き付き防止
legend-burnin-body = データではなく画面の保護です：キオスクモードでは HUD 全体が 3 分ごとに数ピクセルずつゆっくりした輪に沿ってずれ（1 周 27 分）、10 分間テキストが変わらない HUD の枠は変わるまでわずかに暗くなります。何日も動き続ける画面を守るためのもので、ネットワークについては何も示しません。
legend-rain-promo-title = PROMO
legend-rain-promo-body = 動画用のプロモモード:アドレス、機器名、ファイル名をリアルな偽の値に置き換えます。同じ本物の値には、常に同じ偽の値が使われます。

## パネルと配置（M3）

help-group-panels = パネル
help-key-panel = 次のパネル（L、?、S、1–8、V はアクティブなパネルに作用）
help-key-zoom = アクティブなパネルを全画面にする／戻す
help-key-source = アクティブなパネルのソース：すべて、次に各ソース
help-key-scene = アクティブパネルのシーン：1 雨、2 滝、3 トライグラム立方体、4 プラネタリウム、5 衝突検出器、6 ユグドラシル（DNS ツリー）、7 群れ、8 トポロジーマップ
help-key-filter = トライグラム立方体のフィルター：すべて／テキスト／暗号化／圧縮／1つのフロー
help-key-split = トライグラム立方体：1 つ / LAN とインターネットを並べる
help-key-group = トポロジーマップ：インターネット側をプロバイダ / 所有者 / トップレベルドメインでグループ化
help-mouse-click = クリック
help-mouse-drag = ドラッグ、ホイール
help-key-click = カーソル下のオブジェクト、または異常の行の情報カード（Esc で閉じる）
help-key-name = 開いている情報カードの LAN 機器に名前を付ける（Enter で保存、Esc で取消）
help-key-drag = 3D パネルのカメラを回転・ズーム
panel-title = { $n } · { $scene } · { $source }
panel-source-all = すべてのソース
panel-source-missing = { $source }（未実行）
scene-waterfall = 滝
scene-trigram = トライグラム立方体
toast-layout = 配置 { $layout }
toast-layout-reloaded = 設定から配置を再読み込み：{ $layout }
toast-layout-error = 設定エラー – 配置は変わりません（ログを参照）
toast-source = ソース：{ $source }
toast-name-saved = 名前を保存しました
toast-name-session = この実行中のみ名前を設定しました（保存はライブキャプチャ時のみ）
toast-name-removed = 名前を削除しました
toast-name-lan-only = 名前を付けられるのはローカルネットワーク内の機器だけです
toast-scene = シーン：{ $scene }
toast-scene-later = シーン { $n } はまだ利用できません
toast-filter = フィルター：{ $filter }
toast-filter-none = フィルター（V）はトライグラム立方体（キー 3）用です
toast-split-on = トライグラム立方体：LAN とインターネットを並べて表示
toast-split-off = トライグラム立方体：1 つの立方体
toast-topo-group = トポロジーマップ：インターネットを { $by } でグループ化
toast-split-none = 分割表示（D）はトライグラム立方体（キー 3）の機能です
toast-quality-lowered = フレームレートが30 fps未満：品質を{ $preset }に下げました
menu-tagline = パッシブなネットワーク可視化
menu-running = 実行中：{ $source }
menu-resume = 可視化に戻る
menu-resume-hint = メニューを閉じます。{ $source }は動作を続けます（Esc、F10）。
menu-demo = デモを開始
menu-demo-hint = 内蔵ジェネレーターによる合成トラフィック。ネットワークへのアクセスもキャプチャ権限も不要です。家庭またはオフィスのプロファイルを選んでください。
menu-profile-home = 家庭
menu-profile-home-hint = ミラーポート上の家庭：本物のパケットを本物の分類器に通し、検知器が自力で見つけるべき演出された攻撃を含む10分間のタイムライン。
menu-profile-office = オフィス
menu-profile-office-hint = 多忙なオフィスのコンピューター：すべてのトラフィック種別が同時に流れます。
menu-live = ライブキャプチャを開始
menu-live-hint = 実際のネットワークインターフェースをパッシブに観測します（何も送信しません）。デフォルトルートのインターフェースが選択済みです。
menu-live-unavailable = ライブキャプチャは現在Linuxのみです（デモとpcap再生はどこでも動作します）。
menu-live-none = ネットワークインターフェースが見つかりません。
menu-live-default = デフォルトルート
menu-replay = pcapファイルを再生
menu-replay-hint = pcapまたはpcapngのキャプチャを元の速度で再生します。
menu-replay-path = ファイル
menu-replay-path-empty = （Enterでパスを入力）
menu-replay-path-hint = Enterを押し、.pcapまたは.pcapngファイルのパスを入力して、もう一度Enter。
menu-replay-start = 再生を開始
menu-replay-found = こことダウンロードで見つかったファイル：
menu-settings = 設定
menu-settings-hint = 言語、プライバシー、サウンド、品質、レイアウト、次回起動時の動作。すぐに保存されます。
menu-set-lang = 言語
menu-set-privacy = プライバシーレベル
menu-set-privacy-hint = labとofficeはアドレスと名前を表示、stealthは隠し、promoは架空のものに置き換えます（画面録画用）。
menu-set-scheme = サウンドスキーム
menu-set-volume = 音量
menu-set-quality = 品質
menu-set-quality-hint = 上位のプリセットほど実データを多く表示し、鮮明に描画します。自動は計測したGPU時間から選び、30 fps未満で1段階下げます。
menu-quality-auto = 自動（{ $preset }）
menu-set-layout = 既定のレイアウト
menu-set-layout-hint = 画面上のパネル：1、2、1+2、2x2、3x3（実行中はGで切り替え）。
menu-set-start = 起動時
menu-set-start-hint = コマンドなしで起動したときの動作：このメニューを表示、デモを開始、デフォルトルートのインターフェースでライブキャプチャを開始、またはロビー画面向けのキオスクモード（全画面のライブキャプチャ、キャプチャを開始できない場合はデモ、シーンを順に表示）。
menu-start-menu = メニューを表示
menu-start-demo = デモを開始
menu-start-live = ライブキャプチャを開始
menu-start-kiosk = キオスクモードで開始
menu-detectors = 検出器
menu-detectors-hint = 各検出器をオン・オフします。実行中のソースにもすぐ反映され、設定と一緒に保存されます。
menu-kiosk = キオスクモード
menu-kiosk-hint = ロビー画面：どのシーンをどれだけの時間切り替えるか、ディレクターカメラ、静音時間。設定と一緒に保存され、実行中のキオスクにはすぐに反映されます。
menu-kiosk-scene = シーン: { $scene }
menu-kiosk-scene-hint = ローテーションに含めるかどうか（数字はリスト内の順番）。少なくとも 1 つのシーンは残ります。
menu-kiosk-in = ローテーション中
menu-kiosk-out = ローテーション外
menu-kiosk-seconds = { $s } 秒
menu-kiosk-dwell = シーンごとの時間
menu-kiosk-dwell-hint = 表示するものがある次のシーンに替わるまで、リストの各シーンが表示される時間。
menu-kiosk-hold = 異常の保持
menu-kiosk-hold-hint = 新しい異常はその発生源を示すシーンに切り替え、少なくともこの時間表示し続けます。
menu-kiosk-camera = ディレクターカメラ
menu-kiosk-camera-hint = 3D シーンでカメラが異常の発生源、新しい機器、または最も多いフローへゆっくり移動し、目立つものがなければ全体表示で止まります。オフ：カメラはシーン全体を収めるだけです。
menu-kiosk-quiet-from = 静音時間の開始
menu-kiosk-quiet-until = 静音時間の終了
menu-kiosk-quiet-hint = 現地時刻。静音時間中は画面が暗くなり、音はミュートされます。異常は保持時間中、通常の明るさで表示されます。
menu-kiosk-brightness = 静音時間の明るさ
menu-kiosk-brightness-hint = 静音時間中の画面全体の明るさ。
scheme-ambient = アンビエント
scheme-ambient-hint = トラフィックの構成とフェーズに従うコード、スループットによる明るさ、発信元による定位（LANは左、インターネットは右）、単発イベントのまばらな音。
scheme-retro = レトロ端末
scheme-retro-hint = 同じ実イベントを短いビープとクリックで。パッドなし。
scheme-minimal = ミニマル
scheme-minimal-hint = 異常（警報モチーフ）と戻ってきた機器（チャイム）のみ。
scheme-off = オフ
scheme-off-hint = 無音。
menu-devices = デバイス
menu-devices-hint = 以前のライブキャプチャで知られたデバイス：名前を付け、復帰通知を切り替え、既知としてマークします。
menu-devices-hidden = プライバシーレベル{ $level }ではデバイスを一覧表示しません。
menu-devices-none = まだデバイスはありません。ライブキャプチャが見たデバイスを記憶します。
menu-device-unnamed = 名前のないデバイス
menu-device-last = 最終確認 { $time }
menu-device-randomized-short = ランダムMAC
menu-device-not-known-short = 未知
menu-device-no-alert-short = 復帰通知なし
menu-device-title = デバイス
menu-device-name = 名前
menu-device-noname = （なし – Enterで入力）
menu-device-name-hint = このデバイスに付ける名前。ノードと情報カードでアドレスの代わりに表示されます。
menu-device-alert = 復帰通知
menu-device-alert-hint = 長い不在の後にデバイスが戻ったときのオレンジの通知。次回のライブ起動から有効です。
menu-device-known = 既知
menu-device-known-hint = オフ：一度も見たことのないデバイスとして扱い、再び新しいデバイスとして報告します。次回のライブ起動から有効です。
menu-device-mac = MACアドレス
menu-device-vendor = ベンダー
menu-device-randomized = ランダムアドレス
menu-device-names = 告知された名前
menu-device-first = 初回確認
menu-device-last-seen = 最終確認
menu-device-iface = インターフェース
menu-on = オン
menu-off = オフ
menu-yes = はい
menu-no = いいえ
menu-about = このソフトについて
menu-about-hint = Bitfrostがすること・しないこと、推奨ハードウェア、プロジェクトページ、支援の方法。
menu-about-what-title = Bitfrostがすること
menu-about-what = Bitfrostはネットワークインターフェースのトラフィックをパッシブに受信し（またはデモやpcapファイルを再生し）、実際に見たパケット・フロー・異常を描きます。形・色・音・数値はすべて実データに基づき、演出のために作られたものはありません。
menu-about-not = 何も送信せず、何も遮断せず、何も変更しません。ファイアウォールでも侵入防止システムでもスキャナーでもありません。暗号化された内容は暗号化されたままで、Bitfrostが見るのはサイズ、タイミング、アドレス、平文で流れる名前です。
menu-about-limits = 制限：スイッチ環境ではこのコンピューターのトラフィックとブロードキャスト・マルチキャストだけが見えます（他の機器にはミラーポートが必要）。描ききれないほどのイベントはサンプリングし、そう表示します（「1:N」）。検知器が報告するのは異常に見えるものであり、攻撃の証拠ではありません。
menu-about-hw-title = 推奨ハードウェア（実測）
menu-about-hw-1050 = NVIDIA GTX 1050 Ti：2560×1440で全シーン60 fps。
menu-about-hw-hd520 = Intel HD Graphics 520：Full HDの雨のシーンで30 fps超。
menu-about-hw-warp = ソフトウェアレンダリング（WARP、GPUなし）：縮小モードで約15 fps。
menu-about-hw-note = 品質プリセットは計測したGPU時間に従います。
menu-about-repo = プロジェクトページ
menu-about-copy = ビットコインアドレスをコピー
menu-about-donate = プロジェクトを支援（ビットコイン）
menu-note-copied = ビットコインアドレスをクリップボードにコピーしました。
menu-note-opened = ブラウザでプロジェクトページを開いています。
menu-copy-failed = クリップボードを使えません（{ $error }）。アドレスはQRコードの下にあります。
menu-launch-failed = 開始できません：{ $error }
menu-back = 戻る
menu-quit = 終了
menu-quit-hint = Bitfrostを終了します（Qはどこでも使えます）。
menu-keys = ↑ ↓ 選択 · Enter 決定 · ← → 変更 · Esc 戻る · Q 終了
menu-keys-edit = 入力 · Enter 保存 · Esc 取消
toast-group-none = グループ化（O）はトポロジーマップ（キー 8）の機能です
legend-section-panels = パネル、情報カード、バレットタイム
legend-section-waterfall = 滝
legend-section-trigram = トライグラム立方体
legend-panel-title-title = パネルの見出し（右上）
legend-panel-title-body = パネル番号、シーン、表示しているソース。その下にシーンの状態行。
legend-panel-active-title = アクティブなパネルの枠
legend-panel-active-body = 複数のパネルがあるとき、明るい枠がアクティブなパネルを示します。L、?、S、1–8、V とバレットタイムはそれに作用します。Tab かクリックで移動。
legend-info-card-title = 情報カード
legend-info-card-body = 任意のオブジェクトをクリック：元になったフローのプロトコル、相手、名前、量、経過時間、クラス、エントロピー。LAN 機器は名前（N で付ける）かメーカーを表示します。「ランダム MAC」はローカル管理アドレスを示します。名前、既知機器の記憶、復帰のお知らせは MAC に従うため、MAC を変える機器は新しい機器として現れます。「もしかすると <名前>」は同じ通知ホスト名に基づくヒントにすぎず、統合はしません。ステルスでは非表示、プロモでは架空。
legend-bullet-time-title = バレットタイム（スペース）
legend-bullet-time-body = すべてが止まり、アクティブなパネルのカメラが止まった瞬間の周りをゆっくり回ります。カウンターは動き続け、解除後は現在から続きます。見逃したイベントは再生しません。

## 滝（シーン 2）

wf-axis-port = ポート →
wf-axis-time = ← 時間
wf-status = 直近 { $seconds } 秒 · 行 { $row } 秒 · 最大セル { $peak }
legend-wf-row-title = 1 行 = 0.25 秒
legend-wf-row-body = 各行は 0.25 秒間の通信で、最新が奥。行は手前へ進み、1 分間が見えます。高さ = セル内のバイト数（対数）。
legend-wf-color-title = 柱の色
legend-wf-color-body = セル内で最もバイト数の多い通信の種類。色は雨と同じ。
legend-wf-lanes-title = 既知サービスのレーン
legend-wf-lanes-body = 左側に既知サービス（ssh、dns、http、https、smb…）の固定レーン。軸に名前を表示。
legend-wf-log-title = その他のポート
legend-wf-log-body = それ以外のポートはレーンの右に、65535 までの対数目盛で。
legend-wf-age-title = 空のセル
legend-wf-age-body = 通信のあるセルだけを描きます。データがなければ滝は空で、床と軸は静止。
legend-wf-scan-title = 斜めの尾根 = ポートスキャン
legend-wf-scan-body = 誰かが多くのポートを順に試している：尾根がポートを斜めに横切る。
legend-wf-beacon-title = 点の列 = ビーコン
legend-wf-beacon-body = 一定間隔で外部に連絡する接続：1 本のレーンに等間隔の点。

## トライグラム立方体（シーン 3）

tri-status = エントロピー { $entropy } b/B · 印字可能 { $printable } % · サンプル 1:{ $n } · { $filter }
tri-filter-all = すべて
tri-filter-text = テキスト
tri-filter-encrypted = 暗号化
tri-filter-compressed = 圧縮
tri-filter-flow = 1つのフロー
tri-region-text = ASCII テキスト
tri-region-low = ゼロ / 小さいバイト
tri-region-fog = 一様な霧 = 暗号化または圧縮
tri-side-lan = LAN
tri-side-internet = インターネット
tri-cap-none = 直近 1 秒のサンプルなし
tri-cap-uniform = { $p } % 一様
tri-cap-text = { $p } % テキスト
tri-cap-binary = { $p } % バイナリ
tri-cap-mixed = 混在
tri-cap-mostly-encrypted = ほぼ暗号化
tri-cap-mostly-compressed = ほぼ圧縮
tri-cap-mostly-random = ほぼランダムに見える
tri-cap-mostly-text = ほぼテキスト
tri-cap-mostly-binary = ほぼバイナリ
legend-tri-point-title = 点 = 3 バイト
legend-tri-point-body = ペイロードサンプルの連続する 3 バイト（a, b, c）が 256 × 256 × 256 の立方体の 1 点になります。位置はバイトの値だけで決まります（角はネットワーク上の場所ではありません）。色はパケットの出どころを示します。点は 8 秒以内に消えます。
legend-tri-text-title = ASCII テキスト領域
legend-tri-text-body = 緑の内側の枠は印字可能文字 0x20–0x7E の部分立方体です。読めるテキスト（HTTP、DNS 名、ログ）はこの中に集まります。
legend-tri-binary-title = 面と線 = バイナリ構造
legend-tri-binary-body = バイナリプロトコルのヘッダや固定フィールドは立方体の中に面や線を描きます。
legend-tri-low-title = ゼロ / 小さいバイトの領域
legend-tri-low-body = 琥珀色の角の枠は 0x20 未満のバイト（ゼロ埋め、制御文字、小さなバイナリフィールド）です。ゼロだけなら 0, 0, 0 の点になります。
legend-tri-fog-title = 一様な霧 = 暗号化または圧縮
legend-tri-fog-body = 暗号化・圧縮データはランダムに見え、点が立方体全体を均一に満たします（圧縮データには弱い構造が残ります）。
legend-tri-lan-title = LAN ユニキャスト
legend-tri-lan-body = 相手側がローカルネットワーク内の機器（プライベートアドレス、ユニキャスト）であるパケットのサンプル。
legend-tri-multicast-title = マルチキャスト / ブロードキャスト
legend-tri-multicast-body = マルチキャストグループ宛て、またはブロードキャストのパケットのサンプル（mDNS、SSDP、DHCP など）。
legend-tri-internet-title = インターネット
legend-tri-internet-body = 相手側がパブリックアドレスであるパケットのサンプル。
legend-tri-origin-unknown-title = 出どころ不明
legend-tri-origin-unknown-body = サンプルのフロー記録がまだありません。出どころは推測しません。
legend-tri-caption-title = ライブ説明
legend-tri-caption-body = 直近 1 秒のサンプルをプローブのペイロード分類で数値にまとめます。例：「88 % 一様: ほぼ暗号化 · 7 % テキスト」。60 % 以上で「ほぼ」、それ以外は「混在」。
legend-tri-split-title = 分割表示（D）
legend-tri-split-body = 2 つの立方体を並べます。左が LAN（ユニキャストとマルチキャスト）、右がインターネットで、それぞれに説明が付きます。出どころ不明のサンプルはどちらにも入りません。
legend-tri-cube-title = 立方体とその領域
legend-tri-cube-body = 角 00 = バイト 0, 0, 0。軸 a, b, c は 255 まで。枠は ASCII テキスト領域とゼロ / 小さいバイトの領域を示します。
legend-tri-filter-title = フィルター（V）
legend-tri-filter-body = すべて／テキスト／暗号化／圧縮／1つのフロー（最後の情報カードのフロー）。
legend-tri-stats-title = ライブ統計
legend-tri-stats-body = 最近のサンプルの平均エントロピー（1 バイトあたり 0–8 ビット）と、印字可能な部分立方体内の点の割合。
legend-tri-sampling-title = サンプル 1:N
legend-tri-sampling-body = プローブはフローの 8 パケットごとに先頭 64 バイトを取得（レート制限あり）。サンプルが多すぎると立方体は N 個に 1 個だけ描きます。N は全体の比率。

## 情報カード（クリック）

card-title = フロー
card-protocol = プロトコル
card-peer = 相手
card-name = 名前
card-device = 機器
card-name-edit = 新しい名前
card-provider = プロバイダー
card-this-host = このホスト
card-gateway = ゲートウェイ
card-volume = 量
card-volume-value = { $total }（受信 { $down }、送信 { $up }）
card-age = 経過
card-age-value = { $age }（無通信 { $idle }）
card-class = クラス
card-entropy = エントロピー
card-events = イベント
card-events-value = { $packets } パケット、最初は { $first }
card-rtt = RTT
card-rtt-unknown = 未計測
card-rtt-value = 最小 { $min } / 平滑 { $srtt }（サンプル { $n }）
card-rtt-mirror = 最小 { $min } / 平滑 { $srtt }（2 ホスト間、ミラーポート、サンプル { $n }）
card-source = ソース
card-hidden = 非表示（プライバシー）
card-expired = フローは終了し、統計は期限切れ
card-disk-read = ディスク読み込み
card-disk-write = ディスク書き込み
card-hint-trigram = トライグラム立方体で V：このフローのみ
card-hint-name = N でこの機器に名前を付ける
card-hint-name-edit = 名前を入力 · Enter で保存 · Esc で取消
card-hint-close = Esc か別の場所をクリックで閉じる
legend-sound-title = 音（右上）
legend-sound-body = トラフィックは実際のイベントだけから音楽としても再生されます。Ambient（既定）：コードがトラフィックの構成とフェーズ（無音・静か・通常・混雑）に従うパッドで、変化したときだけ小節の頭で切り替わります。スループットが増えると音量ではなく明るさが増し、定常フローは柔らかな持続音、単発のイベント（新規接続・DNS応答・ファイル・ブロードキャスト）は音階内のまばらな音になります。定位は発信元で決まり、LANは左、インターネットは右、マルチキャストは中央です。異常は警報モチーフ（調の外にある唯一の音）、戻ってきた機器は柔らかなチャイムを鳴らします。レトロ端末：短いビープとクリック、ミニマル：異常と復帰のみ、オフ：無音（設定、[audio] scheme）。音より多いイベントはN件ごとに1つ再生（「サウンド 1:N」）。再生中は「サウンド 50 %」、Mか--mute後は「ミュート」、出力がなければ「デバイスなし」。+と-で音量を変更。
gpu-low-scale = GPU メモリ不足 – 解像度半分
gpu-low-bloom = GPU メモリ不足 – 解像度半分、ブルームなし
gpu-low-trails = GPU メモリ不足 – 解像度半分、ブルームと残像なし
hud-reduced = 軽量モード: { $reason }
quality-low = 低
quality-medium = 中
quality-high = 高
quality-ultra = ウルトラ
hud-quality = 品質 { $preset }
hud-quality-lowered = 品質 { $preset } · 低下（fps < 30）
gpu-exhausted = GPU メモリ枯渇 – パネルを描画しません

## プラネタリウム（シーン 4）

scene-planetarium = プラネタリウム
legend-section-planetarium = プラネタリウム
pl-no-rtt = RTT 未計測
pl-sun = このホスト
this-host = このホスト
this-host-inferred = 通信から推定
mode-host = ホスト
mode-mirror = ミラーポート
mode-why-forced = --mode で指定
mode-why-no-address = インターフェースにアドレスがない
mode-why-quiet = 自アドレスはパケットの { $share } %
mode-why-own = 自アドレスはパケットの { $share } %
mode-why-learning = 最初の 30 秒で判定中
mode-why-dominant = 記録: 1 つのアドレスがパケットの { $share } %
mode-why-no-dominant = 記録: 支配的なアドレスなし（{ $share } %）
mode-why-demo = デモ
pl-gateway = ゲートウェイ
pl-observed = 観測ネットワーク
pl-no-gateway = ゲートウェイを推定できない
gw-inferred = 推定
gw-forced = --gateway で指定
gw-evidence-dests = MAC の先のサブネット外アドレス { $n } 個
gw-evidence-dhcp = DHCP ルーターオプション
gw-evidence-arp = ARP
card-gateway-evidence = 根拠
help-mode = キャプチャモード: { $mode }。起動オプション: --mode auto | host | mirror、--gateway、--local-net
help-kiosk = キオスクモード：シーンは [kiosk] のリストに従って切り替わり、異常が起きるとその発生源を示すシーンに切り替わります。3D シーンではディレクターカメラが実在するものを追います（バッジに表示）。静音時間は画面を暗くし音を消します。焼き付き防止のため HUD はわずかにずれます。F10 / Esc でメニューを開きます。
pl-rtt-none = RTT –
pl-status = ホスト { $planets } · RTT あり { $measured } · 彗星 1:{ $n } · { $rate }
legend-pl-sun-title = 恒星 = このホスト（ミラーポートではゲートウェイ）
legend-pl-sun-body = 大きさと明るさ = 直近 1 秒の総スループット。通信がなければ暗く静止します。ミラーポートには「このホスト」はありません。恒星は通信から推定したゲートウェイ、推定できない場合は「観測ネットワーク」です。
legend-pl-planet-title = 惑星 = リモートホスト
legend-pl-planet-body = 大きさ = 直近 1 分間にやり取りしたバイト数。色 = バイト数が最も多い通信の種類。
legend-pl-orbit-title = 軌道半径 = RTT
legend-pl-orbit-body = そのホストへの最小往復時間（対数）：1、10、100 ms の輪。近いサーバーは内側、地球の裏側は外側を回ります。受動的に計測（TCP ハンドシェイクと ACK、DNS、ping、QUIC）—Bitfrost は何も送信しません。
legend-pl-no-rtt-title = 外側の破線の輪 = RTT 未計測
legend-pl-no-rtt-body = RTT のサンプルがないホストはこの輪で待ちます。推測した距離には置きません。
legend-pl-motion-title = 軌道上の移動 = データ
legend-pl-motion-body = 惑星はやり取りしたバイト数に比例して進みます（8 MB で 1 周）。通信のないホストは止まっています。
legend-pl-ice-title = 氷の輪 = 暗号化
legend-pl-ice-body = 直近 1 分間のそのホストのバイトの大半が暗号化（TLS、QUIC、VPN、SSH）。
legend-pl-moon-title = 衛星 = アクティブな接続
legend-pl-moon-body = 直近 10 秒にパケットがあった接続ごとに 1 つ（最大 12、最も活発なもの）。衛星はパケットごとに一定量進むので、速さはパケットレートです。
legend-pl-comet-title = 彗星 = パケット
legend-pl-comet-body = 恒星と惑星の間を飛ぶパケット：外向き = 送信、内向き = 受信。
legend-pl-life-title = 新しいホスト、沈黙したホスト
legend-pl-life-body = 新しいホストは塵の輪から形成されます。1 分間沈黙したホストは 5 秒で消えます。
legend-pl-scanner-title = 迷走天体 = スキャナー
legend-pl-scanner-body = 5 秒以内に多数のポートを試すホスト（または異常として報告されたホスト）は軌道を離れ、赤い彗星を引いて系を直進します。試行があるときだけ動きます。
legend-pl-labels-title = ラベル
legend-pl-labels-body = 最も活発な惑星（パネルが大きいほど多く）と、選択中・新規・異常な惑星は名前、アドレス、RTT を表示します。名前はサーバー名（SNI）、デバイスが告知した名前（mDNS、DHCP）、DNS 応答、または LAN デバイスのネットワークカードのメーカーです。ステルスでは非表示、プロモでは架空。
legend-pl-sampling-title = 彗星 1:N
legend-pl-sampling-body = 彗星で表示できるより多くのパケットがあるときは N 個に 1 個を描画（常に同じ規則）。ホストが 200 を超えるとアドレス順に N 個に 1 個の惑星。

## 衝突検出器（シーン 5）

scene-collider = 衝突検出器
legend-section-collider = 衝突検出器
col-layer-tracker = 飛跡検出器 L2/L3
col-layer-calo = カロリメータ L4
col-layer-muon = ミューオン検出器 L7
col-status = 衝突 { $rate }/秒 · 飛跡 1:{ $n } · トリガー { $triggers }
legend-col-collision-title = 中心の閃光 = 新しい接続
legend-col-collision-body = 新しい接続はすべて中心での衝突です。最初のパケットが大きいほど閃光も大きくなります。
legend-col-track-title = 飛跡 = 1 パケット
legend-col-track-body = 接続の最初の 8 パケット、その後は 16 個に 1 個。色 = 通信の種類。飛跡は 0.35 秒で描かれ 2.5 秒で消えます。
legend-col-curvature-title = 曲率 = パケットサイズ
legend-col-curvature-body = 大きいパケットはほぼまっすぐ、小さいパケットはループを描きます。
legend-col-charge-title = 曲がる向き = 方向
legend-col-charge-body = 受信パケットは一方へ、送信パケットは反対へ曲がります—磁場中の電荷のように。
legend-col-jet-title = ジェット = 1 接続
legend-col-jet-body = 1 つの接続の飛跡は、接続から導いた同じ角度の周りに飛び出します（同じ接続なら常に同じ）。
legend-col-hits-title = 飛跡検出器の点 = 層のヒット（L2/L3）
legend-col-hits-body = 飛跡が 3 つの層のいずれかを横切る位置。
legend-col-calo-title = カロリメータのタワー = ポート別バイト（L4）
legend-col-calo-body = ポートのレーンごとに 1 本（既知のサービス、その後は対数）。高さ = 直近数秒のバイト（数秒で減衰）、色 = バイトが最も多い通信の種類。
legend-col-muon-title = ミューオン検出器の金の輪 = プロトコル判明（L7）
legend-col-muon-body = アプリケーションプロトコルが識別された接続（dns、tls、quic…）は、外側のバレルのジェット角にプロトコル名付きのヒットを残します。
legend-col-trigger-title = TRIGGER
legend-col-trigger-body = 注目イベント：新しいサーバー名（SNI）、新しいファイル、異常。接続の角度に赤いマークとテキストが 4 秒表示され、その飛跡は明るく描かれます。
legend-col-layers-title = 検出器の枠
legend-col-layers-body = 静的：飛跡検出器の輪（L2/L3）、カロリメータ（L4）、八角形のミューオンバレル（L7）、ビーム軸。パケットがなければ何も動きません。
legend-col-sampling-title = 飛跡 1:N
legend-col-sampling-body = 描画できるより多くのパケットがあるときは、対象パケットの N 個に 1 個が飛跡になります（常に同じ規則）。N はパケットと飛跡の総比率です。

hud-sound-shown = 音 1:{ $n }
demo-phase-evening = 夕方・静か
demo-phase-stream = ストリーミング
demo-phase-calm = 静か
demo-phase-port-scan = ポートスキャン
demo-phase-music = 音楽
demo-phase-update = ファームウェア更新
demo-phase-new-device = 新しいデバイス
demo-phase-arp-spoof = ARPスプーフィング
demo-phase-rogue-dhcp = 不正DHCP
demo-phase-dns-tunnel = DNSトンネリング
demo-phase-llmnr = LLMNRポイズニング
demo-phase-backup = バックアップ
demo-phase-night = 夜・静か

legend-labels-title = ラベル
legend-labels-body = すべてのシーンが同じスタイルでラベルを表示します。暗い半透明の角丸背景の上の文字です。対象から離れて置かれたラベルは細い線で対象とつながります。ラベル同士や HUD とは決して重なりません。場所がなければ最も活動の少ないラベルが省かれます。
legend-camera-title = カメラのフレーミング
legend-camera-body = 3Dシーンではカメラが現在の内容をパネルに収めます。内容が変わったとき（ホスト・枝・鳥の出現や消失）だけ滑らかに動き、その後止まります。勝手に動くことはありません。ドラッグで回転、ホイールで追加ズーム、Rで戻ります。

## ユグドラシル（シーン 6）

scene-yggdrasil = ユグドラシル
legend-section-yggdrasil = ユグドラシル（DNS の木）
yg-root = リゾルバ
yg-nx = NXDOMAIN
yg-empty = 空の応答
yg-error = エラー
yg-unanswered = 応答なし
yg-ttl = TTL { $s } 秒
yg-tunnel = DNS トンネルのように見えます
yg-tunnel-client = クライアント { $client }
yg-no-plain = 直近 { $s } 秒間に平文の DNS はありません
yg-encrypted-note = DNS over HTTPS / TLS は暗号化されており表示できません
yg-encrypted = 暗号化 DNS フロー（DoH / DoT）：{ $n }
yg-status = 名前 { $names } · 問い合わせ { $rate }/分 · NXDOMAIN { $nx } · パルス 1:{ $n } · 葉 1:{ $ln }
legend-yg-root-title = 根 = リゾルバ
legend-yg-root-body = プローブが見たすべての DNS・mDNS・LLMNR の問い合わせはここから始まります。大きさは直近 5 分の問い合わせ数で増えます。1 分間平文の DNS がないと、根元にその旨が表示されます。DNS over HTTPS / TLS は暗号化されており表示できません。暗号化 DNS フロー（DoT、既知のリゾルバーへの DoH）の数も示されます。
legend-yg-branch-title = 枝 = 名前の一部
legend-yg-branch-body = api.github.com の問い合わせで 根 → com → github.com → api.github.com が伸びます。実際の問い合わせのない枝はありません。太さ = 直近 5 分にその枝の名前へ来た問い合わせ数（対数）。新しい枝は 1 秒で伸びます。
legend-yg-leaf-title = 緑の葉 = 応答のあった名前
legend-yg-leaf-body = レコード付きの応答を受けた名前です。葉の大きさ = 直近 5 分のこの名前への問い合わせ数。応答が届くと葉が光ります。
legend-yg-pending-title = 白いつぼみ = 応答待ち、灰色のつぼみ = 応答なし
legend-yg-pending-body = 白いつぼみはまだ応答を待っている問い合わせです。5 秒以内に応答がなければ灰色になります。
legend-yg-nx-title = 赤い輪 = NXDOMAIN
legend-yg-nx-body = リゾルバがその名前は存在しないと答えました。打ち間違い、自動の問い合わせ（wpad、isatap）、または一見の価値がある作り物の名前です。
legend-yg-empty-title = 淡い輪 = 空の応答、オレンジの輪 = エラー
legend-yg-empty-body = 淡い輪：名前は存在するが、求めた種類のレコードがない（NODATA、多くは IPv6）。オレンジ：リゾルバが失敗または拒否（SERVFAIL、REFUSED など）。
legend-yg-ttl-title = 黄色い葉、落ちる葉 = TTL
legend-yg-ttl-body = 応答は TTL の間有効です。最後の 5 分の 1 で葉が黄色くなり、切れると落ちます。否定応答と応答なしの葉は最後の問い合わせの 1 分後に落ちます。葉のない枝は最後の葉とともに消えます。
legend-yg-graft-title = 水色の破線の弧 = CNAME の接ぎ木
legend-yg-graft-body = 名前は別名です。その先の名前は木の本来の場所（多くは CDN）に伸び、接ぎ木が両者を結びます。別名はチェーンで最も短いレコードの間だけ生きます。
legend-yg-pulse-title = 光のパルス = 問い合わせ
legend-yg-pulse-body = 問い合わせごとに、根から枝を上って葉までパルスが走ります。
legend-yg-tunnel-title = 赤い枝 = DNS トンネルのように見える
legend-yg-tunnel-body = 1 台のクライアントがこのドメインの下に、多数の異なる長い符号化風の名前、または大量のデータを送っていることを Watcher が測定しました。枝とその下のすべての名前は、最後の通知から 60 秒間赤くなります。ラベルはドメインとクライアントを示し、個々の名前には付きません。トンネルのように見えるだけで、証拠ではありません。判定するのは平文の DNS だけです。DNS over HTTPS / TLS（DoH、DoT）は暗号化されており対象外です。
legend-yg-labels-title = ラベル
legend-yg-labels-body = リゾルバ、トップレベルドメイン、問い合わせの多い名前（パネルが大きいほど多く）、さらに選択中・新規・NXDOMAIN の名前を、状態または残り TTL とともに表示します。ステルスでは非表示、プロモでは架空の値。
legend-yg-sampling-title = パルス 1:N、葉 1:N
legend-yg-sampling-body = パルスで表せる以上の問い合わせがあるときは N 件ごとに 1 つ、葉が 2 500 を超えると名前順で N 枚ごとに 1 枚を描きます（常に同じ規則）。

## 群れ（シーン 7）

scene-flocks = 群れ
legend-section-flocks = 群れ
fl-lan = LAN
fl-nest = { $class } · { $n }
fl-predator = 捕食者（異常）
fl-pps = { $pps } パケット/秒
fl-status = 鳥 { $birds } · 群れ { $flocks } · 捕食者 { $predators } · 鳥 1:{ $n }
legend-fl-bird-title = 鳥 = 1 つのアクティブな接続
legend-fl-bird-body = 直近 15 秒にパケットのあった接続はすべて鳥です。大きさ = 接続のバイト数（対数）、色 = 通信の種類。
legend-fl-speed-title = 飛ぶ速さ = 毎秒のパケット数
legend-fl-speed-body = 直近 2 秒の接続の毎秒パケット数。パケットのない接続はその場に浮かびます。データがなければ何も動きません。
legend-fl-flock-title = 群れと巣 = 通信の種類
legend-fl-flock-body = 同じ種類の接続は巣のまわりに集まります。巣を回り（向きと距離は接続そのものから決まる）、群れの中心と向きに従い、隣とは間隔を保ちます。決まった規則で、偶然はありません。
legend-fl-takeoff-title = 離陸：中央の LAN または外縁
legend-fl-takeoff-body = こちら側から開いた接続は中央の LAN の輪から飛び立ち、相手側から開いた接続は外縁から飛んできます。 どちらの場合も 2.5 秒で巣のそばの自分の位置まで飛びます（新しい接続への反応）。その後はパケットだけが鳥を動かします。
legend-fl-landing-title = 着地 = 接続の終了
legend-fl-landing-body = FIN か RST の後、またはパケットなしで 15 秒たつと、鳥は 2 秒で地面に降りて消えます。
legend-fl-predator-title = 赤い捕食者 = 異常
legend-fl-predator-body = 検出器が印を付けたパケット（ポートスキャン、新しい機器）は攻撃元ホストごとに 1 羽の捕食者になります。印の付いたパケットに合わせてのみ最寄りの群れへ動き、破線の円の中の鳥はその活発さに応じた速さで散ります。最後の印付きパケットの 10 秒後に消えます。
legend-fl-labels-title = ラベル
legend-fl-labels-body = LAN、種類と鳥の数を示す各巣、攻撃元アドレス付きの捕食者、名前またはアドレスと毎秒パケット数を示す最も速い鳥。ステルスでは非表示、プロモでは架空の値。
legend-fl-sampling-title = 鳥 1:N
legend-fl-sampling-body = アクティブな接続が 2 000 を超えると、（固定の順序で）N 件ごとに 1 つの接続が鳥になります。
scene-topology = トポロジーマップ
legend-section-topology = トポロジーマップ
topo-status = LAN { $lan } · インターネット { $internet } · アイドル { $idle } · フロー { $flows } · { $by } 別 · ホスト 1:{ $n }
topo-by-provider = プロバイダ（AS）
topo-by-owner = 所有者
topo-by-tld = トップレベルドメイン
topo-lan = LAN
topo-internet = インターネット
topo-gateway = ゲートウェイ
topo-subnet = { $subnet } · { $n } 台
topo-subnet-behind = { $subnet } · ゲートウェイの先 · { $n } 台
topo-no-address = アドレス未取得 · { $n }
topo-switch = スイッチ（{ $proto }）
topo-port = ポート { $port }
topo-multicast = マルチキャスト / ブロードキャスト
topo-group = { $name } · { $n }
topo-group-unknown = 不明
topo-demo-data = デモデータ
topo-alert = 異常の発生源
topo-new-device = 新しい機器
topo-returned = 不在の後に復帰
topo-last-seen = 最終確認 { $ago } 前
legend-topo-table-title = テーブル：LAN とインターネット
legend-topo-table-body = キャプチャが見たすべてのホストを上から見た地図です。左半分がローカルネットワーク、右半分がインターネット、その間にゲートウェイ。何も消えません。ホストは静かになっても地図に残ります。
legend-topo-gateway-title = ゲートウェイ
legend-topo-gateway-body = インターネットへの通信を運ぶ MAC アドレスの機器（ルーター）。そのサブネットの中心で、インターネットへのフローはここを通ります。ミラーポートでは推定され（MAC の先のサブネット外アドレス数、DHCP ルーターオプション、ARP）、その旨が表示されます。他のゲートウェイはその場所に表示されます。--gateway で指定できます。ラベルはルーティングテーブルのゲートウェイアドレスとその機器自身の MAC で、その先のホストのアドレスにはなりません。
legend-topo-lan-host-title = LAN の機器
legend-topo-lan-host-body = ローカルネットワークの機器。あなたが付けた名前（情報カードで N）、mDNS / DHCP で告知されたホスト名、ネットワークカードのメーカー、なければアドレスで表示します。クリックで情報カードを開きます。
legend-topo-subnet-title = サブネット
legend-topo-subnet-body = 機器はサブネット（IPv4 /24、IPv6 /64）ごとにまとめられます。ゲートウェイのサブネットはその周りの弧に、他のサブネットは独自の輪に、アドレス順に並びます。ゲートウェイ経由で到達するプライベートサブネットは「ゲートウェイの先」と表示される独自のグループです。そのホストはルーターの MAC で届くため、アドレスで表示されます。
legend-topo-switch-title = スイッチ
legend-topo-switch-body = 四角い枠：自ら告知したスイッチ（LLDP、CDP、STP BPDU）。名前とポートを告知した場合は表示します。スイッチを通信から推測することはありません。
legend-topo-net-host-title = インターネットのホスト
legend-topo-net-host-body = パブリックアドレスを持つ遠隔ホスト。見えたサーバー名（TLS SNI、DNS）、なければアドレスで表示します。
legend-topo-provider-title = プロバイダ別（O）
legend-topo-provider-body = インターネットのホストを自律システム（アドレスを広告するプロバイダや組織）ごとにまとめます。Bitfrost に同梱したオフライン表：DB-IP.com の IP→ASN データ、CC BY 4.0、2026-12 版。キー O でプロバイダ → 所有者 → トップレベルドメインを切り替えます。
legend-topo-demo-providers-title = デモ用プロバイダー（デモデータ）
legend-topo-demo-providers-body = デモは実在のプロバイダーに属さないドキュメント用アドレスを使います。デモソースのときだけ、プロバイダー別グループを見せるために架空のプロバイダー（ドキュメント用に予約されたAS番号）を割り当て、そのグループと情報カードの行に「デモデータ」と表示します。ライブキャプチャと再生では実際のIP→ASNスナップショットだけを使います。
legend-topo-owner-title = 所有者別（O）
legend-topo-owner-body = サーバー名を運用する組織ごとにまとめます。名前の接尾辞を手作業で整理した表によります（例：*.googlevideo.com → Google）。組織自身が運用するドメインのみ載せています。
legend-topo-tld-title = トップレベルドメイン別（O）
legend-topo-tld-body = サーバー名の最後の部分でまとめます：.cz、.com、.eu、…
legend-topo-unknown-title = 不明グループ
legend-topo-unknown-body = 破線の円：現在のキーのデータ源がないホスト（表に AS がない、サーバー名がない、所有者が載っていない）。グループを推測することはありません。
legend-topo-multicast-title = マルチキャスト / ブロードキャスト
legend-topo-multicast-body = グループアドレス（mDNS、SSDP、DHCP、ブロードキャスト）はゲートウェイの後ろに並ぶ輪です。そこへの通信は破線で、実線のユニキャストの辺と区別されます。
legend-topo-edge-title = 辺 = フロー
legend-topo-edge-body = 2 つのホストの実際の接続。太いほど毎秒のバイト数が多く（対数）、色は通信の種類です。フローが終わると（FIN / RST、または 15 秒パケットなし）消えていきますが、ホストは残ります。
legend-topo-idle-title = アイドルのホスト
legend-topo-idle-body = 30 秒パケットのないホストは暗くなり、ラベルに最終確認時刻が出ます。
legend-topo-alert-title = 異常の発生源
legend-topo-alert-body = 赤く脈打つ輪：異常の証拠が示す機器（スキャナ、ARP 汚染者、不正な DHCP サーバー、暗号化されていないログインのクライアントなど）。異常パネルと同じです。
legend-topo-new-title = 新しい機器
legend-topo-new-body = 12 秒間点滅する黄色い枠：Watcher が知らない機器を見ました。
legend-topo-returned-title = 不在の後に復帰
legend-topo-returned-body = オレンジの輪：既知の機器が長い不在の後に戻りました（復帰の通知）。
legend-topo-layout-title = 固定レイアウト
legend-topo-layout-body = 位置は固定の規則に従います（輪の上はアドレス順、グループはキーのハッシュで配置）。ホストが増えると他のホストは新しい位置へ滑らかに移ります。ランダムな動きはありません。
legend-topo-labels-title = ラベル
legend-topo-labels-body = まず異常の発生源、新しい機器、選択中のホスト、ゲートウェイ、サブネット、スイッチ、大きなグループ。その後に最も活発なホストと最近静かになったホスト。
legend-topo-sampling-title = サンプリング 1:N
legend-topo-sampling-body = ホストが 4 096 を超えると N 個ごとに 1 つ（固定順）を描画し、フローが 4 000 を超えると N 個ごとに 1 つを描画します。

## Watcher: anomaly detectors (SPEC 2.7), their rules and evidence

w-arp-spoof = ARP なりすまし
w-rogue-dhcp = 不正 DHCP
w-rogue-ra = 不正なルーター広告
w-llmnr-poison = 名前の汚染
w-mac-flood = MAC フラッド
w-syn-flood = SYN フラッド
w-rst-storm = RST ストーム
w-foreign-dns = 外部 DNS
w-looks-like-dns-tunnel = DNS トンネルのように見えます
w-password-unencrypted = パスワードが暗号化されずに送信されました
w-gateway-is-now = ゲートウェイが移った先:
w-is-now = 移った先:
w-answers = 応答した名前:
w-arp-reply = 要求への応答
w-arp-unsolicited-reply = 要求のない応答
w-arp-gratuitous = 自発的な通知
w-arp-request = 要求
w-back-after = が戻りました。不在
w-randomized-mac = ランダム MAC
w-possibly = もしかすると
watch-det-port-scan = ポートスキャン
watch-det-new-device = 新しい機器
watch-det-arp-spoof = ARP なりすまし
watch-det-rogue-dhcp = 不正な DHCP サーバー
watch-det-rogue-ra = 不正な IPv6 ルーター広告
watch-det-llmnr-poison = LLMNR / NetBIOS / mDNS 汚染
watch-det-mac-flood = MAC フラッド
watch-det-syn-flood = SYN フラッド
watch-det-rst-storm = RST ストーム
watch-det-foreign-dns = 外部の DNS リゾルバー
watch-det-dns-tunnel = DNS トンネルの疑い
watch-det-cleartext-login = 暗号化されていないログイン
watch-det-return = 機器の復帰
watch-sev-info = 情報
watch-sev-warn = 警告
watch-sev-alert = 警報
watch-sev-notice = お知らせ
watch-rule-port-scan = 1 つのアドレスが数秒以内に、ある宛先の多数の異なるポートへ接続試行（SYN のみ）を送りました。
watch-rule-new-device = Bitfrost がネットワークを学習していた間に見ていない（既知の機器リストにもない）ネットワークカードが、2 つ以上のフレームを送りました。
watch-rule-arp-gateway = ある機器が、本物のゲートウェイがまだ動作中なのに、自分の MAC でゲートウェイの IP アドレスを名乗っています。それを信じた機器はインターネット通信をその機器経由で送ります（中間者攻撃）。
watch-rule-arp-conflict = 元の持ち主がまだ動作中なのに、2 つのネットワークカードが同じ IP アドレスを名乗っています（アドレスの競合か ARP なりすまし）。
watch-rule-dhcp-rogue-server = 設定にも既知にもない DHCP サーバーがアドレスを提供しています。その提供を受け入れた機器は、そのゲートウェイと DNS サーバーを使います。
watch-rule-dhcp-options-changed = 既知の DHCP サーバーが、以前とは異なるゲートウェイまたは DNS サーバーを突然配り始めました。
watch-rule-ra-rogue-router = 未知の機器が IPv6 ルーターとして名乗り出ています。機器が IPv6 通信をそれ経由で送る可能性があります。
watch-rule-ra-spoofed = 誰かが既知のルーターのアドレスで、別の MAC からルーター広告を送っています（有効期間 0 なら本物のルーターが外されます）。
watch-rule-ra-lifetime-zero = 未知の機器が有効期間 0 のルーター広告を送っていますが、プレフィックスや DNS サーバーを含んでいます。ルーターでもないのに機器を設定しています。
watch-rule-ra-prefix-changed = 既知の IPv6 ルーターが以前とは異なるプレフィックスを広告しています。
watch-rule-ra-rdnss-changed = 既知の IPv6 ルーターが以前とは異なる DNS サーバーを広告しています。
watch-rule-name-owned-by-other = あるホストが、別のホストが通知した名前への問い合わせ（LLMNR、NetBIOS、mDNS）に自分のアドレスで応答しています。
watch-rule-name-not-own = あるホストが、自分のものではない名前への LLMNR または NetBIOS の問い合わせに自分のアドレスで応答しています（汚染ツールはすべての問い合わせに応答します）。
watch-rule-names-many = あるホストが 1 分以内に、複数の異なる名前への LLMNR または NetBIOS の問い合わせに自分のアドレスで応答しています。
watch-rule-mac-flood = 1 秒間に通常よりはるかに多くの新しいネットワークカードが現れました。スイッチのアドレス表があふれ、通信が全ポートへ送られることがあります。
watch-rule-syn-flood = ある宛先が、完了しない接続試行（ハーフオープン SYN）を毎秒通常よりはるかに多く受けています。
watch-rule-rst-storm = ある宛先が、接続リセット（RST）を毎秒通常よりはるかに多く受けています。
watch-rule-foreign-dns = ある機器が、ネットワークで設定も広告もされていないリゾルバーへ DNS 問い合わせを送っています（固定のリゾルバー、またはネットワークのフィルターを回避する DNS）。
watch-rule-dns-tunnel = DNS トンネルのように見えます：2 分以内に 1 台のクライアントが 1 つのドメインの下で、4 つの疑わしい特徴のうち 3 つ以上を示しました（多数の異なる名前、長い符号化風の名前、TXT / NULL / CNAME 中心の問い合わせ、大量のデータ）。1 つの特徴だけでは警告しません。見えるのは平文の DNS だけで、DoH や DoT は見えません。
watch-rule-cleartext-login = ログインが暗号化なしで送信されました（FTP、POP3、IMAP、SMTP、Telnet、HTTP Basic）。経路上の誰でもパスワードを読めます。Bitfrost はパスワードが送信された事実だけを記録し、パスワードもユーザー名も保存しません。
watch-rule-device-returned = 既知の機器が、設定時間（watch.return.absent_after、既定 2 時間）より長く沈黙した後に再びフレームを送信しました。不在の後に再び現れた既知の MAC は、ネットワーク外から戻った機器か、複製された MAC の可能性があります。
watch-field-mac = MAC
watch-field-ip = IP アドレス
watch-field-peak-rate = 最大レート
watch-field-baseline = 通常のレート
watch-field-sample-mac = MAC の例
watch-field-claimed-ip = 名乗られたアドレス
watch-field-claiming-mac = 名乗った機器
watch-field-owner-mac = 本来の持ち主
watch-field-victim-mac = 送信先
watch-field-arp-message = ARP メッセージ
watch-field-server = サーバー
watch-field-server-mac = サーバーの MAC
watch-field-router-option = 提供されたゲートウェイ
watch-field-dns-option = 提供された DNS
watch-field-learned-router = 既知のゲートウェイ
watch-field-learned-dns = 既知の DNS
watch-field-trusted-server = 既知のサーバー
watch-field-offered-ip = 提供されたアドレス
watch-field-client-mac = クライアント
watch-field-router = ルーター
watch-field-router-mac = ルーターの MAC
watch-field-router-lifetime = ルーター有効期間（秒）
watch-field-prefix = プレフィックス
watch-field-prefix-length = プレフィックス長
watch-field-rdnss = DNS サーバー（RDNSS）
watch-field-trusted-mac = 既知のルーターの MAC
watch-field-responder = 応答者
watch-field-responder-mac = 応答者の MAC
watch-field-protocol = プロトコル
watch-field-asked-by = 問い合わせ元
watch-field-name-owner = 名前の持ち主
watch-field-own-name = 自分の名前
watch-field-name = 名前
watch-field-target = 宛先
watch-field-port = ポート
watch-field-sources = 送信元（概数）
watch-field-device = 機器
watch-field-device-mac = 機器の MAC
watch-field-resolver = リゾルバー
watch-field-expected-resolver = 想定のリゾルバー
watch-field-scanner = スキャン元
watch-field-scanner-mac = スキャン元の MAC
watch-field-ports = ポート数
watch-field-window-s = 時間窓（秒）
watch-field-client = クライアント
watch-field-domain = ドメイン
watch-field-unique-names = 異なる名前の数
watch-field-bytes = 運ばれたバイト数
watch-field-encoded-names = 符号化風の名前
watch-field-data-questions = TXT / NULL / CNAME の問い合わせ
watch-field-away = 不在時間
card-title-anomaly = 異常
card-anomaly = 異常
card-detector = 検出器
card-severity = 重大度
card-rule = ルール
card-seen = 観測
card-seen-value = 最初 { $first }、最後 { $last }（期間 { $span }）
card-anomaly-packets = パケット
card-anomaly-packets-value = { $packets } パケット、{ $times } 回
