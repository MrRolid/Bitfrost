# Bitfrost UI texts – Simplified Chinese (machine translation, to be reviewed)
# Every other file must have exactly the same message ids.
# Keys (F1, P, …) are not translated; only their descriptions.

## Language names (shown in the help overlay and when switching with F2)

lang-name-en = English
lang-name-cs = Čeština
lang-name-ja = 日本語
lang-name-de = Deutsch
lang-name-zh-CN = 简体中文
lang-name-es = Español
hud-lang-switched = 语言:{ $lang }

## HUD

hud-net-line = 网络 { $pps } pps { $mbit } Mbit/s   磁盘 { $iops } IOPS { $mbs } MB/s
hud-bar-net = 网络
hud-bar-disk = 磁盘
hud-anomalies = !! 异常
hud-demo = DEMO
hud-promo = PROMO
hud-privacy = 隐私:{ $level }
hud-shown = 显示 1:{ $n }
hud-shown-ctrl = (SYN/FIN 1:{ $ctrl })
hud-frozen = 已冻结
hud-corner-hint = ? = 帮助   L = 图例
hud-kiosk = KIOSK · { $scene } · { $why }
kiosk-why-rotation = 轮换
kiosk-why-key = 按键选择
kiosk-why-anomaly = 异常：{ $detector }
kiosk-cam-overview = 全景
kiosk-cam-new-device = 跟随：新设备
kiosk-cam-busiest = 跟随：流量最大的流
kiosk-cam-anomaly = 跟随：来源 – { $detector }
kiosk-quiet = 静默时段
state-on = 开
state-off = 关

privacy-lab = 实验室
privacy-office = 办公室
privacy-stealth = 隐身
privacy-promo = 宣传

audio-muted = 声音:静音
audio-quiet = 声音:静音（静默时段）
audio-volume = 声音 { $vol } %
audio-no-device = 声音:无设备
audio-error = 声音:设备错误
audio-unsupported = 声音:不支持

## F3 performance overlay

overlay-fps = fps { $fps }   cpu { $cpu } ms   gpu { $gpu }
overlay-events = 事件/秒 { $events }   丢弃 { $dropped }   每帧取自环形缓冲 { $drained }
overlay-kernel = 内核丢弃 { $kernel }
overlay-particles = 粒子 { $particles }   雨滴 { $drops }  图形 { $shapes }  火花 { $sparks }
overlay-flows = 连接流 { $flows }   字符串/秒 { $strings }   丢弃生成 { $spawns }
overlay-adapter = 适配器 { $adapter }
overlay-post = 泛光 { $bloom }  拖尾 { $trails }  扫描线 { $scan }  CRT { $crt }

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

w-to-us = 发往本机
w-from-us = 来自本机
w-share = 共享
w-encrypted = 已加密
w-opens = 打开
w-negotiated = 已协商
w-looking-for = 正在查找
w-registers = 注册
w-releases = 释放
w-empty = 空
w-service = 服务
w-leaving = 离开
w-reply = 回复
w-wants = 请求
w-no-sni = 无 SNI
w-port-scan = 端口扫描
w-ports = 端口
w-new-unknown-mac = 新的未知 MAC

## Traffic classes: short label (HUD bars) and description (legend)

class-plain = 明文
class-tls = tls
class-quic = quic
class-vpn = vpn
class-ssh = ssh
class-media = 媒体
class-hi-ent = 高熵
class-bcast = 广播
class-icmp = icmp
class-disk-r = 磁盘读
class-disk-w = 磁盘写
class-anom = 异常

class-desc-plain = 未加密的数据,途中任何人都能读取(HTTP、DNS、FTP、纯文本)。
class-desc-tls = 加密的网页和应用流量(HTTPS 及其他 TLS 连接)。
class-desc-quic = 通过 QUIC(HTTP/3)传输的加密网页流量,浏览器和视频服务常用。
class-desc-vpn = 隧道(WireGuard、IPsec、OpenVPN):流量被整体包裹并加密。
class-desc-ssh = 通过 SSH 进行的远程终端和文件复制(已加密)。
class-desc-media = 媒体和压缩数据:视频、图片、压缩包。
class-desc-hi-ent = 看起来随机的未知数据——很可能经过加密或压缩。
class-desc-bcast = 发给本地网络中所有设备的消息(ARP、mDNS、DHCP、设备发现)。
class-desc-icmp = 网络控制消息,例如 ping 和"目标不可达"。
class-desc-disk-r = 从磁盘读取的数据。
class-desc-disk-w = 写入磁盘的数据。
class-desc-anom = Watcher 发现的值得留意的异常（端口扫描、新设备、ARP 欺骗、非法 DHCP 等）。

## Help overlay (? or F1)

help-title = 按键
help-close = ? / F1 / Esc 关闭帮助
help-group-view = 视图
help-group-privacy = 隐私
help-group-effects = 画面效果
help-group-sound = 声音
help-group-app = 应用程序
help-key-fullscreen = 全屏
help-key-hud = 显示或隐藏 HUD(包括角落的提示)
help-key-overlay = 性能叠加层
help-key-labels = 在图形旁显示地址标签
help-key-legend = 图例:画面中每个物体的含义
help-key-help = 本帮助
help-key-language = 切换语言({ $lang })
help-key-layout = 面板布局：1、2、1+2、2x2、3x3
help-key-privacy = 隐私级别:lab / office / stealth / promo(当前 { $level })
help-key-freeze = 子弹时间：冻结所有面板，镜头绕着凝固的瞬间旋转
help-key-bloom = 泛光(辉光)
help-key-trails = 拖尾
help-key-scanlines = 扫描线
help-key-crt = CRT 屏幕弯曲和色彩边纹
help-key-sound = 声音开/关（启动时开启，--mute 以静音启动）
help-key-volume = 音量
help-key-screenshot = 截图(PNG)
help-key-menu = 启动菜单（Esc：在关闭卡片或叠加层之后）
help-key-quit = 退出

## Legend (L)

legend-title = 图例 – { $scene }
legend-close = L / Esc 关闭图例
legend-section-rain = 数据雨
legend-section-shapes = 数据包形状
legend-section-colors = 颜色——流量类型
legend-section-hud = 面板和标记
scene-rain = 数据雨

