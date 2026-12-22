# Bitfrost UI texts – Czech.
# Same message ids as en.ftl. Keys (F1, P, …) stay untranslated.

## Language names

lang-name-en = English
lang-name-cs = Čeština
lang-name-ja = 日本語
lang-name-de = Deutsch
lang-name-zh-CN = 简体中文
lang-name-es = Español
hud-lang-switched = Jazyk: { $lang }

## HUD

hud-net-line = síť { $pps } pps { $mbit } Mbit/s   disk { $iops } IOPS { $mbs } MB/s
hud-bar-net = síť
hud-bar-disk = disk
hud-anomalies = !! ANOMÁLIE
hud-demo = DEMO
hud-promo = PROMO
hud-privacy = soukromí: { $level }
hud-shown = zobrazeno 1:{ $n }
hud-shown-ctrl = (SYN/FIN 1:{ $ctrl })
hud-frozen = ZMRAZENO
hud-corner-hint = ? = nápověda   L = legenda
hud-kiosk = KIOSK · { $scene } · { $why }
kiosk-why-rotation = střídání
kiosk-why-key = zvoleno klávesou
kiosk-why-anomaly = anomálie: { $detector }
kiosk-cam-overview = celkový pohled
kiosk-cam-new-device = sleduje: nové zařízení
kiosk-cam-busiest = sleduje: nejvytíženější tok
kiosk-cam-anomaly = sleduje: zdroj – { $detector }
kiosk-quiet = noční klid
state-on = zap
state-off = vyp

privacy-lab = lab
privacy-office = kancelář
privacy-stealth = utajeno
privacy-promo = promo

audio-muted = zvuk: ztlumeno
audio-quiet = zvuk: ztlumeno (noční klid)
audio-volume = zvuk { $vol } %
audio-no-device = zvuk: bez zařízení
audio-error = zvuk: chyba zařízení
audio-unsupported = zvuk: nepodporován

## F3 performance overlay

overlay-fps = fps { $fps }   cpu { $cpu } ms   gpu { $gpu }
overlay-events = událostí/s { $events }   zahozeno { $dropped }   z ringu/snímek { $drained }
overlay-kernel = zahozeno jádrem { $kernel }
overlay-particles = částice { $particles }   kapky { $drops }  tvary { $shapes }  jiskry { $sparks }
overlay-flows = { $flows ->
    [one] { $flows } tok
    [few] { $flows } toky
   *[other] { $flows } toků
}   řetězce/s { $strings }   zahozené spawny { $spawns }
overlay-adapter = adaptér { $adapter }
overlay-post = bloom { $bloom }  stopy { $trails }  řádky { $scan }  crt { $crt }

## Ticker tags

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
tag-file = soub
tag-ja4 = ja4
tag-vpn = vpn

## Ticker words

w-to-us = k nám
w-from-us = od nás
w-share = sdílení
w-encrypted = šifrované
w-opens = otevírá
w-negotiated = vyjednáno
w-looking-for = hledá
w-registers = registruje
w-releases = uvolňuje
w-empty = prázdné
w-service = služba
w-leaving = odchází
w-reply = odpověď
w-wants = chce
w-no-sni = bez SNI
w-port-scan = skenování portů
w-ports = portů
w-new-unknown-mac = nová neznámá MAC

## Traffic classes

class-plain = čistý
class-tls = tls
class-quic = quic
class-vpn = vpn
class-ssh = ssh
class-media = média
class-hi-ent = vys.ent
class-bcast = bcast
class-icmp = icmp
class-disk-r = disk č
class-disk-w = disk z

class-anom = anom
class-desc-plain = Nešifrovaná data, která může kdokoli po cestě přečíst (HTTP, DNS, FTP, prostý text).
class-desc-tls = Šifrovaný provoz webu a aplikací (HTTPS a další spojení přes TLS).
class-desc-quic = Šifrovaný web přes QUIC (HTTP/3), který používají prohlížeče a video služby.
class-desc-vpn = Tunely (WireGuard, IPsec, OpenVPN): provoz zabalený a zašifrovaný jako celek.
class-desc-ssh = Vzdálený terminál a kopírování souborů přes SSH (šifrované).
class-desc-media = Média a komprimovaná data: video, obrázky, archivy.
class-desc-hi-ent = Neznámá data, která vypadají náhodně – nejspíš šifrovaná nebo komprimovaná.
class-desc-bcast = Zprávy pro všechny v místní síti (ARP, mDNS, DHCP, hledání zařízení).
class-desc-icmp = Řídicí zprávy sítě, např. ping nebo „cíl nedostupný“.
class-desc-disk-r = Data čtená z disku.
class-desc-disk-w = Data zapisovaná na disk.
class-desc-anom = Něco neobvyklého, co stojí za pozornost, našel to Hlídač (skenování portů, nové zařízení, podvržené ARP, cizí DHCP …).

## Help overlay

help-title = Klávesy
help-close = ? / F1 / Esc zavře nápovědu
help-group-view = Zobrazení
help-group-privacy = Soukromí
help-group-effects = Efekty obrazu
help-group-sound = Zvuk
help-group-app = Aplikace
help-key-fullscreen = celá obrazovka
help-key-hud = zobrazit nebo skrýt HUD (i s nápovědou v rohu)
help-key-overlay = výkonový přehled
help-key-labels = popisky adres u tvarů
help-key-legend = legenda: co znamená každý objekt ve scéně
help-key-help = tato nápověda
help-key-language = přepnout jazyk ({ $lang })
help-key-layout = rozložení panelů: 1, 2, 1+2, 2x2, 3x3
help-key-privacy = úroveň soukromí: lab / kancelář / utajeno / promo (teď { $level })
help-key-freeze = bullet time: zmrazí všechny panely, kamera krouží kolem zmrazeného okamžiku
help-key-bloom = bloom (záře)
help-key-trails = stopy
help-key-scanlines = řádkování
help-key-crt = zakřivení CRT a barevné lemy
help-key-sound = zvuk zap / vyp (při startu zapnutý, --mute spustí ztlumeně)
help-key-volume = hlasitost
help-key-screenshot = snímek obrazovky (PNG)
help-key-menu = spouštěcí menu (Esc: po zavření karty nebo překryvu)
help-key-quit = konec

## Legend

legend-title = Legenda – { $scene }
legend-close = L / Esc zavře legendu
legend-section-rain = Déšť
legend-section-shapes = Tvary paketů
legend-section-colors = Barvy – druh provozu
legend-section-hud = Panely a štítky
scene-rain = Déšť