legend-rain-column-title = 列
legend-rain-column-body = 每一列对应一个连接(即一个"流":两个程序之间的一次对话)。同一个连接始终使用同一列。连接结束后,该列便安静下来。
legend-rain-drop-title = 下落的雨滴
legend-rain-drop-body = 某个连接刚刚到达的数据包。雨滴越快 = 每秒数据越多;拖尾越长 = 自上一滴以来的数据包越多;越亮 = 字节越多。颜色 = 流量类型。
legend-rain-glyph-text-title = 可读字母
legend-rain-glyph-text-body = 未加密数据的实际字节,以文字形式显示(网页、名称、命令)。
legend-rain-glyph-hex-title = 十六进制数字
legend-rain-glyph-hex-body = 二进制数据或仅有数据包头,每个字节用两位数字表示。
legend-rain-glyph-kana-title = 片假名
legend-rain-glyph-kana-body = 加密或看似随机的数据:对旁观者来说这些字节毫无意义,所以用片假名来绘制。只有新数据包到来时字符才会变化。
legend-rain-text-drop-title = 下落的词语
legend-rain-text-drop-body = 在流量中识别出的名称(网址、文件名、设备名)会作为可读的词语落下。较长的词语落得稍快一些,以便阅读。
legend-rain-white-head-title = 白色头部
legend-rain-white-head-body = 当数据是未加密的纯文本时,雨滴的第一个字符显示为白色。
legend-rain-shape-cube-solid-title = 实心立方体
legend-rain-shape-cube-solid-body = TCP 数据包(可靠连接)。大小 = 数据包长度,速度 = 连接吞吐量,旋转 = 每秒数据包数。从上方来 = 接收,从下方来 = 发送。
legend-rain-shape-cube-wire-title = 线框立方体
legend-rain-shape-cube-wire-body = 正在建立新的 TCP 连接(SYN)。只在连接开始时出现一次。
legend-rain-shape-sphere-title = 球体
legend-rain-shape-sphere-body = UDP 数据包(无需连接的快速消息),例如 DNS 域名查询。大小、速度和旋转的含义与立方体相同。
legend-rain-shape-needle-title = 针
legend-rain-shape-needle-body = QUIC 数据包(现代加密网页,HTTP/3)。指向其行进方向,并绕自身轴线旋转。
legend-rain-shape-crystal-title = 水晶
legend-rain-shape-crystal-body = TLS 数据包(加密连接)。连接持续越久,水晶的面就越多(4、6、8、12)。
legend-rain-shape-hex-title = 六边形
legend-rain-shape-hex-body = VPN 隧道数据包:六边形吞下一个小球——表示隐藏在隧道内的其他流量。
legend-rain-shape-ring-title = 圆环
legend-rain-shape-ring-body = ICMP 消息,例如 ping。请求向外扩展,回复向内收缩,错误快速扩展。大小 = 消息长度,位置 = 通信的两台计算机。
legend-rain-fin-title = 解体的立方体
legend-rain-fin-body = TCP 连接正常关闭(FIN):立方体缩小并化为火花。火花越多 = 该连接传输的数据包越多,火花越快 = 数据越多。
legend-rain-rst-title = 红色闪光
legend-rain-rst-body = TCP 连接被突然中断(RST):伴随火花的红色闪光。
legend-rain-wave-title = 横穿屏幕的波
legend-rain-wave-body = 发往整个本地网络的广播(例如 ARP:"谁拥有这个地址?")。波越高 = 最近一秒内的广播越多。
legend-rain-glitch-title = 故障效果
legend-rain-glitch-body = 检测到警报级异常（例如网关的 ARP 欺骗或非法 DHCP 服务器）时，画面会撕裂出红色条纹。警告和信息不会撕裂画面；约半秒后消失。
legend-rain-labels-title = 地址标签(I)
legend-rain-labels-body = 显示在最繁忙连接的图形旁边:远程地址(每行一个数字)、端口和协议,以及识别出的名称。
legend-rain-ticker-title = 滚动信息(左下)
legend-rain-ticker-body = 在流量中识别出的名称和消息,按到达顺序逐字打出:域名查询、网址、文件、设备。左侧的标签表示信息来源。
legend-rain-bars-title = 类型条(左上)
legend-rain-bars-body = 最近几秒字节中各类流量所占的比例,网络和磁盘分开显示,上方显示每秒数据包数和数据量。
legend-rain-anomaly-panel-title = 异常面板(右下)
legend-rain-anomaly-panel-body = 每个异常一行：距启动的时间、严重程度（○ 信息、◆ 提示、● 警告、▲ 警报）、发生了什么，重复时显示 ×N。警报后面板会放大几秒。点击一行（或面板）可查看证据。
legend-rain-notice-title = 提示（橙色 ◆）
legend-rain-notice-body = 介于信息和警告之间：一个已知设备在长时间离开后回来了（“手机 回来了，离开 2 h 14 min”）。这与安全相关：可能是被克隆的 MAC，或从网络外部返回的设备。它显示在异常面板和事件日志中，伴有柔和的铃声，没有警报，也没有画面撕裂。时间由配置中的 [watch.return] 设定。
legend-rain-sampling-title = 显示 1:N
legend-rain-sampling-body = 当数据包多到无法全部绘制时,只有每第 N 个数据包会获得形状(规则始终相同,绝不随机)。雨滴永远不会被抽稀。
legend-rain-demo-title = DEMO
legend-rain-demo-body = 数据来自内置生成器，而非真实网络。home 配置（默认）循环播放约十分钟的时间线；徽章显示当前阶段，例如“DEMO · 端口扫描”。模拟的攻击只是普通数据包，必须由检测器自行发现。
legend-quality-title = 画质预设
legend-quality-body = 低、中、高或极高。更高的预设显示更多真实数据（更低的采样比、更长的三元组历史）并绘制得更清晰（全分辨率、泛光；极高以 1.5 倍绘制后缩小）；任何预设都不添加没有数据的效果。默认根据启动时测得的 GPU 时间选择，帧率持续低于 30 fps 时降低一级，徽章会显示“已降低”。可在设置中固定预设。
legend-kiosk-title = KIOSK
legend-kiosk-body = 用于大厅屏幕的信息亭模式（--kiosk）：当前显示的场景及其被选中的原因。“轮换” = 停留时间结束后列表中的下一个场景（[kiosk] playlist、dwell；没有相应数据的场景会被跳过）；“异常：…” = 检测器的警告或警报切换到突出显示其来源的场景，并至少停留 anomaly_hold 秒。不会随机选择；没有数据时画面保持静止。
legend-kiosk-camera-title = 导演镜头
legend-kiosk-camera-body = 仅限信息亭模式（[kiosk] director_camera）：在 3D 场景中，镜头只移向真实的对象——当前异常的来源、新设备，或最近 10 秒中至少承载四分之一字节的流量最大的流。没有这些时镜头停在全景并保持静止。移动缓慢，每个对象至少保持 12 秒（异常来源 20 秒）。信息亭徽章显示镜头跟随的对象（“跟随：…”、“全景”）；场景中未绘制的对象会使镜头停在全景。
legend-quiet-title = 静默时段
legend-quiet-body = 屏幕保护，而非数据：在信息亭模式下，静默时段内（[kiosk] quiet_hours，本地时间，默认 22:00–07:00）整个画面调暗到 quiet_brightness，声音静音；徽章显示“静默时段”。异常仍会显示，并在其保持时间内恢复正常亮度，之后屏幕再次变暗。
legend-burnin-title = 防烧屏
legend-burnin-body = 屏幕保护，而非数据：在信息亭模式下，整个 HUD 每 3 分钟沿一个缓慢的环移动几个像素（每周期 27 分钟），10 分钟内文字未变的 HUD 框会略微变暗，直到内容变化。用于保护连续运行数天的屏幕；它不表示任何网络信息。
legend-rain-promo-title = PROMO
legend-rain-promo-body = 用于视频的宣传模式:地址、设备名和文件名会被替换为逼真的假值。同一个真实值总是对应同一个假值。

## 面板与布局（M3）

help-group-panels = 面板
help-key-panel = 下一个面板（L、?、S、1–8 和 V 作用于当前面板）
help-key-zoom = 当前面板全屏／还原
help-key-source = 当前面板的数据源：全部，然后逐个数据源
help-key-scene = 活动面板的场景：1 雨，2 瀑布，3 三元组立方体，4 天象仪，5 碰撞探测器，6 尤克特拉希尔（DNS 树），7 鸟群，8 拓扑地图
help-key-filter = 三元组立方体筛选：全部／文本／加密／压缩／单个流
help-key-split = 三元组立方体：一个立方体 / 局域网和互联网并排
help-key-group = 拓扑地图：按提供商 / 所有者 / 顶级域对互联网一侧分组
help-mouse-click = 点击
help-mouse-drag = 拖动、滚轮
help-key-click = 光标下对象或异常行的信息卡（Esc 关闭）
help-key-name = 为打开的信息卡中的局域网设备命名（Enter 保存，Esc 取消）
help-key-drag = 旋转和缩放 3D 面板的镜头
panel-title = { $n } · { $scene } · { $source }
panel-source-all = 全部数据源
panel-source-missing = { $source }（未运行）
scene-waterfall = 瀑布
scene-trigram = 三元组立方体
toast-layout = 布局 { $layout }
toast-layout-reloaded = 已从配置重新加载布局：{ $layout }
toast-layout-error = 配置错误 – 布局保持不变（见日志）
toast-source = 数据源：{ $source }
toast-name-saved = 名称已保存
toast-name-session = 名称仅在本次运行中有效（仅在实时捕获时保存）
toast-name-removed = 名称已删除
toast-name-lan-only = 只能为本地网络中的设备命名
toast-scene = 场景：{ $scene }
toast-scene-later = 场景 { $n } 尚不可用
toast-filter = 筛选：{ $filter }
toast-filter-none = 筛选（V）属于三元组立方体（按键 3）
toast-split-on = 三元组立方体：局域网和互联网并排
toast-split-off = 三元组立方体：一个立方体
toast-topo-group = 拓扑地图：互联网按{ $by }分组
toast-split-none = 分屏视图（D）属于三元组立方体（按键 3）
toast-quality-lowered = 帧率低于 30 fps：画质降为 { $preset }
menu-tagline = 被动式网络可视化
menu-running = 运行中：{ $source }
menu-resume = 返回可视化
menu-resume-hint = 关闭菜单；{ $source } 继续运行（Esc、F10）。
menu-demo = 启动演示
menu-demo-hint = 来自内置生成器的合成流量：无需网络访问，也无需抓包权限。请选择家庭或办公室配置。
menu-profile-home = 家庭
menu-profile-home-hint = 镜像端口上的一个家庭：真实数据包经过真实分类器，十分钟的时间线中包含检测器必须自行发现的模拟攻击。
menu-profile-office = 办公室
menu-profile-office-hint = 一台繁忙的办公电脑：所有流量类别同时出现。
menu-live = 启动实时抓包
menu-live-hint = 被动观察真实的网络接口（不发送任何数据）。已预选默认路由所在的接口。
menu-live-unavailable = 实时抓包目前仅支持 Linux（演示和 pcap 回放在所有系统上可用）。
menu-live-none = 未找到网络接口。
menu-live-default = 默认路由
menu-replay = 回放 pcap 文件
menu-replay-hint = 按原始速度回放 pcap 或 pcapng 抓包文件。
menu-replay-path = 文件
menu-replay-path-empty = （按 Enter 输入路径）
menu-replay-path-hint = 按 Enter，输入 .pcap 或 .pcapng 文件的路径，再按 Enter。
menu-replay-start = 开始回放
menu-replay-found = 在此处和"下载"中找到：
menu-settings = 设置
menu-settings-hint = 语言、隐私、声音、画质、布局以及下次启动时的行为。立即保存。
menu-set-lang = 语言
menu-set-privacy = 隐私级别
menu-set-privacy-hint = lab 和 office 显示地址和名称，stealth 隐藏它们，promo 用虚构的替换（用于录屏）。
menu-set-scheme = 声音方案
menu-set-volume = 音量
menu-set-quality = 画质
menu-set-quality-hint = 更高的预设显示更多真实数据并绘制得更清晰。自动模式根据测得的 GPU 时间选择，低于 30 fps 时降低一级。
menu-quality-auto = 自动（{ $preset }）
menu-set-layout = 默认布局
menu-set-layout-hint = 屏幕上的面板：1、2、1+2、2x2 或 3x3（运行时按 G 切换）。
menu-set-start = 启动时
menu-set-start-hint = 不带命令启动时 Bitfrost 的行为：显示此菜单、启动演示、在默认路由接口上启动实时抓包，或用于大厅屏幕的信息亭模式（全屏实时抓包，无法抓包时运行演示，场景轮换）。
menu-start-menu = 显示菜单
menu-start-demo = 启动演示
menu-start-live = 启动实时抓包
menu-start-kiosk = 以信息亭模式启动
menu-detectors = 检测器
menu-detectors-hint = 打开或关闭各个检测器。立即生效，对正在运行的来源也是如此，并随设置一起保存。
menu-kiosk = 信息亭模式
menu-kiosk-hint = 大厅屏幕：哪些场景轮换、每个多久、导演镜头和静默时段。随设置一起保存；正在运行的信息亭会立即采用更改。
menu-kiosk-scene = 场景：{ $scene }
menu-kiosk-scene-hint = 是否参与轮换（数字是它在列表中的位置）。至少保留一个场景。
menu-kiosk-in = 参与轮换
menu-kiosk-out = 不参与轮换
menu-kiosk-seconds = { $s } 秒
menu-kiosk-dwell = 每个场景的时间
menu-kiosk-dwell-hint = 列表中每个场景停留多久，之后由下一个有内容可显示的场景接替。
menu-kiosk-hold = 异常保持
menu-kiosk-hold-hint = 新的异常会切换到显示其来源的场景，并至少保持这么久。
menu-kiosk-camera = 导演镜头
menu-kiosk-camera-hint = 在 3D 场景中，镜头缓慢移向异常来源、新设备或流量最大的流；没有突出的对象时停在全景。关闭：镜头只框住整个场景。
menu-kiosk-quiet-from = 静默时段开始
menu-kiosk-quiet-until = 静默时段结束
menu-kiosk-quiet-hint = 本地时间。静默时段内画面变暗、声音静音；异常仍会在其保持时间内以正常亮度显示。
menu-kiosk-brightness = 静默时段亮度
menu-kiosk-brightness-hint = 静默时段内整个屏幕的亮度。
scheme-ambient = 氛围
scheme-ambient-hint = 和弦跟随流量构成和阶段，亮度来自吞吐量，声像来自来源（局域网在左，互联网在右），单个事件产生稀疏的音符。
scheme-retro = 复古终端
scheme-retro-hint = 同样的真实事件，用短促的哔声和咔嗒声表现，没有音垫。
scheme-minimal = 极简
scheme-minimal-hint = 只有异常（警报动机）和回归的设备（钟声）。
scheme-off = 关闭
scheme-off-hint = 无声。
menu-devices = 设备
menu-devices-hint = 以往实时抓包中已知的设备：为其命名、切换回归提醒、标记为已知。
menu-devices-hidden = 隐私级别 { $level } 下不列出设备。
menu-devices-none = 还没有设备——实时抓包会记住它看到的设备。
menu-device-unnamed = 未命名设备
menu-device-last = 最后出现 { $time }
menu-device-randomized-short = 随机 MAC
menu-device-not-known-short = 未知
menu-device-no-alert-short = 无回归提醒
menu-device-title = 设备
menu-device-name = 名称
menu-device-noname = （无——按 Enter 输入）
menu-device-name-hint = 你为设备起的名字；在其节点和信息卡中代替地址显示。
menu-device-alert = 回归提醒
menu-device-alert-hint = 设备长时间离开后回来时的橙色提示。从下次实时启动起生效。
menu-device-known = 已知
menu-device-known-hint = 关闭：该设备被视为从未见过，并再次报告为新设备。从下次实时启动起生效。
menu-device-mac = MAC 地址
menu-device-vendor = 厂商
menu-device-randomized = 随机地址
menu-device-names = 通告的名称
menu-device-first = 首次出现
menu-device-last-seen = 最后出现
menu-device-iface = 接口
menu-on = 开
menu-off = 关
menu-yes = 是
menu-no = 否
menu-about = 关于
menu-about-hint = Bitfrost 做什么、不做什么，推荐硬件，项目页面以及如何支持它。
menu-about-what-title = Bitfrost 做什么
menu-about-what = Bitfrost 被动监听网络接口的流量（或播放演示或 pcap 文件），并绘制它真正看到的数据包、流和异常。每个形状、颜色、声音和数字都来自真实数据；没有任何为效果而虚构的内容。
menu-about-not = 它不发送、不阻断、不修改任何东西：它不是防火墙，不是入侵防御系统，也不是扫描器。加密内容保持加密；Bitfrost 看到的是大小、时序、地址以及以明文传输的名称。
menu-about-limits = 局限：在交换网络中，它只能看到本机的流量以及广播和组播（其他设备需要镜像端口）。事件多到无法全部绘制时会抽样并注明（“1:N”）。检测器报告的是看起来异常的情况，而不是攻击的证据。
menu-about-hw-title = 推荐硬件（实测）
menu-about-hw-1050 = NVIDIA GTX 1050 Ti：2560×1440 下所有场景 60 fps。
menu-about-hw-hd520 = Intel HD Graphics 520：全高清下雨场景超过 30 fps。
menu-about-hw-warp = 软件渲染（WARP，无 GPU）：精简模式下约 15 fps。
menu-about-hw-note = 画质预设跟随测得的 GPU 时间。
menu-about-repo = 项目页面
menu-about-copy = 复制比特币地址
menu-about-donate = 支持本项目（比特币）
menu-note-copied = 比特币地址已复制到剪贴板。
menu-note-opened = 正在浏览器中打开项目页面。
menu-copy-failed = 无法使用剪贴板（{ $error }）；地址显示在二维码下方。
menu-launch-failed = 无法启动：{ $error }
menu-back = 返回
menu-quit = 退出
menu-quit-hint = 结束 Bitfrost（Q 在任何地方都可用）。
menu-keys = ↑ ↓ 选择 · Enter 确认 · ← → 更改 · Esc 返回 · Q 退出
menu-keys-edit = 输入 · Enter 保存 · Esc 取消
toast-group-none = 分组（O）属于拓扑地图（按键 8）
legend-section-panels = 面板、信息卡、子弹时间
legend-section-waterfall = 瀑布
legend-section-trigram = 三元组立方体
legend-panel-title-title = 面板标题（右上）
legend-panel-title-body = 面板编号、场景以及它显示的数据源。下方是场景的状态行。
legend-panel-active-title = 当前面板的边框
legend-panel-active-body = 有多个面板时，亮边框标出当前面板：L、?、S、1–8、V 和子弹时间都作用于它。用 Tab 或点击切换。
legend-info-card-title = 信息卡
legend-info-card-body = 点击任意对象：显示其来源流的协议、对端、名称、流量、时长、类别和熵。局域网设备显示其名称（按 N 命名）或厂商；“随机 MAC”表示本地管理地址：名称、已知设备记忆和返回提示都跟随 MAC，因此更换 MAC 的设备会显示为新设备。“可能是 <名称>”只是根据相同的通告主机名给出的提示，从不合并。隐身模式下隐藏，推广模式下为虚构。
legend-bullet-time-title = 子弹时间（空格）
legend-bullet-time-body = 一切静止，当前面板的镜头缓缓绕着凝固的瞬间旋转。计数器继续计数；解除后场景从此刻继续，错过的事件不会回放。