legend-rain-column-title = Sloupec
legend-rain-column-body = Jeden sloupec patří jednomu spojení („toku“: jednomu rozhovoru dvou programů). Stejné spojení má pořád stejný sloupec. Když spojení skončí, jeho sloupec ztichne.
legend-rain-drop-title = Padající kapka
legend-rain-drop-body = Pakety spojení, které právě dorazily. Rychlejší kapka = víc dat za sekundu. Delší stopa = víc paketů od předchozí kapky. Jasnější = víc bajtů. Barva = druh provozu.
legend-rain-glyph-text-title = Čitelná písmena
legend-rain-glyph-text-body = Skutečné bajty nešifrovaných dat zobrazené jako text (webové stránky, jména, příkazy).
legend-rain-glyph-hex-title = Šestnáctkové číslice
legend-rain-glyph-hex-body = Binární data nebo samotné hlavičky paketů, dvě číslice na bajt.
legend-rain-glyph-kana-title = Katakana
legend-rain-glyph-kana-body = Šifrovaná nebo náhodně vypadající data: jejich bajty pozorovateli nic neříkají, proto se kreslí jako katakana. Znaky se mění jen s novým paketem.
legend-rain-text-drop-title = Padající slova
legend-rain-text-drop-body = Jméno rozpoznané v provozu (webová adresa, název souboru, zařízení) padá jako čitelné slovo. Delší slova padají o něco rychleji, aby se dala přečíst.
legend-rain-white-head-title = Bílá hlava
legend-rain-white-head-body = První znak kapky je bílý, když jde o nešifrovaný prostý text.
legend-rain-shape-cube-solid-title = Plná krychle
legend-rain-shape-cube-solid-body = Datový paket TCP (spolehlivé spojení). Velikost = délka paketu, rychlost = propustnost spojení, otáčení = pakety za sekundu. Shora = příchozí, zdola = odchozí.
legend-rain-shape-cube-wire-title = Drátěná krychle
legend-rain-shape-cube-wire-body = Otevírá se nové spojení TCP (SYN). Objeví se jednou na začátku spojení.
legend-rain-shape-sphere-title = Koule
legend-rain-shape-sphere-body = Paket UDP (rychlá zpráva bez spojení), např. dotaz na jméno v DNS. Velikost, rychlost a otáčení jako u krychle.
legend-rain-shape-needle-title = Jehla
legend-rain-shape-needle-body = Paket QUIC (moderní šifrovaný web, HTTP/3). Míří ve směru letu a točí se kolem své osy.
legend-rain-shape-crystal-title = Krystal
legend-rain-shape-crystal-body = Paket TLS (šifrované spojení). Čím déle spojení trvá, tím víc stěn krystal má (4, 6, 8, 12).
legend-rain-shape-hex-title = Šestiúhelník
legend-rain-shape-hex-body = Paket VPN tunelu: šestiúhelník pohltí malou kouli – jiný provoz skrytý uvnitř tunelu.
legend-rain-shape-ring-title = Prstenec
legend-rain-shape-ring-body = Zpráva ICMP, např. ping. Dotaz se rozpíná, odpověď se stahuje, chyby se rozpínají rychle. Velikost = délka zprávy, poloha = dvojice počítačů.
legend-rain-fin-title = Rozpadající se krychle
legend-rain-fin-body = Spojení TCP se řádně ukončí (FIN): krychle se zmenší a rozpadne na jiskry. Víc jisker = víc paketů, které spojení přeneslo, rychlejší jiskry = víc dat.
legend-rain-rst-title = Červený záblesk
legend-rain-rst-body = Spojení TCP se náhle přeruší (RST): červený záblesk s jiskrami.
legend-rain-wave-title = Vlna přes obrazovku
legend-rain-wave-body = Zpráva pro celou místní síť (např. ARP: „kdo má tuhle adresu?“). Vyšší vlna = víc takových zpráv za poslední sekundu.
legend-rain-glitch-title = Glitch
legend-rain-glitch-body = Obraz se roztrhne do červených pruhů, když Hlídač najde anomálii úrovně poplach (např. podvržené ARP brány nebo cizí DHCP server). Varování a informace obraz netrhají; zhruba za půl sekundy odezní.
legend-rain-labels-title = Popisky adres (I)
legend-rain-labels-body = U tvarů nejaktivnějších spojení: vzdálená adresa (jedno číslo na řádek), port a protokol a rozpoznané jméno.
legend-rain-ticker-title = Ticker (vlevo dole)
legend-rain-ticker-body = Jména a zprávy rozpoznané v provozu, vypisované, jak přicházejí: dotazy na jména, webové adresy, soubory, zařízení. Značka vlevo říká, odkud pocházejí.
legend-rain-bars-title = Pruhy tříd (vlevo nahoře)
legend-rain-bars-body = Podíl jednotlivých druhů provozu na bajtech za poslední sekundy, zvlášť síť a disk, nad nimi pakety a data za sekundu.
legend-rain-anomaly-panel-title = Panel anomálií (vpravo dole)
legend-rain-anomaly-panel-body = Jeden řádek na anomálii: čas od spuštění, závažnost (○ informace, ◆ upozornění, ● varování, ▲ poplach), co se stalo, a ×N, když se opakovala. Po poplachu se panel na pár sekund zvětší. Klik na řádek (nebo na panel) ukáže důkazy.
legend-rain-notice-title = Upozornění (oranžový ◆)
legend-rain-notice-body = Mezi informací a varováním: známé zařízení se vrátilo po dlouhé nepřítomnosti („Telefon je zpět po 2 h 14 min“) – z hlediska bezpečnosti důležité, může jít o klonovanou MAC nebo zařízení vracející se zvenku. Objeví se v panelu anomálií a v protokolu událostí s jemnou zvonkohrou – bez poplachu a bez trhání obrazu. Dobu nastavuje [watch.return] v konfiguraci.
legend-rain-sampling-title = zobrazeno 1:N
legend-rain-sampling-body = Když je paketů víc, než jde nakreslit, dostane tvar jen každý N-tý paket (vždy stejné pravidlo, nikdy náhoda). Kapky se nikdy neprořeďují.
legend-rain-demo-title = DEMO
legend-rain-demo-body = Data pocházejí z vestavěného generátoru, ne ze skutečné sítě. Profil home (výchozí) přehrává smyčku asi deseti minut; odznak jmenuje její fázi, např. „DEMO · skenování portů“. Inscenované útoky jsou obyčejné pakety, které musí detektory najít samy.
legend-quality-title = Předvolba kvality
legend-quality-body = Nízká, Střední, Vysoká nebo Ultra. Vyšší předvolby ukazují víc skutečných dat (nižší poměr vzorkování, delší historie trigramů) a kreslí ostřeji (plné rozlišení, bloom; Ultra kreslí v 1,5× a zmenšuje); žádná nepřidává efekt bez dat. Výchozí předvolba se vybere podle času GPU změřeného při startu a sníží se o stupeň, když snímková frekvence zůstane pod 30 fps – odznak pak říká „snížena“. V Nastavení lze předvolbu pevně zvolit.
legend-kiosk-title = KIOSK
legend-kiosk-body = Režim kiosku pro obrazovku ve vstupní hale (--kiosk): která scéna je na obrazovce a proč byla zvolena. „střídání“ = další scéna seznamu po uplynutí její doby ([kiosk] playlist, dwell; scéna bez svých dat se přeskočí); „anomálie: …“ = varování nebo poplach detektoru přepnul na scénu, která zvýrazňuje jeho zdroj, a ta zůstane nejméně anomaly_hold sekund. Nic se nevybírá náhodně; bez dat obraz stojí.
legend-kiosk-camera-title = Režijní kamera
legend-kiosk-camera-body = Jen v režimu kiosku ([kiosk] director_camera): ve 3D scénách se kamera pohybuje jen ke skutečným věcem – ke zdroji aktuální anomálie, k novému zařízení nebo k nejvytíženějšímu toku posledních 10 s, pokud nese aspoň čtvrtinu bajtů. Bez nich zůstane na celkovém pohledu a stojí. Pohyby jsou pomalé a každý cíl se drží aspoň 12 s (zdroj anomálie 20 s). Odznak kiosku říká, co sleduje („sleduje: …“, „celkový pohled“); cíl, který scéna nekreslí, ji nechá na celkovém pohledu.
legend-quiet-title = Noční klid
legend-quiet-body = Péče o obrazovku, ne data: v režimu kiosku se v nočním klidu ([kiosk] quiet_hours, místní čas, výchozí 22:00–07:00) celý obraz ztlumí na quiet_brightness a zvuk se vypne; odznak říká „noční klid“. Anomálie se přesto ukáže a po dobu svého držení vrátí plný jas, pak se obrazovka zase ztlumí.
legend-burnin-title = Ochrana proti vypálení
legend-burnin-body = Péče o obrazovku, ne data: v režimu kiosku se celý HUD každé 3 minuty posune o pár pixelů po pomalém kruhu (cyklus 27 minut) a pole HUD, jehož text se 10 minut nezměnil, se mírně ztlumí, dokud se nezmění. Chrání obrazovky běžící celé dny; o síti nic neukazuje.
legend-rain-promo-title = PROMO
legend-rain-promo-body = Promo režim pro videa: adresy, jména zařízení a souborů jsou nahrazené věrohodnými falešnými. Stejná skutečná hodnota má vždy stejnou falešnou.

## Panely a rozložení (M3)