## 瀑布（场景 2）

wf-axis-port = 端口 →
wf-axis-time = ← 时间
wf-status = 最近 { $seconds } 秒 · 每行 { $row } 秒 · 最高单元 { $peak }
legend-wf-row-title = 一行 = 四分之一秒
legend-wf-row-body = 每行显示 0.25 秒内的流量，最新的在后方；行向前移动，可见一分钟。高度 = 单元内的字节数（对数）。
legend-wf-color-title = 柱子的颜色
legend-wf-color-body = 该单元中字节最多的流量类型，颜色与雨相同。
legend-wf-lanes-title = 已知服务的通道
legend-wf-lanes-body = 左侧为已知服务（ssh、dns、http、https、smb…）的固定通道，在轴上标注。
legend-wf-log-title = 其他端口
legend-wf-log-body = 其他所有端口位于通道右侧，按对数刻度直到 65535。
legend-wf-age-title = 空单元
legend-wf-age-body = 只绘制有流量的单元。没有数据时瀑布为空，地面和坐标轴静止。
legend-wf-scan-title = 斜向山脊 = 端口扫描
legend-wf-scan-body = 有人依次尝试许多端口：一道山脊斜穿各端口。
legend-wf-beacon-title = 一列点 = 信标
legend-wf-beacon-body = 以固定间隔向外联络的连接：同一通道上等距的点。

## 三元组立方体（场景 3）

tri-status = 熵 { $entropy } b/B · 可打印 { $printable } % · 样本 1:{ $n } · { $filter }
tri-filter-all = 全部
tri-filter-text = 文本
tri-filter-encrypted = 加密
tri-filter-compressed = 压缩
tri-filter-flow = 单个流
tri-region-text = ASCII 文本
tri-region-low = 零 / 低字节
tri-region-fog = 均匀雾 = 加密或压缩
tri-side-lan = 局域网
tri-side-internet = 互联网
tri-cap-none = 最近一秒没有样本
tri-cap-uniform = { $p } % 均匀
tri-cap-text = { $p } % 文本
tri-cap-binary = { $p } % 二进制
tri-cap-mixed = 混合
tri-cap-mostly-encrypted = 大多是加密的
tri-cap-mostly-compressed = 大多是压缩的
tri-cap-mostly-random = 大多看似随机
tri-cap-mostly-text = 大多是文本
tri-cap-mostly-binary = 大多是二进制
legend-tri-point-title = 一个点 = 三个字节
legend-tri-point-body = 载荷样本中每三个连续字节（a, b, c）是 256 × 256 × 256 立方体中的一个点：位置只由字节的值决定（角落不是网络中的位置）。颜色表示数据包的来源。点在 8 秒内淡出。
legend-tri-text-title = ASCII 文本区域
legend-tri-text-body = 绿色内框是可打印字符子立方体 0x20–0x7E：可读文本（HTTP、DNS 名称、日志）聚集在其中。
legend-tri-binary-title = 平面和线 = 二进制结构
legend-tri-binary-body = 二进制协议的头部和固定字段在立方体中画出平面和线条。
legend-tri-low-title = 零 / 低字节区域
legend-tri-low-body = 琥珀色角框包含小于 0x20 的字节：零填充、控制字符和小的二进制字段。只有零时是 0, 0, 0 处的一个点。
legend-tri-fog-title = 均匀雾 = 加密或压缩
legend-tri-fog-body = 加密和压缩数据看起来是随机的：它们的点均匀填满整个立方体（压缩数据有微弱结构）。
legend-tri-lan-title = 局域网单播
legend-tri-lan-body = 对端是本地网络中设备（私有地址、单播）的数据包样本。
legend-tri-multicast-title = 组播 / 广播
legend-tri-multicast-body = 发往组播组或以广播发送的数据包样本（mDNS、SSDP、DHCP 等）。
legend-tri-internet-title = 互联网
legend-tri-internet-body = 对端为公网地址的数据包样本。
legend-tri-origin-unknown-title = 来源未知
legend-tri-origin-unknown-body = 该样本还没有流记录：不猜测其来源。
legend-tri-caption-title = 实时说明
legend-tri-caption-body = 按探针的载荷类别把最近一秒的样本概括成数字，例如“88 % 均匀: 大多是加密的 · 7 % 文本”；60 % 以上称“大多”，否则为“混合”。
legend-tri-split-title = 分屏视图（D）
legend-tri-split-body = 两个立方体并排：左边是局域网（单播和组播），右边是互联网，各有自己的说明。来源未知的样本不在任何一个中。
legend-tri-cube-title = 立方体及其区域
legend-tri-cube-body = 角 00 = 字节 0, 0, 0；轴 a, b, c 延伸到 255。框标出 ASCII 文本区域和零 / 低字节区域。
legend-tri-filter-title = 筛选（V）
legend-tri-filter-body = 全部／文本／加密／压缩／单个流（最近一张信息卡的流）。
legend-tri-stats-title = 实时统计
legend-tri-stats-body = 最近样本的平均熵（每字节 0–8 比特）以及位于可打印子立方体内的点所占比例。
legend-tri-sampling-title = 样本 1:N
legend-tri-sampling-body = 探针取每个流每第 8 个数据包的前 64 字节（有速率限制）；样本过多时立方体只绘制每 N 个中的一个。N 为总比例。

## 信息卡（点击）

card-title = 流
card-protocol = 协议
card-peer = 对端
card-name = 名称
card-device = 设备
card-name-edit = 新名称
card-provider = 提供商
card-this-host = 本机
card-gateway = 网关
card-volume = 流量
card-volume-value = { $total }（入 { $down }，出 { $up }）
card-age = 时长
card-age-value = { $age }（空闲 { $idle }）
card-class = 类别
card-entropy = 熵
card-events = 事件
card-events-value = { $packets } 个数据包，首次于 { $first }
card-rtt = RTT
card-rtt-unknown = 未测量
card-rtt-value = 最小 { $min } / 平滑 { $srtt }（{ $n } 个样本）
card-rtt-mirror = 最小 { $min } / 平滑 { $srtt }，两台主机之间（镜像端口，{ $n } 个样本）
card-source = 数据源
card-hidden = 已隐藏（隐私）
card-expired = 该流已结束，统计已过期
card-disk-read = 磁盘读取
card-disk-write = 磁盘写入
card-hint-trigram = 在三元组立方体中按 V：仅此流
card-hint-name = 按 N 为此设备命名
card-hint-name-edit = 输入名称 · Enter 保存 · Esc 取消
card-hint-close = 按 Esc 或点击别处关闭
legend-sound-title = 声音（右上）
legend-sound-body = 流量也会以音乐播放，只来自真实事件。Ambient（默认）：和弦跟随流量构成和阶段（静默、平静、正常、繁忙）的音垫，只在它们变化时于小节线处换和弦；吞吐量越大音色越明亮而不是越响；稳定的流保持柔和的持续音；单个事件（新连接、DNS 应答、文件、广播）是音阶内稀疏的音符；声像按来源——局域网在左，互联网在右，组播居中。异常播放警报动机（唯一离调的音），回归的设备播放柔和的钟声。复古终端：短促的哔声和咔嗒声；极简：只有异常和回归；关闭：无声（设置，[audio] scheme）。事件多于音符时每 N 个播放一个（“声音 1:N”）。播放时显示“声音 50 %”，按 M 或 --mute 后显示“静音”，没有音频输出时显示“无设备”。+ 和 - 调节音量。
gpu-low-scale = GPU 内存不足 – 半分辨率
gpu-low-bloom = GPU 内存不足 – 半分辨率，无辉光
gpu-low-trails = GPU 内存不足 – 半分辨率，无辉光和拖尾
hud-reduced = 精简模式：{ $reason }
quality-low = 低
quality-medium = 中
quality-high = 高
quality-ultra = 极高
hud-quality = 画质 { $preset }
hud-quality-lowered = 画质 { $preset } · 已降低（fps < 30）
gpu-exhausted = GPU 内存耗尽 – 不再绘制面板

## 天象仪（场景 4）

scene-planetarium = 天象仪
legend-section-planetarium = 天象仪
pl-no-rtt = 未测得 RTT
pl-sun = 本机
this-host = 本机
this-host-inferred = 根据流量推断
mode-host = 主机
mode-mirror = 镜像端口
mode-why-forced = 由 --mode 指定
mode-why-no-address = 接口没有地址
mode-why-quiet = 其地址占数据包的 { $share } %
mode-why-own = 其地址占数据包的 { $share } %
mode-why-learning = 正在根据前 30 秒判断
mode-why-dominant = 回放：一个地址占数据包的 { $share } %
mode-why-no-dominant = 回放：没有占主导的地址（{ $share } %）
mode-why-demo = 演示
pl-gateway = 网关
pl-observed = 观测到的网络
pl-no-gateway = 无法推断网关
gw-inferred = 推断
gw-forced = 由 --gateway 指定
gw-evidence-dests = 其 MAC 背后有 { $n } 个子网外地址
gw-evidence-dhcp = DHCP 路由器选项
gw-evidence-arp = ARP
card-gateway-evidence = 依据
help-mode = 捕获模式：{ $mode }。启动选项：--mode auto | host | mirror、--gateway、--local-net
help-kiosk = 信息亭模式：场景按 [kiosk] 列表轮换；出现异常时切换到显示其来源的场景。在 3D 场景中导演镜头跟随真实对象（徽章会显示）。静默时段会调暗并静音；HUD 会轻微移动以防烧屏。F10 / Esc 打开菜单。
pl-rtt-none = RTT –
pl-status = 主机 { $planets } · 有 RTT { $measured } · 彗星 1:{ $n } · { $rate }
legend-pl-sun-title = 恒星 = 本机（镜像端口：网关）
legend-pl-sun-body = 大小和亮度 = 最近一秒的总吞吐量。没有流量时微弱发光并静止。镜像端口上没有“本机”：恒星是根据流量推断的网关；无法推断时为“观测到的网络”。
legend-pl-planet-title = 行星 = 远程主机
legend-pl-planet-body = 大小 = 最近一分钟与它交换的字节数。颜色 = 字节最多的流量类型。
legend-pl-orbit-title = 轨道半径 = RTT
legend-pl-orbit-body = 测得的到该主机的最小往返时间，对数刻度：1、10、100 ms 的圆环。附近的服务器在内圈，地球另一端在外圈。被动测量（TCP 握手和 ACK、DNS、ping、QUIC）——Bitfrost 从不发送任何数据。
legend-pl-no-rtt-title = 外侧虚线环 = 未测得 RTT
legend-pl-no-rtt-body = 没有任何 RTT 样本的主机停在这个环上，绝不放在猜测的距离。
legend-pl-motion-title = 沿轨道运动 = 数据
legend-pl-motion-body = 行星按交换的字节数前进（每 8 MB 一圈）。空闲的主机静止不动。
legend-pl-ice-title = 冰环 = 加密
legend-pl-ice-body = 该主机最近一分钟的大部分字节是加密的（TLS、QUIC、VPN、SSH）。
legend-pl-moon-title = 卫星 = 活动连接
legend-pl-moon-body = 最近 10 秒内有数据包的每个连接一个卫星（最多 12 个，最活跃的）。卫星每个数据包前进固定一步，所以速度就是包速率。
legend-pl-comet-title = 彗星 = 数据包
legend-pl-comet-body = 在恒星与行星之间飞行的数据包：向外 = 我们发送，向内 = 接收。
legend-pl-life-title = 新主机、沉默的主机
legend-pl-life-body = 新主机由尘埃环形成。沉默一分钟的主机在 5 秒内淡出。
legend-pl-scanner-title = 流浪天体 = 扫描器
legend-pl-scanner-body = 5 秒内尝试大量端口的主机（或被报告为异常）离开轨道，拖着红色彗星直穿星系。它只随探测而移动。
legend-pl-labels-title = 标签
legend-pl-labels-body = 最活跃的行星（面板越大越多），以及选中的、新的和异常的行星，显示名称、地址和 RTT。名称来自服务器名（SNI）、设备自行通告的名称（mDNS、DHCP）、DNS 应答，或局域网设备网卡的厂商。隐身模式隐藏，宣传模式为虚构。
legend-pl-sampling-title = 彗星 1:N
legend-pl-sampling-body = 数据包多于彗星能显示的数量时，每 N 个画一个（规则始终相同）。主机超过 200 个时按地址顺序每 N 个画一个行星。

## 对撞探测器（场景 5）