help-group-panels = Panely
help-key-panel = další panel (k aktivnímu panelu se vztahují L, ?, S, 1–8 a V)
help-key-zoom = aktivní panel přes celou obrazovku a zpět
help-key-source = zdroj aktivního panelu: všechny, pak jednotlivé zdroje
help-key-scene = scéna aktivního panelu: 1 déšť, 2 vodopád, 3 trigramová krychle, 4 planetárium, 5 detektor srážek, 6 Yggdrasil (strom DNS), 7 hejna, 8 topologická mapa
help-key-filter = filtr trigramové kostky: vše / text / šifrované / komprimované / jeden tok
help-key-split = trigramová krychle: jedna krychle / LAN a Internet vedle sebe
help-key-group = topologická mapa: seskupit Internet podle poskytovatele / vlastníka / domény nejvyšší úrovně
help-mouse-click = klik
help-mouse-drag = tažení, kolečko
help-key-click = info karta objektu pod kurzorem nebo řádku anomálie (Esc ji zavře)
help-key-name = pojmenovat zařízení v místní síti z otevřené info karty (Enter uloží, Esc zruší)
help-key-drag = otáčení a přiblížení kamery 3D panelu
panel-title = { $n } · { $scene } · { $source }
panel-source-all = všechny zdroje
panel-source-missing = { $source } (neběží)
scene-waterfall = Vodopád
scene-trigram = Trigramová kostka
toast-layout = Rozložení { $layout }
toast-layout-reloaded = Rozložení znovu načteno z konfigurace: { $layout }
toast-layout-error = Chyba v konfiguraci – rozložení zůstává (viz log)
toast-source = Zdroj: { $source }
toast-name-saved = Jméno uloženo
toast-name-session = Jméno platí pro toto spuštění (ukládá se jen při živém zachytávání)
toast-name-removed = Jméno odstraněno
toast-name-lan-only = Pojmenovat lze jen zařízení v místní síti
toast-scene = Scéna: { $scene }
toast-scene-later = Scéna { $n } zatím není k dispozici
toast-filter = Filtr: { $filter }
toast-filter-none = Filtr (V) patří k trigramové kostce (klávesa 3)
toast-split-on = Trigramová krychle: LAN a Internet vedle sebe
toast-split-off = Trigramová krychle: jedna krychle
toast-topo-group = Topologická mapa: Internet seskupen podle: { $by }
toast-split-none = Rozdělený pohled (D) patří k trigramové krychli (klávesa 3)
toast-quality-lowered = Snímková frekvence pod 30 fps: kvalita snížena na { $preset }
menu-tagline = pasivní vizualizace sítě
menu-running = Běží: { $source }
menu-resume = Zpět k vizualizaci
menu-resume-hint = Zavře menu; { $source } běží dál (Esc, F10).
menu-demo = Spustit demo
menu-demo-hint = Syntetický provoz z vestavěného generátoru: bez přístupu k síti a bez práv k zachytávání. Vyberte profil domácnost nebo kancelář.
menu-profile-home = Domácnost
menu-profile-home-hint = Domácnost na zrcadlovém portu: skutečné pakety skutečným klasifikátorem, desetiminutová časová osa s inscenovanými útoky, které musí detektory najít.
menu-profile-office = Kancelář
menu-profile-office-hint = Vytížený kancelářský počítač: všechny třídy provozu najednou.
menu-live = Spustit živé zachytávání
menu-live-hint = Pasivně sleduje skutečné síťové rozhraní (nic se neodesílá). Předvybrané je rozhraní s výchozí trasou.
menu-live-unavailable = Živé zachytávání je zatím jen na Linuxu (demo a přehrávání pcap fungují všude).
menu-live-none = Nenalezena žádná síťová rozhraní.
menu-live-default = výchozí trasa
menu-replay = Přehrát soubor pcap
menu-replay-hint = Přehraje záznam pcap nebo pcapng jeho vlastní rychlostí.
menu-replay-path = Soubor
menu-replay-path-empty = (Enter pro zadání cesty)
menu-replay-path-hint = Enter, napište cestu k souboru .pcap nebo .pcapng, znovu Enter.
menu-replay-start = Spustit přehrávání
menu-replay-found = Nalezeno zde a ve Stažených:
menu-settings = Nastavení
menu-settings-hint = Jazyk, soukromí, zvuk, kvalita, rozvržení a co se stane při příštím startu. Ukládá se hned.
menu-set-lang = Jazyk
menu-set-privacy = Úroveň soukromí
menu-set-privacy-hint = Lab a office ukazují adresy a jména, stealth je skryje, promo je nahradí vymyšlenými (pro nahrávání obrazovky).
menu-set-scheme = Zvukové schéma
menu-set-volume = Hlasitost
menu-set-quality = Kvalita
menu-set-quality-hint = Vyšší předvolby ukazují víc skutečných dat a kreslí ostřeji. Automatická vybírá podle změřeného času GPU a pod 30 fps sníží stupeň.
menu-quality-auto = automaticky ({ $preset })
menu-set-layout = Výchozí rozvržení
menu-set-layout-hint = Panely na obrazovce: 1, 2, 1+2, 2x2 nebo 3x3 (za běhu přepíná G).
menu-set-start = Při startu
menu-set-start-hint = Co Bitfrost udělá při spuštění bez příkazu: ukáže toto menu, spustí demo, spustí živé zachytávání na rozhraní s výchozí trasou, nebo režim kiosku pro obrazovku ve vstupní hale (živé zachytávání přes celou obrazovku, demo tam, kde zachytávání nejde spustit, scény se střídají).
menu-start-menu = ukázat menu
menu-start-demo = spustit demo
menu-start-live = spustit živé zachytávání
menu-start-kiosk = spustit režim kiosku
menu-detectors = Detektory
menu-detectors-hint = Zapne nebo vypne jednotlivé detektory. Platí hned, i pro běžící zdroj, a ukládá se s nastavením.
menu-kiosk = Režim kiosku
menu-kiosk-hint = Obrazovka ve vstupní hale: které scény se střídají a jak dlouho, režijní kamera a noční klid. Ukládá se s nastavením; běžící kiosk změny převezme hned.
menu-kiosk-scene = Scéna: { $scene }
menu-kiosk-scene-hint = Ve střídání, nebo ne (číslo je její místo v seznamu). Alespoň jedna scéna zůstane.
menu-kiosk-in = ve střídání
menu-kiosk-out = mimo střídání
menu-kiosk-seconds = { $s } s
menu-kiosk-dwell = Doba scény
menu-kiosk-dwell-hint = Jak dlouho zůstane každá scéna ze seznamu, než ji vystřídá další, která má co ukázat.
menu-kiosk-hold = Držení anomálie
menu-kiosk-hold-hint = Nová anomálie přepne na scénu, která ukazuje její zdroj, a podrží ji alespoň takto dlouho.
menu-kiosk-camera = Režijní kamera
menu-kiosk-camera-hint = Ve 3D scénách se kamera pomalu přesune ke zdroji anomálie, k novému zařízení nebo k nejvytíženějšímu toku a když nic nevyčnívá, zůstane na celkovém pohledu. Vypnuto: kamera jen zarámuje celou scénu.
menu-kiosk-quiet-from = Noční klid od
menu-kiosk-quiet-until = Noční klid do
menu-kiosk-quiet-hint = Místní čas. V nočním klidu se obraz ztlumí a zvuk vypne; anomálie se přesto ukáže v plném jasu po dobu svého držení.
menu-kiosk-brightness = Jas v nočním klidu
menu-kiosk-brightness-hint = Jas celé obrazovky v nočním klidu.
scheme-ambient = Ambient
scheme-ambient-hint = Akordy podle mixu provozu a fáze, jas podle propustnosti, stereo podle původu (LAN vlevo, Internet vpravo), řídké tóny z jednotlivých událostí.
scheme-retro = Retro terminál
scheme-retro-hint = Krátká pípnutí a cvaknutí pro tytéž skutečné události, bez padu.
scheme-minimal = Minimální
scheme-minimal-hint = Jen anomálie (poplašný motiv) a vrácená zařízení (zvonkohra).
scheme-off = Vypnuto
scheme-off-hint = Bez zvuku.
menu-devices = Zařízení
menu-devices-hint = Zařízení známá z dřívějších živých zachytávání: pojmenujte je, zapněte či vypněte upozornění na návrat, označte je jako známá.
menu-devices-hidden = Při úrovni soukromí { $level } se zařízení nevypisují.
menu-devices-none = Zatím žádná zařízení – živé zachytávání si zapamatuje, co uvidí.
menu-device-unnamed = nepojmenované zařízení
menu-device-last = naposledy { $time }
menu-device-randomized-short = náhodná MAC
menu-device-not-known-short = neznámé
menu-device-no-alert-short = bez upozornění na návrat
menu-device-title = Zařízení
menu-device-name = Jméno
menu-device-noname = (žádné – Enter pro zadání)
menu-device-name-hint = Vaše jméno zařízení; ukazuje se u jeho uzlu a v kartě místo adresy.
menu-device-alert = Upozornění na návrat
menu-device-alert-hint = Oranžové upozornění, když se zařízení vrátí po dlouhé nepřítomnosti. Platí od příštího živého startu.
menu-device-known = Známé
menu-device-known-hint = Vypnuto: zařízení se bere jako nikdy neviděné a znovu se hlásí jako nové. Platí od příštího živého startu.
menu-device-mac = Adresa MAC
menu-device-vendor = Výrobce
menu-device-randomized = Náhodná adresa
menu-device-names = Ohlášená jména
menu-device-first = Poprvé viděno
menu-device-last-seen = Naposledy viděno
menu-device-iface = Rozhraní
menu-on = zapnuto
menu-off = vypnuto
menu-yes = ano
menu-no = ne
menu-about = O programu
menu-about-hint = Co Bitfrost dělá a nedělá, doporučený hardware, stránka projektu a jak ho podpořit.
menu-about-what-title = Co Bitfrost dělá
menu-about-what = Bitfrost pasivně poslouchá provoz síťového rozhraní (nebo přehrává demo či soubor pcap) a kreslí pakety, toky a anomálie, které skutečně vidí. Každý tvar, barva, zvuk a číslo pochází ze skutečných dat; nic není vymyšlené pro efekt.
menu-about-not = Nic neodesílá, nic neblokuje a nic nemění: není to firewall, systém prevence průniků ani skener. Šifrovaný obsah zůstává šifrovaný; Bitfrost vidí velikosti, časování, adresy a jména, která jdou nešifrovaně.
menu-about-limits = Meze: na přepínané síti vidí jen provoz tohoto počítače a broadcast s multicastem (ostatní zařízení vyžadují zrcadlový port). Při více událostech, než lze nakreslit, vzorkuje a říká to („1:N“). Detektor hlásí, co vypadá neobvykle, ne důkaz útoku.
menu-about-hw-title = Doporučený hardware (změřeno)
menu-about-hw-1050 = NVIDIA GTX 1050 Ti: 60 fps při 2560×1440 ve všech scénách.
menu-about-hw-hd520 = Intel HD Graphics 520: přes 30 fps při Full HD ve scéně déšť.
menu-about-hw-warp = Softwarové vykreslování (WARP, bez GPU): asi 15 fps v omezeném režimu.
menu-about-hw-note = Předvolba kvality se řídí změřeným časem GPU.
menu-about-repo = Stránka projektu
menu-about-copy = Kopírovat adresu Bitcoin
menu-about-donate = Podpořte projekt (Bitcoin)
menu-note-copied = Adresa Bitcoin zkopírována do schránky.
menu-note-opened = Otevírám stránku projektu v prohlížeči.
menu-copy-failed = Schránku nelze použít ({ $error }); adresa je pod QR kódem.
menu-launch-failed = Nelze spustit: { $error }
menu-back = Zpět
menu-quit = Konec
menu-quit-hint = Ukončí Bitfrost (Q funguje všude).
menu-keys = ↑ ↓ výběr · Enter potvrdit · ← → změnit · Esc zpět · Q konec
menu-keys-edit = Pište · Enter uložit · Esc zrušit
toast-group-none = Seskupení (O) patří k topologické mapě (klávesa 8)
legend-section-panels = Panely, info karta, bullet time
legend-section-waterfall = Vodopád
legend-section-trigram = Trigramová kostka
legend-panel-title-title = Titulek panelu (vpravo nahoře)
legend-panel-title-body = Číslo panelu, scéna a zdroj, který ukazuje. Pod ním stavový řádek scény.
legend-panel-active-title = Rámeček aktivního panelu
legend-panel-active-body = Při více panelech jasný rámeček označuje aktivní: k němu se vztahují klávesy L, ?, S, 1–8, V a bullet time. Přesouvá ho Tab nebo klik.
legend-info-card-title = Info karta
legend-info-card-body = Klikněte na libovolný objekt: protokol, protějšek, jméno, objem, stáří, třída a entropie toku, ze kterého vznikl. Zařízení v místní síti ukáže své jméno (N ho pojmenuje) nebo výrobce; „náhodná MAC“ označuje lokálně spravovanou adresu: jména, paměť známých zařízení i hlášení návratu se řídí MAC adresou, takže zařízení, které MAC mění, se objeví jako nové. „možná <jméno>“ je jen nápověda podle stejného ohlášeného jména, nic se neslučuje. Ve stealth skryté, v promo vymyšlené.
legend-bullet-time-title = Bullet time (mezerník)
legend-bullet-time-body = Vše se zastaví, kamera aktivního panelu pomalu krouží kolem zmrazeného okamžiku. Čítače běží dál; potom scéna pokračuje od teď, zmeškané události se nepřehrávají.