scene-collider = 对撞探测器
legend-section-collider = 对撞探测器
col-layer-tracker = 径迹室 L2/L3
col-layer-calo = 量能器 L4
col-layer-muon = μ子室 L7
col-status = 碰撞 { $rate }/秒 · 径迹 1:{ $n } · 触发 { $triggers }
legend-col-collision-title = 中心的闪光 = 新连接
legend-col-collision-body = 每个新连接都是中心的一次碰撞；首个数据包越大，闪光越大。
legend-col-track-title = 径迹 = 一个数据包
legend-col-track-body = 连接的前 8 个数据包，之后每 16 个一个。颜色 = 流量类型；径迹在 0.35 秒内画出，2.5 秒内消失。
legend-col-curvature-title = 曲率 = 数据包大小
legend-col-curvature-body = 大数据包几乎直飞，小数据包卷成圈。
legend-col-charge-title = 弯曲方向 = 方向
legend-col-charge-body = 接收的数据包向一侧弯曲，发送的向另一侧——就像磁场中的电荷。
legend-col-jet-title = 喷注 = 一个连接
legend-col-jet-body = 一个连接的径迹围绕同一个角度飞出，该角度由连接导出（同一连接始终相同）。
legend-col-hits-title = 径迹室中的点 = 层击中（L2/L3）
legend-col-hits-body = 径迹穿过径迹室三层之一的位置。
legend-col-calo-title = 量能器塔 = 按端口的字节（L4）
legend-col-calo-body = 每个端口通道一座塔（已知服务，然后是对数刻度）。高度 = 最近几秒的字节（几秒内衰减），颜色 = 字节最多的流量类型。
legend-col-muon-title = μ子室中的金环 = 已识别协议（L7）
legend-col-muon-body = 应用协议已识别的连接（dns、tls、quic…）在外层桶的喷注角处留下击中，并标注协议名。
legend-col-trigger-title = TRIGGER
legend-col-trigger-body = 有趣的事件：新的服务器名（SNI）、新文件、异常。在连接的角度显示 4 秒红色标记和文字；其径迹画得更亮。
legend-col-layers-title = 探测器框架
legend-col-layers-body = 静态：径迹室圆环（L2/L3）、量能器（L4）、八角形 μ子桶（L7）和束流轴。没有数据包时什么都不动。
legend-col-sampling-title = 径迹 1:N
legend-col-sampling-body = 数据包多于探测器能画的数量时，每 N 个符合条件的数据包画一条径迹（规则始终相同）；N 是数据包与径迹的总比例。

hud-sound-shown = 声音 1:{ $n }
demo-phase-evening = 傍晚，安静
demo-phase-stream = 流媒体
demo-phase-calm = 安静
demo-phase-port-scan = 端口扫描
demo-phase-music = 音乐
demo-phase-update = 固件更新
demo-phase-new-device = 新设备
demo-phase-arp-spoof = ARP 欺骗
demo-phase-rogue-dhcp = 恶意 DHCP
demo-phase-dns-tunnel = DNS 隧道
demo-phase-llmnr = LLMNR 投毒
demo-phase-backup = 备份
demo-phase-night = 夜间，安静

legend-labels-title = 标签
legend-labels-body = 所有场景使用同一种标签样式：深色半透明圆角底上的文字。不得不离开其对象的标签用细线与对象相连。标签之间以及与 HUD 永不重叠；没有空间时，最不活跃的标签被省略。
legend-camera-title = 镜头取景
legend-camera-body = 在 3D 场景中，镜头把当前内容装入面板。只有内容变化（主机、分支或鸟出现或离开）时才平滑移动，随后停止；不会自行漂移。拖动旋转，滚轮在取景基础上缩放，R 复位。

## 世界树（场景 6）

scene-yggdrasil = 世界树
legend-section-yggdrasil = 世界树（DNS 树）
yg-root = 解析器
yg-nx = NXDOMAIN
yg-empty = 空应答
yg-error = 错误
yg-unanswered = 无应答
yg-ttl = TTL { $s } 秒
yg-tunnel = 看起来像 DNS 隧道
yg-tunnel-client = 客户端 { $client }
yg-no-plain = 最近 { $s } 秒内未看到明文 DNS
yg-encrypted-note = 基于 HTTPS / TLS 的 DNS 已加密，无法显示
yg-encrypted = 加密 DNS 流（DoH / DoT）：{ $n }
yg-status = { $names } 个名称 · { $rate } 次查询/分 · NXDOMAIN { $nx } · 脉冲 1:{ $n } · 叶子 1:{ $ln }
legend-yg-root-title = 树根 = 解析器
legend-yg-root-body = 探针看到的每个 DNS、mDNS 和 LLMNR 查询都从这里开始。大小随最近五分钟的查询数增长。若一分钟内没有明文 DNS，根部会说明：基于 HTTPS / TLS 的 DNS 已加密，无法显示；并给出加密 DNS 流（DoT、发往已知解析器的 DoH）的数量。
legend-yg-branch-title = 树枝 = 名称的一部分
legend-yg-branch-body = 查询 api.github.com 会长出 根 → com → github.com → api.github.com。没有真实查询就没有树枝。粗细 = 最近五分钟对该枝下名称的查询数（对数）。新树枝在一秒内长出。
legend-yg-leaf-title = 绿叶 = 已应答的名称
legend-yg-leaf-body = 该名称得到了带记录的应答。叶子大小 = 最近五分钟对该名称的查询数；应答到达时叶子闪亮。
legend-yg-pending-title = 白色花苞 = 等待中，灰色花苞 = 无应答
legend-yg-pending-body = 白色花苞是仍在等待应答的查询。5 秒内没有应答，花苞变灰。
legend-yg-nx-title = 红环 = NXDOMAIN
legend-yg-nx-body = 解析器表示该名称不存在——拼写错误、自动探测（wpad、isatap）或值得一看的捏造名称。
legend-yg-empty-title = 淡色环 = 空应答，橙色环 = 错误
legend-yg-empty-body = 淡色：名称存在，但没有所查询类型的记录（NODATA，常见于 IPv6）。橙色：解析器失败或拒绝（SERVFAIL、REFUSED 等）。
legend-yg-ttl-title = 黄叶、落叶 = TTL
legend-yg-ttl-body = 应答在其 TTL 内有效。叶子在最后五分之一变黄，到期时落下。否定和无应答的叶子在最后一次查询一分钟后落下。光秃的树枝随最后一片叶子消失。
legend-yg-graft-title = 青色虚线弧 = CNAME 嫁接
legend-yg-graft-body = 该名称是别名：其目标在树中应在的位置长出（常为 CDN），嫁接将两者相连。别名的寿命等于其链中最短的记录。
legend-yg-pulse-title = 光脉冲 = 一次查询
legend-yg-pulse-body = 每次查询都会从树根沿树枝向上发送一个脉冲到它的叶子。
legend-yg-tunnel-title = 红色树枝 = 看起来像 DNS 隧道
legend-yg-tunnel-body = Watcher 测得某个客户端在此域名下发送大量不同的、较长且像编码过的名称，或携带大量数据。该树枝及其下所有名称在最后一次通知后保持红色 60 秒；标签给出域名和客户端，名称本身不加标签。它看起来像隧道，但不是证据。只判断明文 DNS：基于 HTTPS / TLS 的 DNS（DoH、DoT）已加密，不在覆盖范围内。
legend-yg-labels-title = 标签
legend-yg-labels-body = 解析器、顶级域名和查询最多的名称（面板越大越多），以及选中的、新的和 NXDOMAIN 名称，附带状态或剩余 TTL。隐身模式下隐藏，推广模式下为虚构值。
legend-yg-sampling-title = 脉冲 1:N，叶子 1:N
legend-yg-sampling-body = 查询多于脉冲能显示时，每 N 次查询显示一个脉冲；叶子超过 2 500 片时按名称顺序每 N 片画一片（规则始终相同）。

## 鸟群（场景 7）