## Vodopád (scéna 2)

wf-axis-port = port →
wf-axis-time = ← čas
wf-status = posledních { $seconds } s · řádek { $row } s · nejvyšší buňka { $peak }
legend-wf-row-title = Jeden řádek = čtvrt sekundy
legend-wf-row-body = Každý řádek ukazuje provoz za 0,25 s, nejnovější vzadu; řádky se posouvají dopředu, je vidět minuta. Výška = bajty v buňce (logaritmicky).
legend-wf-color-title = Barva sloupku
legend-wf-color-body = Druh provozu s nejvíce bajty v buňce, barvy jako v dešti.
legend-wf-lanes-title = Pruhy známých služeb
legend-wf-lanes-body = Vlevo pevné pruhy pro známé služby (ssh, dns, http, https, smb…), popsané na ose.
legend-wf-log-title = Ostatní porty
legend-wf-log-body = Všechny ostatní porty vpravo od pruhů, v logaritmickém měřítku až do 65535.
legend-wf-age-title = Prázdné buňky
legend-wf-age-body = Kreslí se jen buňky s provozem. Bez dat je vodopád prázdný, podlaha a osy stojí.
legend-wf-scan-title = Diagonální hřbet = skenování portů
legend-wf-scan-body = Někdo zkouší mnoho portů jeden po druhém: hřbet běží šikmo přes porty.
legend-wf-beacon-title = Řada teček = maják
legend-wf-beacon-body = Spojení, které se v pevném intervalu hlásí domů: pravidelně rozmístěné tečky v jednom pruhu.

## Trigramová kostka (scéna 3)

tri-status = entropie { $entropy } b/B · tisknutelné { $printable } % · vzorky 1:{ $n } · { $filter }
tri-filter-all = vše
tri-filter-text = text
tri-filter-encrypted = šifrované
tri-filter-compressed = komprimované
tri-filter-flow = jeden tok
tri-region-text = ASCII text
tri-region-low = nulové / nízké bajty
tri-region-fog = rovnoměrná mlha = šifrované nebo komprimované
tri-side-lan = LAN
tri-side-internet = Internet
tri-cap-none = za poslední sekundu žádné vzorky
tri-cap-uniform = { $p } % rovnoměrné
tri-cap-text = { $p } % text
tri-cap-binary = { $p } % binární
tri-cap-mixed = smíšené
tri-cap-mostly-encrypted = většinou šifrované
tri-cap-mostly-compressed = většinou komprimované
tri-cap-mostly-random = většinou náhodně vypadající
tri-cap-mostly-text = většinou text
tri-cap-mostly-binary = většinou binární
legend-tri-point-title = Bod = tři bajty
legend-tri-point-body = Každé tři po sobě jdoucí bajty (a, b, c) vzorku obsahu jsou bod v krychli 256 × 256 × 256: poloha je hodnota bajtů a nic jiného (rohy nejsou místa v síti). Barva říká, odkud paket přišel. Body vyblednou do 8 s.
legend-tri-text-title = Oblast ASCII textu
legend-tri-text-body = Zelený vnitřní rámeček je podkrychle tisknutelných znaků 0x20–0x7E: čitelný text (HTTP, jména v DNS, logy) se shlukuje uvnitř.
legend-tri-binary-title = Roviny a čáry = binární struktury
legend-tri-binary-body = Hlavičky a pevná pole binárních protokolů kreslí krychlí roviny a čáry.
legend-tri-low-title = Oblast nulových / nízkých bajtů
legend-tri-low-body = Jantarový rohový rámeček obsahuje bajty pod 0x20: nulovou výplň, řídicí znaky a malá binární pole. Samotné nuly jsou tečka v 0, 0, 0.
legend-tri-fog-title = Rovnoměrná mlha = šifrované nebo komprimované
legend-tri-fog-body = Šifrovaná a komprimovaná data vypadají náhodně: jejich body vyplní celou krychli rovnoměrně (komprimovaná data mají slabou strukturu).
legend-tri-lan-title = LAN unicast
legend-tri-lan-body = Vzorek paketu, jehož protějšek je zařízení v místní síti (soukromá adresa, unicast).
legend-tri-multicast-title = Multicast / broadcast
legend-tri-multicast-body = Vzorek paketu poslaného skupině multicast nebo jako broadcast (mDNS, SSDP, DHCP, …).
legend-tri-internet-title = Internet
legend-tri-internet-body = Vzorek paketu, jehož protějšek má veřejnou adresu.
legend-tri-origin-unknown-title = Původ neznámý
legend-tri-origin-unknown-body = Ke vzorku zatím není záznam toku: jeho původ se nehádá.
legend-tri-caption-title = Živý komentář
legend-tri-caption-body = Shrne vzorky za poslední sekundu do čísel podle třídy obsahu ze sondy, např. „88 % rovnoměrné: většinou šifrované · 7 % text“; „většinou“ od 60 %, jinak „smíšené“.
legend-tri-split-title = Rozdělený pohled (D)
legend-tri-split-body = Dvě krychle vedle sebe: vlevo LAN (unicast i multicast), vpravo Internet, každá se svým komentářem. Vzorky neznámého původu nejsou v žádné.
legend-tri-cube-title = Krychle a její oblasti
legend-tri-cube-body = Roh 00 = bajty 0, 0, 0; osy a, b, c vedou do 255. Rámečky vyznačují oblast ASCII textu a oblast nulových / nízkých bajtů.
legend-tri-filter-title = Filtr (V)
legend-tri-filter-body = Vše / text / šifrované / komprimované / jeden tok (tok z poslední info karty).
legend-tri-stats-title = Živé statistiky
legend-tri-stats-body = Průměrná entropie posledních vzorků (0–8 bitů na bajt) a podíl bodů uvnitř tisknutelné podkrychle.
legend-tri-sampling-title = Vzorky 1:N
legend-tri-sampling-body = Sonda bere prvních 64 bajtů každého 8. paketu toku (s omezením rychlosti); při příliš mnoha vzorcích kostka kreslí jen každý N-tý. N je celkový poměr.

## Info karta (klik)

card-title = Tok
card-protocol = protokol
card-peer = protějšek
card-name = jméno
card-device = zařízení
card-name-edit = nové jméno
card-provider = Poskytovatel
card-this-host = Tento počítač
card-gateway = Brána
card-volume = objem
card-volume-value = { $total } (příchozí { $down }, odchozí { $up })
card-age = stáří
card-age-value = { $age } (nečinný { $idle })
card-class = třída
card-entropy = entropie
card-events = události
card-events-value = { $packets ->
    [one] { $packets } paket
    [few] { $packets } pakety
   *[other] { $packets } paketů
  }, poprvé v { $first }
card-rtt = RTT
card-rtt-unknown = neměřeno
card-rtt-value = min { $min } / vyhlazené { $srtt } ({ $n ->
    [one] { $n } vzorek
    [few] { $n } vzorky
   *[other] { $n } vzorků
  })
card-rtt-mirror = min { $min } / vyhlazené { $srtt } mezi oběma hosty (zrcadlený port, { $n ->
    [one] { $n } vzorek
    [few] { $n } vzorky
   *[other] { $n } vzorků
  })
card-source = zdroj
card-hidden = skryto (soukromí)
card-expired = tok skončil, jeho statistiky vypršely
card-disk-read = čtení z disku
card-disk-write = zápis na disk
card-hint-trigram = V v trigramové kostce: jen tento tok
card-hint-name = N pojmenuje toto zařízení
card-hint-name-edit = Napište jméno · Enter uloží · Esc zruší
card-hint-close = Esc nebo klik jinam kartu zavře
legend-sound-title = Zvuk (vpravo nahoře)
legend-sound-body = Provoz zní i jako hudba, jen ze skutečných událostí. Ambient (výchozí): pad, jehož akord sleduje mix provozu a fázi (ticho, klid, běžný, rušný) a mění se jen na hranici taktu, když se změní; vyšší propustnost ho zjasní, ne zesílí; ustálené toky drží tiché tóny; jednotlivé události (nové spojení, odpověď DNS, soubor, broadcast) jsou řídké tóny ve stupnici; stereo podle původu – LAN vlevo, Internet vpravo, multicast uprostřed. Anomálie zahraje poplašný motiv (jediné tóny mimo tóninu), vrácené zařízení tichou zvonkohru. Retro terminál: krátká pípnutí a cvaknutí; Minimální: jen anomálie a návraty; Vypnuto: nic (Nastavení, [audio] scheme). Při více událostech než tónů hraje každá N-tá („zvuk 1:N“). „zvuk 50 %“ při hraní, „ztlumeno“ po M nebo --mute, „bez zařízení“ bez zvukového výstupu. + a - mění hlasitost.
gpu-low-scale = málo paměti GPU – poloviční rozlišení
gpu-low-bloom = málo paměti GPU – poloviční rozlišení, bez záře
gpu-low-trails = málo paměti GPU – poloviční rozlišení, bez záře a stop
hud-reduced = omezený režim: { $reason }
quality-low = Nízká
quality-medium = Střední
quality-high = Vysoká
quality-ultra = Ultra
hud-quality = kvalita { $preset }
hud-quality-lowered = kvalita { $preset } · snížena (fps < 30)
gpu-exhausted = paměť GPU vyčerpána – panely se nekreslí

## Planetárium (scéna 4)

scene-planetarium = Planetárium
legend-section-planetarium = Planetárium
pl-no-rtt = RTT neměřeno
pl-sun = tento počítač
this-host = tento počítač
this-host-inferred = odvozeno z provozu
mode-host = hostitel
mode-mirror = zrcadlený port
mode-why-forced = nastaveno přes --mode
mode-why-no-address = rozhraní nemá adresu
mode-why-quiet = jeho adresy v { $share } % paketů
mode-why-own = jeho adresy v { $share } % paketů
mode-why-learning = rozhoduje prvních 30 s
mode-why-dominant = záznam: jedna adresa v { $share } % paketů
mode-why-no-dominant = záznam: žádná adresa nepřevládá ({ $share } %)
mode-why-demo = demo
pl-gateway = brána
pl-observed = pozorovaná síť
pl-no-gateway = bránu nelze odvodit
gw-inferred = odvozeno
gw-forced = zadáno přes --gateway
gw-evidence-dests = { $n ->
    [one] { $n } adresa mimo podsíť za její MAC
    [few] { $n } adresy mimo podsíť za její MAC
   *[other] { $n } adres mimo podsíť za její MAC
}
gw-evidence-dhcp = DHCP volba router
gw-evidence-arp = ARP
card-gateway-evidence = Důkazy
help-mode = Režim zachytávání: { $mode }. Volby při startu: --mode auto | host | mirror, --gateway, --local-net
help-kiosk = Režim kiosku: scény se střídají podle seznamu v [kiosk]; anomálie přepne na scénu, která ukazuje její zdroj. Ve 3D scénách režijní kamera sleduje skutečné věci (odznak říká co). Noční klid ztlumí obraz i zvuk; HUD se proti vypálení mírně posouvá. F10 / Esc otevře menu.
pl-rtt-none = RTT –
pl-status = hostů { $planets } · s RTT { $measured } · komety 1:{ $n } · { $rate }
legend-pl-sun-title = Hvězda = tento počítač (zrcadlený port: brána)
legend-pl-sun-body = Velikost a jas = celková propustnost za poslední sekundu. Bez provozu svítí slabě a stojí. Na zrcadleném portu žádný „tento počítač“ není: hvězda je brána odvozená z provozu, nebo „pozorovaná síť“, když bránu odvodit nelze.
legend-pl-planet-title = Planeta = vzdálený host
legend-pl-planet-body = Velikost = bajty vyměněné s ním za poslední minutu. Barva = druh provozu s nejvíce bajty.
legend-pl-orbit-title = Poloměr dráhy = RTT
legend-pl-orbit-body = Nejnižší naměřená doba odezvy k hostu, logaritmicky: kružnice 1, 10 a 100 ms. Blízké servery obíhají těsně, druhý konec světa daleko. Měřeno pasivně (TCP handshake a ACK, DNS, ping, QUIC) – Bitfrost nikdy nic neposílá.
legend-pl-no-rtt-title = Čárkovaná vnější kružnice = RTT neměřeno
legend-pl-no-rtt-body = Host bez jediného vzorku RTT čeká na této kružnici, nikdy ve vymyšlené vzdálenosti.
legend-pl-motion-title = Pohyb po dráze = data
legend-pl-motion-body = Planeta postupuje úměrně přeneseným bajtům (celá otočka na 8 MB). Nečinný host stojí.
legend-pl-ice-title = Ledový prstenec = šifrováno
legend-pl-ice-body = Většina bajtů hostu za poslední minutu byla šifrovaná (TLS, QUIC, VPN, SSH).
legend-pl-moon-title = Měsíce = aktivní spojení
legend-pl-moon-body = Jeden měsíc za každé spojení k hostu s paketem za posledních 10 s (nejvýš 12 nejvytíženějších). Měsíc se posune o pevný krok za paket, jeho rychlost je tedy počet paketů za sekundu.
legend-pl-comet-title = Komety = pakety
legend-pl-comet-body = Paket letící mezi hvězdou a planetou: ven = odeslaný námi, dovnitř = přijatý.
legend-pl-life-title = Nový host, umlklý host
legend-pl-life-body = Nový host se zformuje z prstence prachu. Host, který minutu mlčí, do 5 s zmizí.
legend-pl-scanner-title = Bludné těleso = skener
legend-pl-scanner-body = Host, který během 5 s zkouší mnoho portů (nebo je hlášen jako anomálie), opustí dráhu a letí přímo soustavou s červenými kometami. Pohybuje se jen se svými pokusy.
legend-pl-labels-title = Popisky
legend-pl-labels-body = Nejvytíženější planety (ve větším panelu víc) a k nim vybrané, nové a anomální ukazují jméno, adresu a RTT. Jméno je jméno serveru (SNI), jméno, které zařízení ohlásilo (mDNS, DHCP), odpověď DNS, nebo výrobce síťové karty zařízení v LAN. Ve stealth skryté, v promo vymyšlené.
legend-pl-sampling-title = komety 1:N
legend-pl-sampling-body = Při více paketech, než komety stačí ukázat, se kreslí každý N-tý paket (vždy stejné pravidlo). Při více než 200 hostech každá N-tá planeta v pořadí adres.

## Detektor srážek (scéna 5)