scene-flocks = 鸟群
legend-section-flocks = 鸟群
fl-lan = LAN
fl-nest = { $class } · { $n }
fl-predator = 捕食者（异常）
fl-pps = { $pps } 包/秒
fl-status = { $birds } 只鸟 · { $flocks } 个鸟群 · { $predators } 个捕食者 · 鸟 1:{ $n }
legend-fl-bird-title = 鸟 = 一个活动连接
legend-fl-bird-body = 最近 15 秒内有数据包的每个连接都是一只鸟。大小 = 连接的字节数（对数），颜色 = 流量类型。
legend-fl-speed-title = 飞行速度 = 每秒数据包数
legend-fl-speed-body = 连接最近两秒的每秒数据包数。没有数据包的连接悬停在原地——没有数据就没有运动。
legend-fl-flock-title = 鸟群和巢 = 流量类型
legend-fl-flock-body = 同类连接聚集在它们的巢周围。它们绕巢飞行（方向和距离取决于连接本身），跟随鸟群的中心和方向，并与邻居保持距离——固定规则，没有随机。
legend-fl-takeoff-title = 起飞：中央的 LAN 或外缘
legend-fl-takeoff-body = 由我方打开的连接从中央的 LAN 环起飞；由对方打开的连接从外缘飞入。 无论哪种情况，它都会在 2.5 秒内飞到巢边自己的位置——这是对新连接的反应；之后只有它的数据包使它移动。
legend-fl-landing-title = 降落 = 连接结束
legend-fl-landing-body = 在 FIN 或 RST 之后，或 15 秒没有数据包时，鸟在 2 秒内降落到地面并消失。
legend-fl-predator-title = 红色捕食者 = 异常
legend-fl-predator-body = 被检测器标记的数据包（端口扫描、新设备）按攻击主机各形成一个捕食者。它只随标记的数据包向最近的鸟群移动；其虚线圈内的鸟按其活跃程度的速度四散。最后一个标记数据包 10 秒后消失。
legend-fl-labels-title = 标签
legend-fl-labels-body = LAN、显示类型和鸟数的每个巢、带攻击者地址的捕食者，以及带名称或地址和每秒数据包数的最快的鸟。隐身模式下隐藏，推广模式下为虚构值。
legend-fl-sampling-title = 鸟 1:N
legend-fl-sampling-body = 活动连接超过 2 000 个时，（按固定顺序）每 N 个连接中有一个是鸟。
scene-topology = 拓扑地图
legend-section-topology = 拓扑地图
topo-status = 局域网 { $lan } · 互联网 { $internet } · 空闲 { $idle } · 流 { $flows } · 按{ $by } · 主机 1:{ $n }
topo-by-provider = 提供商（AS）
topo-by-owner = 所有者
topo-by-tld = 顶级域
topo-lan = 局域网
topo-internet = 互联网
topo-gateway = 网关
topo-subnet = { $subnet } · { $n } 台设备
topo-subnet-behind = { $subnet } · 网关之后 · { $n } 台主机
topo-no-address = 尚无地址 · { $n }
topo-switch = 交换机（{ $proto }）
topo-port = 端口 { $port }
topo-multicast = 组播 / 广播
topo-group = { $name } · { $n }
topo-group-unknown = 未知
topo-demo-data = 演示数据
topo-alert = 异常来源
topo-new-device = 新设备
topo-returned = 离开后返回
topo-last-seen = 最后出现于 { $ago } 前
legend-topo-table-title = 桌面：局域网与互联网
legend-topo-table-body = 从上方俯视抓包见过的所有主机：左半边是本地网络，右半边是互联网，网关在两者之间。什么都不会消失：主机安静下来后仍留在地图上。
legend-topo-gateway-title = 网关
legend-topo-gateway-body = 其 MAC 地址承载通往互联网流量的设备（路由器）。它是所在子网的中心；通往互联网的流经过它。在镜像端口上它是推断的（其 MAC 背后的子网外地址最多、DHCP 路由器选项、ARP）并如此标注；其他网关在各自位置标注。可用 --gateway 指定。其标签是路由表中的网关地址及其自身的 MAC，绝不会是其背后主机的地址。
legend-topo-lan-host-title = 局域网设备
legend-topo-lan-host-body = 本地网络中的设备，按你给它起的名字（信息卡中按 N）、其通过 mDNS / DHCP 通告的主机名或网卡厂商命名，否则显示地址。点击打开其信息卡。
legend-topo-subnet-title = 子网
legend-topo-subnet-body = 设备按子网（IPv4 /24、IPv6 /64）分组：网关所在子网在其周围成弧形，其他子网各自成环，按地址顺序排列。经网关到达的私有子网是一个标注为“网关之后”的独立分组：其主机带着路由器的 MAC 到达，因此按地址显示。
legend-topo-switch-title = 交换机
legend-topo-switch-body = 方框：主动通告自己的交换机（LLDP、CDP 或 STP BPDU），若通告了名称和端口则一并显示。交换机从不根据流量推断。
legend-topo-net-host-title = 互联网主机
legend-topo-net-host-body = 具有公网地址的远程主机，按为其看到的服务器名（TLS SNI、DNS）命名，否则显示地址。
legend-topo-provider-title = 按提供商分组（O）
legend-topo-provider-body = 互联网主机按其自治系统（通告该地址的提供商或组织）分组，数据来自 Bitfrost 附带的离线表：DB-IP.com 的 IP 到 ASN 数据，CC BY 4.0，2026-12 快照。O 键在提供商 → 所有者 → 顶级域之间切换。
legend-topo-demo-providers-title = 演示用提供商（演示数据）
legend-topo-demo-providers-body = 演示使用不属于任何真实提供商的文档地址。仅在演示数据源下，这些地址会分配虚构的提供商（保留给文档使用的 AS 号），以便展示按提供商分组；这类分组和信息卡行标注为“演示数据”。实时抓包和回放只使用真实的 IP→ASN 快照。
legend-topo-owner-title = 按所有者分组（O）
legend-topo-owner-body = 互联网主机按运营该服务器名的组织分组，依据人工整理的名称后缀表（例如 *.googlevideo.com → Google）。只列出组织自己运营的域名。
legend-topo-tld-title = 按顶级域分组（O）
legend-topo-tld-body = 互联网主机按其服务器名的最后一段分组：.cz、.com、.eu……
legend-topo-unknown-title = 未知组
legend-topo-unknown-body = 虚线圆：当前键没有数据来源的主机（表中无 AS、无服务器名、无列出的所有者）。从不猜测分组。
legend-topo-multicast-title = 组播 / 广播
legend-topo-multicast-body = 组地址（mDNS、SSDP、DHCP、广播）是网关后面一排的圆环；发往它们的流量是虚线，区别于实线的单播边。
legend-topo-edge-title = 边 = 一个流
legend-topo-edge-body = 两个主机之间的真实连接：越粗表示每秒字节越多（对数刻度）；颜色是其流量类别。流结束（FIN / RST 或 15 秒无数据包）后淡出，主机保留。
legend-topo-idle-title = 空闲主机
legend-topo-idle-body = 30 秒没有数据包的主机会变暗；其标签显示最后出现的时间。
legend-topo-alert-title = 异常来源
legend-topo-alert-body = 红色并带脉动圆环：异常证据指明的设备（扫描器、ARP 投毒者、非法 DHCP 服务器、未加密登录的客户端等），与异常面板一致。
legend-topo-new-title = 新设备
legend-topo-new-body = 闪烁 12 秒的黄色方框：Watcher 看到了一个不认识的设备。
legend-topo-returned-title = 离开后返回
legend-topo-returned-body = 橙色圆环：已知设备在长时间离开后返回（返回通知）。
legend-topo-layout-title = 固定布局
legend-topo-layout-body = 位置遵循固定规则（环上按地址顺序，组按其键的哈希放置）；新增主机时，其他主机平滑移到新位置。没有任何随机移动。
legend-topo-labels-title = 标签
legend-topo-labels-body = 首先是异常来源、新设备、选中的主机、网关、子网、交换机和最大的组，然后是最繁忙的主机和最近变为空闲的主机。
legend-topo-sampling-title = 抽样 1:N
legend-topo-sampling-body = 主机超过 4 096 个时每 N 个绘制一个（固定顺序）；流超过 4 000 个时每 N 个流绘制一个。