scene-collider = Detektor srážek
legend-section-collider = Detektor srážek
col-layer-tracker = dráhová komora L2/L3
col-layer-calo = kalorimetr L4
col-layer-muon = mionové komory L7
col-status = srážek { $rate }/s · dráhy 1:{ $n } · triggery { $triggers }
legend-col-collision-title = Záblesk uprostřed = nové spojení
legend-col-collision-body = Každé nové spojení je srážka ve středu; větší první paket dá větší záblesk.
legend-col-track-title = Dráha = jeden paket
legend-col-track-body = Prvních 8 paketů spojení, pak každý 16. Barva = druh provozu; dráha se vykreslí za 0,35 s a do 2,5 s pohasne.
legend-col-curvature-title = Zakřivení = velikost paketu
legend-col-curvature-body = Velké pakety letí skoro rovně, malé se stočí do smyčky.
legend-col-charge-title = Strana ohybu = směr
legend-col-charge-body = Přijaté pakety se ohýbají na jednu stranu, odeslané na druhou – jako náboje v magnetickém poli.
legend-col-jet-title = Jet = jedno spojení
legend-col-jet-body = Dráhy jednoho spojení vylétají kolem stejného úhlu odvozeného ze spojení (pro stejné spojení vždy stejného).
legend-col-hits-title = Tečky v dráhové komoře = zásahy vrstev (L2/L3)
legend-col-hits-body = Místa, kde dráha protne jednu ze tří vrstev dráhové komory.
legend-col-calo-title = Věže kalorimetru = bajty podle portu (L4)
legend-col-calo-body = Jedna věž na pruh portů (známé služby, pak logaritmická stupnice). Výška = bajty posledních sekund (během sekund opadají), barva = druh provozu s nejvíce bajty.
legend-col-muon-title = Zlatý kroužek v mionových komorách = známý protokol (L7)
legend-col-muon-body = Spojení s rozpoznaným aplikačním protokolem (dns, tls, quic…) zanechá zásah ve svém úhlu na vnějším plášti, popsaný protokolem.
legend-col-trigger-title = TRIGGER
legend-col-trigger-body = Zajímavé události: nové jméno serveru (SNI), nový soubor, anomálie. Červená značka s textem v úhlu spojení na 4 s; jeho dráhy se kreslí jasněji.
legend-col-layers-title = Rám detektoru
legend-col-layers-body = Statický: kružnice dráhové komory (L2/L3), kalorimetr (L4), osmiboký mionový plášť (L7) a osa svazku. Bez paketů se nic nehýbe.
legend-col-sampling-title = dráhy 1:N
legend-col-sampling-body = Při více paketech, než detektor stačí kreslit, dostane dráhu každý N-tý způsobilý paket (vždy stejné pravidlo); N je celkový poměr paketů k drahám.

hud-sound-shown = zvuk 1:{ $n }
demo-phase-evening = večer, klid
demo-phase-stream = streamování
demo-phase-calm = klid
demo-phase-port-scan = skenování portů
demo-phase-music = hudba
demo-phase-update = aktualizace firmwaru
demo-phase-new-device = nové zařízení
demo-phase-arp-spoof = podvržené ARP
demo-phase-rogue-dhcp = cizí DHCP server
demo-phase-dns-tunnel = DNS tunel
demo-phase-llmnr = otrávené LLMNR
demo-phase-backup = záloha
demo-phase-night = noc, klid

legend-labels-title = Popisky
legend-labels-body = Všechny scény popisují jedním stylem: text na tmavém poloprůhledném zaobleném podkladu. Popisek, který musel od svého objektu odsunout, s ním spojuje tenká čára. Popisky se nikdy nepřekrývají navzájem ani s HUD; bez místa vypadne ten nejméně aktivní.
legend-camera-title = Záběr kamery
legend-camera-body = Ve 3D scénách kamera vtěsná aktuální obsah do panelu. Posune se jen při změně obsahu (objeví se nebo zmizí hostitel, větev, pták) a pak se zastaví; sama od sebe se nehýbe. Tažením otáčíte, kolečko přibližuje nad rámec záběru, R vrací.

## Yggdrasil (scéna 6)

scene-yggdrasil = Yggdrasil
legend-section-yggdrasil = Yggdrasil, strom DNS
yg-root = resolver
yg-nx = NXDOMAIN
yg-empty = prázdná odpověď
yg-error = chyba
yg-unanswered = bez odpovědi
yg-ttl = TTL { $s } s
yg-tunnel = vypadá jako DNS tunel
yg-tunnel-client = klient { $client }
yg-no-plain = za posledních { $s } s žádné nešifrované DNS
yg-encrypted-note = DNS přes HTTPS / TLS je šifrované a nelze ho zobrazit
yg-encrypted = šifrované DNS toky (DoH / DoT): { $n }
yg-status = { $names } jmen · { $rate } dotazů/min · NXDOMAIN { $nx } · pulzy 1:{ $n } · listy 1:{ $ln }
legend-yg-root-title = Kořen = resolver
legend-yg-root-body = Tady začíná každý dotaz DNS, mDNS a LLMNR, který sonda vidí. Velikost roste s dotazy posledních pěti minut. Když minutu nepřijde žádné nešifrované DNS, kořen to oznámí: DNS přes HTTPS / TLS je šifrované a nelze ho zobrazit; uvede se počet šifrovaných DNS toků (DoT, DoH ke známým resolverům).
legend-yg-branch-title = Větev = část jména
legend-yg-branch-body = Dotaz na api.github.com vyroste kořen → com → github.com → api.github.com. Žádná větev neexistuje bez skutečného dotazu. Tloušťka = dotazy na jména ve větvi za posledních pět minut (logaritmicky). Nová větev vyroste během sekundy.
legend-yg-leaf-title = Zelený list = zodpovězené jméno
legend-yg-leaf-body = Jméno dostalo odpověď se záznamy. Velikost listu = dotazy na toto jméno za posledních pět minut; při příchodu odpovědi list blikne.
legend-yg-pending-title = Bílý pupen = čeká, šedý pupen = bez odpovědi
legend-yg-pending-body = Bílý pupen je dotaz, který ještě čeká na odpověď. Když do 5 s žádná nepřijde, pupen zešedne.
legend-yg-nx-title = Červený kroužek = NXDOMAIN
legend-yg-nx-body = Resolver říká, že jméno neexistuje – překlep, automatická sonda (wpad, isatap) nebo vymyšlené jméno, které stojí za pohled.
legend-yg-empty-title = Bledý kroužek = prázdná odpověď, oranžový = chyba
legend-yg-empty-body = Bledý: jméno existuje, ale nemá záznam požadovaného typu (NODATA, často IPv6). Oranžový: resolver selhal nebo odmítl (SERVFAIL, REFUSED…).
legend-yg-ttl-title = Žlutý list, padající list = TTL
legend-yg-ttl-body = Odpověď platí po dobu svého TTL. List zežloutne v jeho poslední pětině a spadne, když vyprší. Negativní a nezodpovězené listy spadnou minutu po posledním dotazu. Holá větev odejde s posledním listem.
legend-yg-graft-title = Čárkovaný azurový oblouk = roub CNAME
legend-yg-graft-body = Jméno je alias: jeho cíl vyroste tam, kam ve stromu patří (často CDN), a roub je spojí. Alias žije, dokud platí nejkratší záznam jeho řetězce.
legend-yg-pulse-title = Světelný pulz = dotaz
legend-yg-pulse-body = Každý dotaz pošle pulz od kořene po větvi až k listu.
legend-yg-tunnel-title = Červená větev = vypadá jako DNS tunel
legend-yg-tunnel-body = Watcher naměřil, že jeden klient posílá pod touto doménou mnoho různých, dlouhých, zakódovaně vypadajících jmen nebo hodně dat. Větev i všechna jména pod ní jsou červené ještě 60 s po poslední zprávě; popisek jmenuje doménu a klienta. Jména samotná se nepopisují. Vypadá to jako tunel, důkaz to není. Posuzuje se jen nešifrované DNS: DNS přes HTTPS / TLS (DoH, DoT) je šifrované a pokryté není.
legend-yg-labels-title = Popisky
legend-yg-labels-body = Resolver, domény nejvyšší úrovně a jména s nejvíce dotazy (ve větším panelu víc), k tomu vybraná, nová a NXDOMAIN, se stavem nebo zbývajícím TTL. Ve stealth skryté, v promo vymyšlené.
legend-yg-sampling-title = pulzy 1:N, listy 1:N
legend-yg-sampling-body = Při více dotazech, než pulzy zvládnou, dostane pulz každý N-tý dotaz; při více než 2 500 listech se kreslí každý N-tý v pořadí jmen (vždy stejné pravidlo).

## Hejna (scéna 7)