## Watcher: anomaly detectors (SPEC 2.7), their rules and evidence

w-arp-spoof = ARP 欺骗
w-rogue-dhcp = 非法 DHCP
w-rogue-ra = 非法路由器通告
w-llmnr-poison = 名称投毒
w-mac-flood = MAC 泛洪
w-syn-flood = SYN 泛洪
w-rst-storm = RST 风暴
w-foreign-dns = 外部 DNS
w-looks-like-dns-tunnel = 看起来像 DNS 隧道
w-password-unencrypted = 密码未加密发送
w-gateway-is-now = 网关现在指向
w-is-now = 现在指向
w-answers = 冒答名称
w-arp-reply = 对请求的应答
w-arp-unsolicited-reply = 未经请求的应答
w-arp-gratuitous = 免费通告
w-arp-request = 请求
w-back-after = 回来了，离开
w-randomized-mac = 随机 MAC
w-possibly = 可能是
watch-det-port-scan = 端口扫描
watch-det-new-device = 新设备
watch-det-arp-spoof = ARP 欺骗
watch-det-rogue-dhcp = 非法 DHCP 服务器
watch-det-rogue-ra = 非法 IPv6 路由器通告
watch-det-llmnr-poison = LLMNR / NetBIOS / mDNS 投毒
watch-det-mac-flood = MAC 泛洪
watch-det-syn-flood = SYN 泛洪
watch-det-rst-storm = RST 风暴
watch-det-foreign-dns = 外部 DNS 解析器
watch-det-dns-tunnel = 疑似 DNS 隧道
watch-det-cleartext-login = 未加密登录
watch-det-return = 设备返回
watch-sev-info = 信息
watch-sev-warn = 警告
watch-sev-alert = 警报
watch-sev-notice = 提示
watch-rule-port-scan = 一个地址在几秒内向目标的许多不同端口发送了连接尝试（仅 SYN）。
watch-rule-new-device = 一块在 Bitfrost 学习网络期间未出现过（也不在已知设备列表中）的网卡发送了至少两个帧。
watch-rule-arp-gateway = 某设备在真正的网关仍然活跃时，用自己的 MAC 冒称网关的 IP 地址。相信它的设备会把互联网流量经由它发送（中间人攻击）。
watch-rule-arp-conflict = 原所有者仍然活跃时，两块网卡声称拥有同一个 IP 地址（地址冲突或 ARP 欺骗）。
watch-rule-dhcp-rogue-server = 一个既未配置也非已知的 DHCP 服务器在分配地址。接受其分配的设备会得到它的网关和 DNS 服务器。
watch-rule-dhcp-options-changed = 已知的 DHCP 服务器突然分发了与之前不同的网关或 DNS 服务器。
watch-rule-ra-rogue-router = 一个未知设备宣称自己是 IPv6 路由器。设备可能经由它发送 IPv6 流量。
watch-rule-ra-spoofed = 有人从另一个 MAC 以已知路由器的地址发送路由器通告（生存期为 0 时会移除真正的路由器）。
watch-rule-ra-lifetime-zero = 一个未知设备发送生存期为 0 的路由器通告，但仍携带前缀或 DNS 服务器：它不是路由器却在配置设备。
watch-rule-ra-prefix-changed = 已知的 IPv6 路由器通告了与之前不同的前缀。
watch-rule-ra-rdnss-changed = 已知的 IPv6 路由器通告了与之前不同的 DNS 服务器。
watch-rule-name-owned-by-other = 某主机用自己的地址应答了另一台主机已通告的名称查询（LLMNR、NetBIOS 或 mDNS）。
watch-rule-name-not-own = 某主机用自己的地址应答了不属于它的名称的 LLMNR 或 NetBIOS 查询（投毒工具会应答所有查询）。
watch-rule-names-many = 某主机在一分钟内用自己的地址应答了多个不同名称的 LLMNR 或 NetBIOS 查询。
watch-rule-mac-flood = 一秒内出现的新网卡远多于平常；这可能使交换机的地址表溢出，从而把流量发往所有端口。
watch-rule-syn-flood = 某目标每秒收到的未完成连接尝试（半开 SYN）远多于平常。
watch-rule-rst-storm = 某目标每秒收到的连接重置（RST）远多于平常。
watch-rule-foreign-dns = 某设备向网络中既未配置也未通告的解析器发送 DNS 查询（写死的解析器，或绕过网络过滤的 DNS）。
watch-rule-dns-tunnel = 看起来像 DNS 隧道：两分钟内，某客户端在同一域名下的查询符合四种可疑特征中的至少三种——大量不同名称、较长且像编码过的名称、以 TXT / NULL / CNAME 查询为主、携带大量数据。单一特征不足以触发。只能看到明文 DNS，看不到 DoH 或 DoT。
watch-rule-cleartext-login = 登录信息未加密发送（FTP、POP3、IMAP、SMTP、Telnet 或 HTTP Basic）：路径上的任何人都能读到密码。Bitfrost 只记录发送过密码这一事实，不保存密码，也不保存用户名。
watch-rule-device-returned = 一个已知设备在沉默超过设定时间（watch.return.absent_after，默认 2 小时）后再次发送了帧。离开后重新出现的已知 MAC 可能是从网络外部返回的设备，也可能是被克隆的 MAC。
watch-field-mac = MAC
watch-field-ip = IP 地址
watch-field-peak-rate = 峰值速率
watch-field-baseline = 平常速率
watch-field-sample-mac = 示例 MAC
watch-field-claimed-ip = 被冒称的地址
watch-field-claiming-mac = 冒称者
watch-field-owner-mac = 真正的所有者
watch-field-victim-mac = 发送给
watch-field-arp-message = ARP 消息
watch-field-server = 服务器
watch-field-server-mac = 服务器 MAC
watch-field-router-option = 提供的网关
watch-field-dns-option = 提供的 DNS
watch-field-learned-router = 已知网关
watch-field-learned-dns = 已知 DNS
watch-field-trusted-server = 已知服务器
watch-field-offered-ip = 提供的地址
watch-field-client-mac = 客户端
watch-field-router = 路由器
watch-field-router-mac = 路由器 MAC
watch-field-router-lifetime = 路由器生存期（秒）
watch-field-prefix = 前缀
watch-field-prefix-length = 前缀长度
watch-field-rdnss = DNS 服务器（RDNSS）
watch-field-trusted-mac = 已知路由器 MAC
watch-field-responder = 应答者
watch-field-responder-mac = 应答者 MAC
watch-field-protocol = 协议
watch-field-asked-by = 查询者
watch-field-name-owner = 名称所属
watch-field-own-name = 自己的名称
watch-field-name = 名称
watch-field-target = 目标
watch-field-port = 端口
watch-field-sources = 来源（约）
watch-field-device = 设备
watch-field-device-mac = 设备 MAC
watch-field-resolver = 解析器
watch-field-expected-resolver = 预期解析器
watch-field-scanner = 扫描者
watch-field-scanner-mac = 扫描者 MAC
watch-field-ports = 端口数
watch-field-window-s = 时间窗（秒）
watch-field-client = 客户端
watch-field-domain = 域名
watch-field-unique-names = 不同名称数
watch-field-bytes = 携带字节数
watch-field-encoded-names = 像编码过的名称
watch-field-data-questions = TXT / NULL / CNAME 查询
watch-field-away = 离开时长
card-title-anomaly = 异常
card-anomaly = 异常
card-detector = 检测器
card-severity = 严重程度
card-rule = 规则
card-seen = 出现
card-seen-value = 首次 { $first }，最后 { $last }（持续 { $span }）
card-anomaly-packets = 数据包
card-anomaly-packets-value = { $packets } 个数据包，{ $times } 次