scene-flocks = Hejna
legend-section-flocks = Hejna
fl-lan = LAN
fl-nest = { $class } · { $n }
fl-predator = dravec (anomálie)
fl-pps = { $pps } paketů/s
fl-status = { $birds } ptáků · { $flocks } hejn · { $predators } dravců · ptáci 1:{ $n }
legend-fl-bird-title = Pták = jedno aktivní spojení
legend-fl-bird-body = Každé spojení s paketem za posledních 15 s je pták. Velikost = bajty spojení (logaritmicky), barva = druh provozu.
legend-fl-speed-title = Rychlost letu = pakety za sekundu
legend-fl-speed-body = Pakety spojení za sekundu za poslední dvě sekundy. Spojení bez paketů visí na místě – bez dat se nic nehýbe.
legend-fl-flock-title = Hejno a hnízdo = druh provozu
legend-fl-flock-body = Spojení stejného druhu se shromáždí kolem svého hnízda. Krouží kolem něj (směr a vzdálenost podle spojení samého), drží se středu a směru hejna a odstup od sousedů – pevná pravidla, žádná náhoda.
legend-fl-takeoff-title = Vzlet: LAN uprostřed nebo okraj
legend-fl-takeoff-body = Spojení otevřené z naší strany vzlétne z kruhu LAN uprostřed; spojení otevřené druhou stranou přilétne z okraje. V obou případech doletí do 2,5 s na své místo u hnízda – reakce na nové spojení; potom ho hýbou jen jeho pakety.
legend-fl-landing-title = Přistání = spojení skončilo
legend-fl-landing-body = Po FIN nebo RST, nebo po 15 s bez paketu, pták do 2 s klesne na zem a zmizí.
legend-fl-predator-title = Červený dravec = anomálie
legend-fl-predator-body = Pakety označené detektory (skenování portů, nové zařízení) tvoří jednoho dravce na útočící stroj. K nejbližšímu hejnu se pohybuje jen se svými označenými pakety; ptáci v jeho čárkovaném kruhu se rozprchnou, tak rychle, jak je dravec aktivní. Zmizí 10 s po posledním označeném paketu.
legend-fl-labels-title = Popisky
legend-fl-labels-body = LAN, každé hnízdo s druhem a počtem ptáků, dravci s adresou útočníka a nejrychlejší ptáci se jménem nebo adresou a pakety za sekundu. Ve stealth skryté, v promo vymyšlené.
legend-fl-sampling-title = ptáci 1:N
legend-fl-sampling-body = Při více než 2 000 aktivních spojeních je ptákem každé N-té spojení (v pevném pořadí).
scene-topology = Topologická mapa
legend-section-topology = Topologická mapa
topo-status = LAN { $lan } · Internet { $internet } · nečinné { $idle } · toky { $flows } · podle: { $by } · hostitelé 1:{ $n }
topo-by-provider = poskytovatel (AS)
topo-by-owner = vlastník
topo-by-tld = doména nejvyšší úrovně
topo-lan = LAN
topo-internet = Internet
topo-gateway = brána
topo-subnet = { $subnet } · zařízení: { $n }
topo-subnet-behind = { $subnet } · za bránou · hosté: { $n }
topo-no-address = zatím bez adresy · { $n }
topo-switch = přepínač ({ $proto })
topo-port = port { $port }
topo-multicast = multicast / broadcast
topo-group = { $name } · { $n }
topo-group-unknown = neznámé
topo-demo-data = demo data
topo-alert = zdroj anomálie
topo-new-device = nové zařízení
topo-returned = zpět po nepřítomnosti
topo-last-seen = naposledy viděno před { $ago }
legend-topo-table-title = Stůl: LAN a Internet
legend-topo-table-body = Mapa všech hostitelů, které záznam viděl, shora: místní síť na levé polovině, Internet na pravé, brána mezi nimi. Nic nemizí: hostitel na mapě zůstane, i když utichne.
legend-topo-gateway-title = Brána
legend-topo-gateway-body = Zařízení, jehož MAC adresa nese provoz do Internetu (router). Je středem své podsítě; toky do Internetu vedou přes ni. Na zrcadleném portu je odvozená (nejvíc adres mimo podsíť za její MAC, DHCP volba router, ARP) a tak označená; další brány jsou popsané na svém místě. Určit ji lze přes --gateway. Popisek nese adresu brány z routovací tabulky a její vlastní MAC, nikdy adresu hosta za ní.
legend-topo-lan-host-title = Zařízení v LAN
legend-topo-lan-host-body = Zařízení v místní síti, pojmenované vaším jménem (N v info kartě), ohlášeným jménem z mDNS / DHCP nebo výrobcem síťové karty, jinak adresou. Kliknutím otevřete jeho info kartu.
legend-topo-subnet-title = Podsíť
legend-topo-subnet-body = Zařízení jsou seskupena podle podsítě (IPv4 /24, IPv6 /64): podsíť brány v obloucích kolem ní, ostatní podsítě jako vlastní kruhy, v pořadí adres. Privátní podsíť dosažená přes bránu je vlastní skupina označená „za bránou“: její hosté přicházejí s MAC routeru, proto jsou zobrazeni podle adresy.
legend-topo-switch-title = Přepínač
legend-topo-switch-body = Čtvercový rámeček: přepínač, který se sám ohlásil (LLDP, CDP nebo STP BPDU), se jménem a portem, pokud je uvedl. Přepínače se nikdy neodvozují z provozu.
legend-topo-net-host-title = Hostitel v Internetu
legend-topo-net-host-body = Vzdálený hostitel s veřejnou adresou, pojmenovaný jménem serveru (TLS SNI, DNS), které k němu bylo vidět, jinak adresou.
legend-topo-provider-title = Seskupeno podle poskytovatele (O)
legend-topo-provider-body = Hostitelé v Internetu ve skupinách podle autonomního systému (poskytovatele či organizace, která adresu ohlašuje) z offline tabulky přibalené k Bitfrostu: data IP → ASN od DB-IP.com, CC BY 4.0, snímek 2026-12. Klávesa O přepíná poskytovatel → vlastník → doména nejvyšší úrovně.
legend-topo-demo-providers-title = Demo poskytovatelé (demo data)
legend-topo-demo-providers-body = Demo používá dokumentační adresy, které nepatří žádnému skutečnému poskytovateli. Jen se zdrojem demo dostanou vymyšlené poskytovatele (čísla AS vyhrazená pro dokumentaci), aby šlo ukázat seskupení podle poskytovatele; takové skupiny a řádky info karty jsou označené „demo data“. Živé zachytávání a přehrávání používá jen skutečný snímek IP→ASN.
legend-topo-owner-title = Seskupeno podle vlastníka (O)
legend-topo-owner-body = Hostitelé v Internetu podle organizace, která provozuje jméno serveru, z ručně vedené tabulky přípon jmen (např. *.googlevideo.com → Google). Uvedeny jsou jen domény, které organizace sama provozuje.
legend-topo-tld-title = Seskupeno podle domény nejvyšší úrovně (O)
legend-topo-tld-body = Hostitelé v Internetu podle poslední části jména serveru: .cz, .com, .eu, …
legend-topo-unknown-title = Neznámá skupina
legend-topo-unknown-body = Čárkovaný kruh: hostitelé bez zdroje dat pro aktuální klíč (bez AS v tabulce, bez jména serveru, bez uvedeného vlastníka). Skupina se nikdy nehádá.
legend-topo-multicast-title = Multicast / broadcast
legend-topo-multicast-body = Skupinové adresy (mDNS, SSDP, DHCP, broadcast) jsou kroužky v řadě za bránou; provoz k nim je čárkovaná čára, na rozdíl od plných hran unicastu.
legend-topo-edge-title = Hrana = tok
legend-topo-edge-body = Skutečné spojení dvou hostitelů: čím silnější, tím víc bajtů za sekundu (logaritmicky); barva je třída provozu. Když tok skončí (FIN / RST nebo 15 s bez paketu), vybledne; hostitelé zůstanou.
legend-topo-idle-title = Nečinný hostitel
legend-topo-idle-body = Hostitel bez paketů po 30 s ztmavne; popisek říká, kdy byl naposledy viděn.
legend-topo-alert-title = Zdroj anomálie
legend-topo-alert-body = Červený s pulzujícím kruhem: zařízení, které jmenují důkazy anomálie (skener, otravovač ARP, cizí server DHCP, klient s nešifrovaným přihlášením, …), stejně jako panel anomálií.
legend-topo-new-title = Nové zařízení
legend-topo-new-body = Blikající žlutý rámeček po 12 s: Watcher viděl zařízení, které neznal.
legend-topo-returned-title = Zpět po nepřítomnosti
legend-topo-returned-body = Oranžový kruh: známé zařízení se vrátilo po dlouhé nepřítomnosti (oznámení o návratu).
legend-topo-layout-title = Pevné rozložení
legend-topo-layout-body = Místa se řídí pevnými pravidly (pořadí adres na kruzích, skupiny umístěné podle hashe klíče); když hostitelé přibudou, ostatní se plynule přesunou na nové místo. Nic se nehýbe náhodně.
legend-topo-labels-title = Popisky
legend-topo-labels-body = Nejdřív zdroje anomálií, nová zařízení, vybraný hostitel, brána, podsítě, přepínače a největší skupiny, potom nejvytíženější hostitelé a naposledy utichlí.
legend-topo-sampling-title = Vzorkování 1:N
legend-topo-sampling-body = Při více než 4 096 hostitelích se kreslí každý N-tý (v pevném pořadí); při více než 4 000 tocích každý N-tý tok.

## Watcher: anomaly detectors (SPEC 2.7), their rules and evidence

w-arp-spoof = podvržené ARP
w-rogue-dhcp = cizí DHCP
w-rogue-ra = cizí ohlášení routeru
w-llmnr-poison = podvržená jména
w-mac-flood = záplava MAC
w-syn-flood = záplava SYN
w-rst-storm = bouře RST
w-foreign-dns = cizí DNS
w-looks-like-dns-tunnel = vypadá jako DNS tunel
w-password-unencrypted = heslo odesláno nešifrovaně
w-gateway-is-now = brána je teď na
w-is-now = je teď na
w-answers = odpovídá za
w-arp-reply = odpověď na dotaz
w-arp-unsolicited-reply = nevyžádaná odpověď
w-arp-gratuitous = samovolné ohlášení
w-arp-request = dotaz
w-back-after = je zpět po
w-randomized-mac = náhodná MAC
w-possibly = možná
watch-det-port-scan = Skenování portů
watch-det-new-device = Nové zařízení
watch-det-arp-spoof = Podvržené ARP
watch-det-rogue-dhcp = Cizí DHCP server
watch-det-rogue-ra = Cizí ohlášení IPv6 routeru
watch-det-llmnr-poison = Podvržená jména LLMNR / NetBIOS / mDNS
watch-det-mac-flood = Záplava MAC
watch-det-syn-flood = Záplava SYN
watch-det-rst-storm = Bouře RST
watch-det-foreign-dns = Cizí DNS resolver
watch-det-dns-tunnel = Podezření na DNS tunel
watch-det-cleartext-login = Nešifrované přihlášení
watch-det-return = Návrat zařízení
watch-sev-info = informace
watch-sev-warn = varování
watch-sev-alert = poplach
watch-sev-notice = upozornění
watch-rule-port-scan = Jedna adresa během pár sekund zkoušela spojení (holé SYN) na mnoho různých portů cíle.
watch-rule-new-device = Síťová karta, kterou Bitfrost neviděl, když se síť učil (a není v seznamu známých zařízení), poslala aspoň dva rámce.
watch-rule-arp-gateway = Zařízení se vydává za IP adresu brány se svou vlastní MAC, zatímco skutečná brána je stále aktivní. Zařízení, která mu uvěří, posílají svůj internetový provoz přes něj (útok man in the middle).
watch-rule-arp-conflict = Dvě síťové karty se hlásí ke stejné IP adrese a původní vlastník je stále aktivní (konflikt adres nebo podvržené ARP).
watch-rule-dhcp-rogue-server = Adresy nabízí DHCP server, který není nastavený ani známý. Zařízení, která jeho nabídku přijmou, dostanou jeho bránu a DNS server.
watch-rule-dhcp-options-changed = Známý DHCP server najednou rozdává jinou bránu nebo DNS server než dřív.
watch-rule-ra-rogue-router = Neznámé zařízení se ohlašuje jako IPv6 router. Zařízení přes něj mohou posílat svůj IPv6 provoz.
watch-rule-ra-spoofed = Někdo posílá ohlášení routeru s adresou známého routeru, ale z jiné MAC (s životností 0 tím skutečný router odstraní).
watch-rule-ra-lifetime-zero = Neznámé zařízení posílá ohlášení routeru s životností 0, které přesto nese prefix nebo DNS servery: nastavuje zařízení, aniž by bylo jejich routerem.
watch-rule-ra-prefix-changed = Známý IPv6 router ohlašuje jiný prefix než dřív.
watch-rule-ra-rdnss-changed = Známý IPv6 router ohlašuje jiný DNS server než dřív.
watch-rule-name-owned-by-other = Počítač odpovídá na dotaz na jméno (LLMNR, NetBIOS nebo mDNS) svou vlastní adresou, ačkoli to jméno ohlásil jiný počítač.
watch-rule-name-not-own = Počítač odpovídá na dotaz LLMNR nebo NetBIOS na jméno, které není jeho, svou vlastní adresou (nástroje na podvrhování odpovídají na každý dotaz).
watch-rule-names-many = Počítač během minuty odpovídá na dotazy LLMNR nebo NetBIOS na několik různých jmen svou vlastní adresou.
watch-rule-mac-flood = Během jedné sekundy se objevilo mnohem víc nových síťových karet než obvykle; to může přeplnit tabulku adres přepínače, který pak posílá provoz na všechny porty.
watch-rule-syn-flood = Cíl dostává za sekundu mnohem víc pokusů o spojení, které se nikdy nedokončí (polootevřené SYN), než obvykle.
watch-rule-rst-storm = Cíl dostává za sekundu mnohem víc ukončení spojení (RST) než obvykle.
watch-rule-foreign-dns = Zařízení posílá dotazy DNS resolveru, který v síti není nastavený ani ohlášený (napevno zadaný resolver nebo DNS, které obchází filtr sítě).
watch-rule-dns-tunnel = Vypadá jako DNS tunel: jeden klient se během dvou minut ptal pod jednou doménou nejméně třemi ze čtyř podezřelých způsobů – mnoho různých jmen, dlouhá zakódovaně vypadající jména, převážně dotazy TXT / NULL / CNAME, hodně přenesených dat. Jediný znak nestačí. Vidět je jen nešifrované DNS, ne DoH ani DoT.
watch-rule-cleartext-login = Přihlášení odešlo bez šifrování (FTP, POP3, IMAP, SMTP, Telnet nebo HTTP Basic): heslo si může přečíst každý po cestě. Bitfrost si jen poznamená, že heslo bylo odesláno; heslo ani jméno uživatele neukládá.
watch-rule-device-returned = Známé zařízení znovu poslalo rámec poté, co mlčelo déle než nastavenou dobu (watch.return.absent_after, výchozí 2 hodiny). Známá MAC, která se po nepřítomnosti znovu objeví, může být zařízení vracející se zvenku nebo klonovaná MAC.
watch-field-mac = MAC
watch-field-ip = IP adresa
watch-field-peak-rate = nejvyšší rychlost
watch-field-baseline = obvyklá rychlost
watch-field-sample-mac = příklad MAC
watch-field-claimed-ip = nárokovaná adresa
watch-field-claiming-mac = nárokuje
watch-field-owner-mac = skutečný vlastník
watch-field-victim-mac = posláno komu
watch-field-arp-message = zpráva ARP
watch-field-server = server
watch-field-server-mac = MAC serveru
watch-field-router-option = nabízená brána
watch-field-dns-option = nabízené DNS
watch-field-learned-router = známá brána
watch-field-learned-dns = známé DNS
watch-field-trusted-server = známý server
watch-field-offered-ip = nabízená adresa
watch-field-client-mac = klient
watch-field-router = router
watch-field-router-mac = MAC routeru
watch-field-router-lifetime = životnost routeru (s)
watch-field-prefix = prefix
watch-field-prefix-length = délka prefixu
watch-field-rdnss = DNS server (RDNSS)
watch-field-trusted-mac = MAC známého routeru
watch-field-responder = odpovídá
watch-field-responder-mac = MAC odpovídajícího
watch-field-protocol = protokol
watch-field-asked-by = ptal se
watch-field-name-owner = jméno patří
watch-field-own-name = jeho vlastní jméno
watch-field-name = jméno
watch-field-target = cíl
watch-field-port = port
watch-field-sources = zdroje (přibližně)
watch-field-device = zařízení
watch-field-device-mac = MAC zařízení
watch-field-resolver = resolver
watch-field-expected-resolver = očekávaný resolver
watch-field-scanner = skener
watch-field-scanner-mac = MAC skeneru
watch-field-ports = porty
watch-field-window-s = okno (s)
watch-field-client = klient
watch-field-domain = doména
watch-field-unique-names = různá jména
watch-field-bytes = přenesené bajty
watch-field-encoded-names = zakódovaně vypadající jména
watch-field-data-questions = dotazy TXT / NULL / CNAME
watch-field-away = pryč
card-title-anomaly = Anomálie
card-anomaly = anomálie
card-detector = detektor
card-severity = závažnost
card-rule = pravidlo
card-seen = viděno
card-seen-value = poprvé { $first }, naposledy { $last } (trvá { $span })
card-anomaly-packets = pakety
card-anomaly-packets-value = { $packets ->
    [one] { $packets } paket
    [few] { $packets } pakety
   *[other] { $packets } paketů
  }, { $times ->
    [one] jednou
    [few] { $times }×
   *[other] { $times }×
  }
