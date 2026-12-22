# Bitfrost UI texts – German (machine translation, to be reviewed)
# Every other file must have exactly the same message ids.
# Keys (F1, P, …) are not translated; only their descriptions.

## Language names (shown in the help overlay and when switching with F2)

lang-name-en = English
lang-name-cs = Čeština
lang-name-ja = 日本語
lang-name-de = Deutsch
lang-name-zh-CN = 简体中文
lang-name-es = Español
hud-lang-switched = Sprache: { $lang }

## HUD

hud-net-line = Netz { $pps } pps { $mbit } Mbit/s   Disk { $iops } IOPS { $mbs } MB/s
hud-bar-net = Netz
hud-bar-disk = Disk
hud-anomalies = !! ANOMALIEN
hud-demo = DEMO
hud-promo = PROMO
hud-privacy = Privatsphäre: { $level }
hud-shown = gezeigt 1:{ $n }
hud-shown-ctrl = (SYN/FIN 1:{ $ctrl })
hud-frozen = EINGEFROREN
hud-corner-hint = ? = Hilfe   L = Legende
hud-kiosk = KIOSK · { $scene } · { $why }
kiosk-why-rotation = Rotation
kiosk-why-key = per Taste gewählt
kiosk-why-anomaly = Anomalie: { $detector }
kiosk-cam-overview = Übersicht
kiosk-cam-new-device = folgt: neues Gerät
kiosk-cam-busiest = folgt: stärkster Fluss
kiosk-cam-anomaly = folgt: Quelle – { $detector }
kiosk-quiet = Ruhezeit
state-on = an
state-off = aus

privacy-lab = Labor
privacy-office = Büro
privacy-stealth = Tarnung
privacy-promo = Promo

audio-muted = Ton: stumm
audio-quiet = Ton: stumm (Ruhezeit)
audio-volume = Ton { $vol } %
audio-no-device = Ton: kein Gerät
audio-error = Ton: Gerätefehler
audio-unsupported = Ton: nicht unterstützt

## F3 performance overlay

overlay-fps = fps { $fps }   cpu { $cpu } ms   gpu { $gpu }
overlay-events = Ereignisse/s { $events }   verworfen { $dropped }   aus Ring/Frame { $drained }
overlay-kernel = vom Kernel verworfen { $kernel }
overlay-particles = Partikel { $particles }   Tropfen { $drops }  Formen { $shapes }  Funken { $sparks }
overlay-flows = { $flows ->
    [one] { $flows } Datenfluss
   *[other] { $flows } Datenflüsse
}   Zeichenketten/s { $strings }   verworfene Spawns { $spawns }
overlay-adapter = Adapter { $adapter }
overlay-post = Bloom { $bloom }  Spuren { $trails }  Scanlines { $scan }  CRT { $crt }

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

w-to-us = an uns
w-from-us = von uns
w-share = Freigabe
w-encrypted = verschlüsselt
w-opens = öffnet
w-negotiated = ausgehandelt
w-looking-for = sucht
w-registers = registriert
w-releases = gibt frei
w-empty = leer
w-service = Dienst
w-leaving = verlässt
w-reply = Antwort
w-wants = will
w-no-sni = kein SNI
w-port-scan = Portscan
w-ports = Ports
w-new-unknown-mac = neue unbekannte MAC

## Traffic classes: short label (HUD bars) and description (legend)

class-plain = klar
class-tls = tls
class-quic = quic
class-vpn = vpn
class-ssh = ssh
class-media = Medien
class-hi-ent = zufall
class-bcast = Rundruf
class-icmp = icmp
class-disk-r = Disk L
class-disk-w = Disk S
class-anom = Anom

class-desc-plain = Unverschlüsselte Daten, die jeder unterwegs mitlesen könnte (HTTP, DNS, FTP, Klartext).
class-desc-tls = Verschlüsselter Web- und App-Verkehr (HTTPS und andere TLS-Verbindungen).
class-desc-quic = Verschlüsselter Webverkehr über QUIC (HTTP/3), genutzt von Browsern und Videodiensten.
class-desc-vpn = Tunnel (WireGuard, IPsec, OpenVPN): Verkehr, der als Ganzes verpackt und verschlüsselt wird.
class-desc-ssh = Fernzugriff per Terminal und Dateikopien über SSH (verschlüsselt).
class-desc-media = Medien und komprimierte Daten: Videos, Bilder, Archive.
class-desc-hi-ent = Unbekannte Daten, die zufällig aussehen – vermutlich verschlüsselt oder komprimiert.
class-desc-bcast = Nachrichten an alle im lokalen Netzwerk (ARP, mDNS, DHCP, Geräteerkennung).
class-desc-icmp = Steuernachrichten des Netzwerks, z. B. Ping und „Ziel nicht erreichbar“.
class-desc-disk-r = Von einer Festplatte gelesene Daten.
class-desc-disk-w = Auf eine Festplatte geschriebene Daten.
class-desc-anom = Etwas Ungewöhnliches, das einen Blick wert ist, gefunden vom Watcher (Portscan, neues Gerät, ARP-Spoofing, fremder DHCP …).

## Help overlay (? or F1)

help-title = Tasten
help-close = ? / F1 / Esc schließt diese Hilfe
help-group-view = Ansicht
help-group-privacy = Privatsphäre
help-group-effects = Bildeffekte
help-group-sound = Ton
help-group-app = Anwendung
help-key-fullscreen = Vollbild
help-key-hud = HUD ein- oder ausblenden (mit diesem Eckhinweis)
help-key-overlay = Leistungsanzeige
help-key-labels = Adressbeschriftungen neben den Formen
help-key-legend = Legende: was jedes Objekt in der Szene bedeutet
help-key-help = diese Hilfe
help-key-language = Sprache wechseln ({ $lang })
help-key-layout = Panel-Layout: 1, 2, 1+2, 2x2, 3x3
help-key-privacy = Privatsphäre-Stufe: Labor / Büro / Tarnung / Promo (jetzt { $level })
help-key-freeze = Bullet Time: alle Panels einfrieren, die Kamera umkreist den eingefrorenen Moment
help-key-bloom = Bloom (Leuchten)
help-key-trails = Spuren
help-key-scanlines = Scanlines
help-key-crt = CRT-Wölbung und Farbsäume
help-key-sound = Ton an / aus (beim Start an, --mute startet stumm)
help-key-volume = Lautstärke
help-key-screenshot = Bildschirmfoto (PNG)
help-key-menu = Startmenü (Esc: nach dem Schließen einer Karte oder Überlagerung)
help-key-quit = beenden

## Legend (L)

legend-title = Legende – { $scene }
legend-close = L / Esc schließt die Legende
legend-section-rain = Der Regen
legend-section-shapes = Paketformen
legend-section-colors = Farben – Art des Verkehrs
legend-section-hud = Anzeigen und Abzeichen
scene-rain = Regen

legend-rain-column-title = Spalte
legend-rain-column-body = Jede Spalte gehört zu einer Verbindung (einem „Datenfluss“: einem Gespräch zwischen zwei Programmen). Dieselbe Verbindung behält ihre Spalte. Endet eine Verbindung, verstummt ihre Spalte.
legend-rain-drop-title = Fallender Tropfen
legend-rain-drop-body = Gerade angekommene Pakete einer Verbindung. Schnellerer Tropfen = mehr Daten pro Sekunde. Längere Spur = mehr Pakete seit dem vorigen Tropfen. Heller = mehr Bytes. Farbe = Art des Verkehrs.
legend-rain-glyph-text-title = Lesbare Buchstaben
legend-rain-glyph-text-body = Die tatsächlichen Bytes unverschlüsselter Daten, als Text dargestellt (Webseiten, Namen, Befehle).
legend-rain-glyph-hex-title = Hex-Ziffern
legend-rain-glyph-hex-body = Binärdaten oder reine Paketköpfe, zwei Ziffern pro Byte.
legend-rain-glyph-kana-title = Katakana
legend-rain-glyph-kana-body = Verschlüsselte oder zufällig wirkende Daten: Ihre Bytes bedeuten für einen Beobachter nichts, deshalb werden sie als Katakana gezeichnet. Die Zeichen ändern sich nur mit einem neuen Paket.
legend-rain-text-drop-title = Fallende Wörter
legend-rain-text-drop-body = Ein im Verkehr erkannter Name (Webadresse, Dateiname, Gerät) fällt als lesbares Wort. Längere Wörter fallen etwas schneller, damit man sie lesen kann.
legend-rain-white-head-title = Weißer Kopf
legend-rain-white-head-body = Das erste Zeichen eines Tropfens ist weiß, wenn die Daten unverschlüsselter Klartext sind.
legend-rain-shape-cube-solid-title = Massiver Würfel
legend-rain-shape-cube-solid-body = Ein TCP-Datenpaket (zuverlässige Verbindung). Größe = Paketlänge, Geschwindigkeit = Durchsatz der Verbindung, Drehung = Pakete pro Sekunde. Von oben = eingehend, von unten = ausgehend.
legend-rain-shape-cube-wire-title = Drahtwürfel
legend-rain-shape-cube-wire-body = Eine neue TCP-Verbindung wird geöffnet (SYN). Erscheint einmal zu Beginn einer Verbindung.
legend-rain-shape-sphere-title = Kugel
legend-rain-shape-sphere-body = Ein UDP-Paket (schnelle Nachricht ohne Verbindung), z. B. eine DNS-Namensabfrage. Größe, Geschwindigkeit und Drehung wie beim Würfel.
legend-rain-shape-needle-title = Nadel
legend-rain-shape-needle-body = Ein QUIC-Paket (modernes verschlüsseltes Web, HTTP/3). Zeigt in seine Flugrichtung und dreht sich um seine Achse.
legend-rain-shape-crystal-title = Kristall
legend-rain-shape-crystal-body = Ein TLS-Paket (verschlüsselte Verbindung). Je länger die Verbindung besteht, desto mehr Facetten hat der Kristall (4, 6, 8, 12).
legend-rain-shape-hex-title = Sechseck
legend-rain-shape-hex-body = Ein Paket aus einem VPN-Tunnel: Das Sechseck verschluckt eine kleine Kugel – anderer Verkehr, im Tunnel versteckt.
legend-rain-shape-ring-title = Ring
legend-rain-shape-ring-body = Eine ICMP-Nachricht, z. B. Ping. Eine Anfrage wächst nach außen, eine Antwort schrumpft nach innen, Fehler wachsen schnell. Größe = Nachrichtenlänge, Position = das Computerpaar.
legend-rain-fin-title = Zerfallender Würfel
legend-rain-fin-body = Eine TCP-Verbindung wird normal beendet (FIN): Der Würfel schrumpft zu Funken. Mehr Funken = mehr Pakete hat die Verbindung übertragen, schnellere Funken = mehr Daten.
legend-rain-rst-title = Roter Blitz
legend-rain-rst-body = Eine TCP-Verbindung wird abrupt abgebrochen (RST): ein roter Blitz mit Funken.
legend-rain-wave-title = Welle über den Bildschirm
legend-rain-wave-body = Eine Rundsendung an das ganze lokale Netzwerk (z. B. ARP: „Wer hat diese Adresse?“). Höhere Welle = mehr Rundsendungen in der letzten Sekunde.
legend-rain-glitch-title = Bildstörung
legend-rain-glitch-body = Das Bild reißt in roten Streifen auf, wenn eine Anomalie der Stufe Alarm erkannt wird (z. B. ARP-Spoofing des Gateways oder ein fremder DHCP-Server). Warnungen und Infos stören das Bild nicht; es klingt in etwa einer halben Sekunde ab.
legend-rain-labels-title = Adressbeschriftungen (I)
legend-rain-labels-body = Neben den Formen der aktivsten Verbindungen: die entfernte Adresse (eine Zahl pro Zeile), Port und Protokoll sowie ein erkannter Name.
legend-rain-ticker-title = Laufschrift (unten links)
legend-rain-ticker-body = Im Verkehr erkannte Namen und Nachrichten, getippt, sobald sie eintreffen: Namensabfragen, Webadressen, Dateien, Geräte. Das Kürzel links zeigt, woher sie stammen.
legend-rain-bars-title = Klassenbalken (oben links)
legend-rain-bars-body = Anteil jeder Verkehrsart an den Bytes der letzten Sekunden, Netzwerk und Festplatte getrennt, darüber Pakete und Daten pro Sekunde.
legend-rain-anomaly-panel-title = Anomalie-Anzeige (unten rechts)
legend-rain-anomaly-panel-body = Eine Zeile pro Anomalie: Zeit seit dem Start, Schwere (○ Info, ◆ Hinweis, ● Warnung, ▲ Alarm), was passiert ist, und ×N bei Wiederholung. Nach einem Alarm wird die Anzeige für einige Sekunden größer. Ein Klick auf eine Zeile (oder die Anzeige) zeigt die Belege.
legend-rain-notice-title = Hinweis (oranges ◆)
legend-rain-notice-body = Zwischen Info und Warnung: Ein bekanntes Gerät ist nach langer Abwesenheit zurück („Telefon ist zurück nach 2 h 14 min“) – sicherheitsrelevant, es kann eine geklonte MAC oder ein Gerät sein, das von außerhalb des Netzes zurückkommt. Es erscheint in der Anomalie-Anzeige und im Ereignisprotokoll mit einem sanften Glockenton – kein Alarm, keine Bildstörung. [watch.return] in der Konfiguration legt die Zeit fest.
legend-rain-sampling-title = gezeigt 1:N
legend-rain-sampling-body = Gibt es mehr Pakete, als gezeichnet werden können, bekommt nur jedes N-te Paket eine Form (immer nach derselben Regel, nie zufällig). Tropfen werden nie ausgedünnt.
legend-rain-demo-title = DEMO
legend-rain-demo-body = Die Daten stammen aus dem eingebauten Generator, nicht aus einem echten Netzwerk. Das Profil home (Standard) spielt eine Schleife von etwa zehn Minuten; das Abzeichen nennt ihre Phase, z. B. „DEMO · Portscan“. Inszenierte Angriffe sind gewöhnliche Pakete, die die Detektoren selbst finden müssen.
legend-quality-title = Qualitätsstufe
legend-quality-body = Niedrig, Mittel, Hoch oder Ultra. Höhere Stufen zeigen mehr der echten Daten (niedrigere Stichprobenverhältnisse, längere Trigramm-Historie) und zeichnen schärfer (volle Auflösung, Bloom; Ultra zeichnet in 1,5× und skaliert herunter); keine fügt einen Effekt ohne Daten hinzu. Standardmäßig wird die Stufe aus der beim Start gemessenen GPU-Zeit gewählt und sinkt um eine Stufe, wenn die Bildrate unter 30 fps bleibt – das Abzeichen sagt dann „gesenkt“. In den Einstellungen lässt sich eine Stufe festlegen.
legend-kiosk-title = KIOSK
legend-kiosk-body = Kiosk-Modus für einen Bildschirm im Foyer (--kiosk): welche Szene zu sehen ist und warum. „Rotation“ = die nächste Szene der Liste nach ihrer Verweildauer ([kiosk] playlist, dwell; eine Szene ohne ihre Daten wird übersprungen); „Anomalie: …“ = eine Warnung oder ein Alarm eines Detektors hat auf die Szene geschaltet, die seine Quelle hervorhebt; sie bleibt mindestens anomaly_hold Sekunden. Nichts wird zufällig gewählt; ohne Daten steht das Bild still.
legend-kiosk-camera-title = Regiekamera
legend-kiosk-camera-body = Nur im Kiosk-Modus ([kiosk] director_camera): In den 3D-Szenen bewegt sich die Kamera nur zu echten Dingen – zur Quelle der aktuellen Anomalie, zu einem neuen Gerät oder zum stärksten Fluss der letzten 10 s, wenn er mindestens ein Viertel der Bytes trägt. Ohne solche ruht sie auf der Übersicht und steht still. Die Bewegungen sind langsam, jedes Ziel bleibt mindestens 12 s (die Quelle einer Anomalie 20 s). Das Kiosk-Abzeichen sagt, wem sie folgt („folgt: …“, „Übersicht“); ein Ziel, das die Szene nicht zeichnet, lässt sie auf der Übersicht.
legend-quiet-title = Ruhezeit
legend-quiet-body = Bildschirmpflege, keine Daten: Im Kiosk-Modus wird in der Ruhezeit ([kiosk] quiet_hours, Ortszeit, Standard 22:00–07:00) das ganze Bild auf quiet_brightness gedimmt und der Ton stumm; das Abzeichen sagt „Ruhezeit“. Eine Anomalie erscheint trotzdem und bringt für ihre Haltezeit die volle Helligkeit zurück, danach wird wieder gedimmt.
legend-burnin-title = Einbrennschutz
legend-burnin-body = Bildschirmpflege, keine Daten: Im Kiosk-Modus verschiebt sich das ganze HUD alle 3 Minuten um wenige Pixel entlang eines langsamen Rings (27 Minuten pro Zyklus), und ein HUD-Feld, dessen Text sich 10 Minuten nicht geändert hat, wird leicht gedimmt, bis er sich ändert. Das schützt Bildschirme, die tagelang laufen; über das Netz zeigt es nichts.
legend-rain-promo-title = PROMO
legend-rain-promo-body = Promo-Modus für Videos: Adressen, Geräte- und Dateinamen werden durch realistische Fantasiewerte ersetzt. Derselbe echte Wert bekommt immer denselben Ersatzwert.

## Panels und Layouts (M3)

help-group-panels = Panels
help-key-panel = nächstes Panel (L, ?, S, 1–8 und V beziehen sich auf das aktive Panel)
help-key-zoom = aktives Panel im Vollbild und zurück
help-key-source = Quelle des aktiven Panels: alle, dann jede einzelne
help-key-scene = Szene des aktiven Panels: 1 Regen, 2 Wasserfall, 3 Trigramm-Würfel, 4 Planetarium, 5 Kollisionsdetektor, 6 Yggdrasil (DNS-Baum), 7 Schwärme, 8 Topologiekarte
help-key-filter = Filter des Trigramm-Würfels: alle / Text / verschlüsselt / komprimiert / ein Fluss
help-key-split = Trigramm-Würfel: ein Würfel / LAN und Internet nebeneinander
help-key-group = Topologiekarte: Internet nach Anbieter / Eigentümer / Top-Level-Domain gruppieren
help-mouse-click = Klick
help-mouse-drag = Ziehen, Rad
help-key-click = Infokarte des Objekts unter dem Zeiger oder einer Anomaliezeile (Esc schließt sie)
help-key-name = das LAN-Gerät der offenen Infokarte benennen (Enter speichert, Esc bricht ab)
help-key-drag = Kamera eines 3D-Panels drehen und zoomen
panel-title = { $n } · { $scene } · { $source }
panel-source-all = alle Quellen
panel-source-missing = { $source } (läuft nicht)
scene-waterfall = Wasserfall
scene-trigram = Trigramm-Würfel
toast-layout = Layout { $layout }
toast-layout-reloaded = Layout aus der Konfiguration neu geladen: { $layout }
toast-layout-error = Konfigurationsfehler – das Layout bleibt (siehe Log)
toast-source = Quelle: { $source }
toast-name-saved = Name gespeichert
toast-name-session = Name für diese Sitzung gesetzt (gespeichert nur bei Live-Mitschnitt)
toast-name-removed = Name entfernt
toast-name-lan-only = Nur ein Gerät im lokalen Netz kann benannt werden
toast-scene = Szene: { $scene }
toast-scene-later = Szene { $n } ist noch nicht verfügbar
toast-filter = Filter: { $filter }
toast-filter-none = Der Filter (V) gehört zum Trigramm-Würfel (Taste 3)
toast-split-on = Trigramm-Würfel: LAN und Internet nebeneinander
toast-split-off = Trigramm-Würfel: ein Würfel
toast-topo-group = Topologiekarte: Internet gruppiert nach { $by }
toast-split-none = Die geteilte Ansicht (D) gehört zum Trigramm-Würfel (Taste 3)
toast-quality-lowered = Bildrate unter 30 fps: Qualität auf { $preset } gesenkt
menu-tagline = passive Netzwerkvisualisierung
menu-running = Läuft: { $source }
menu-resume = Zurück zur Visualisierung
menu-resume-hint = Schließt das Menü; { $source } läuft weiter (Esc, F10).
menu-demo = Demo starten
menu-demo-hint = Synthetischer Verkehr aus dem eingebauten Generator: kein Netzwerkzugriff, keine Mitschnittrechte nötig. Wählen Sie das Profil Zuhause oder Büro.
menu-profile-home = Zuhause
menu-profile-home-hint = Ein Haushalt an einem Spiegelport: echte Pakete durch den echten Klassifikator, eine zehnminütige Zeitachse mit inszenierten Angriffen, die die Detektoren finden müssen.
menu-profile-office = Büro
menu-profile-office-hint = Ein ausgelasteter Bürorechner: alle Verkehrsklassen gleichzeitig.
menu-live = Live-Mitschnitt starten
menu-live-hint = Beobachtet eine echte Netzwerkschnittstelle passiv (es wird nichts gesendet). Die Schnittstelle mit der Standardroute ist vorausgewählt.
menu-live-unavailable = Live-Mitschnitt gibt es bisher nur unter Linux (Demo und pcap-Wiedergabe laufen überall).
menu-live-none = Keine Netzwerkschnittstellen gefunden.
menu-live-default = Standardroute
menu-replay = pcap-Datei abspielen
menu-replay-hint = Spielt einen pcap- oder pcapng-Mitschnitt in seinem eigenen Tempo ab.
menu-replay-path = Datei
menu-replay-path-empty = (Enter, um einen Pfad einzugeben)
menu-replay-path-hint = Enter, Pfad einer .pcap- oder .pcapng-Datei eingeben, wieder Enter.
menu-replay-start = Wiedergabe starten
menu-replay-found = Gefunden hier und in Downloads:
menu-settings = Einstellungen
menu-settings-hint = Sprache, Privatsphäre, Ton, Qualität, Aufteilung und was beim nächsten Start passiert. Wird sofort gespeichert.
menu-set-lang = Sprache
menu-set-privacy = Privatsphäre-Stufe
menu-set-privacy-hint = Lab und Office zeigen Adressen und Namen, Stealth verbirgt sie, Promo ersetzt sie durch erfundene (für Bildschirmaufnahmen).
menu-set-scheme = Klangschema
menu-set-volume = Lautstärke
menu-set-quality = Qualität
menu-set-quality-hint = Höhere Stufen zeigen mehr der echten Daten und zeichnen schärfer. Automatisch wählt nach der gemessenen GPU-Zeit und senkt unter 30 fps um eine Stufe.
menu-quality-auto = automatisch ({ $preset })
menu-set-layout = Standard-Aufteilung
menu-set-layout-hint = Panels auf dem Bildschirm: 1, 2, 1+2, 2x2 oder 3x3 (G wechselt im Betrieb).
menu-set-start = Beim Start
menu-set-start-hint = Was Bitfrost beim Start ohne Befehl tut: dieses Menü zeigen, die Demo starten, den Live-Mitschnitt an der Schnittstelle mit der Standardroute starten oder den Kiosk-Modus für einen Bildschirm im Foyer (Live-Mitschnitt im Vollbild, die Demo, wo kein Mitschnitt starten kann, wechselnde Szenen).
menu-start-menu = Menü zeigen
menu-start-demo = Demo starten
menu-start-live = Live-Mitschnitt starten
menu-start-kiosk = im Kiosk-Modus starten
menu-detectors = Detektoren
menu-detectors-hint = Schaltet jeden Detektor ein oder aus. Gilt sofort, auch für die laufende Quelle, und wird mit den Einstellungen gespeichert.
menu-kiosk = Kiosk-Modus
menu-kiosk-hint = Der Bildschirm im Foyer: welche Szenen wie lange wechseln, die Regiekamera und die Ruhezeit. Wird mit den Einstellungen gespeichert; ein laufender Kiosk übernimmt Änderungen sofort.
menu-kiosk-scene = Szene: { $scene }
menu-kiosk-scene-hint = In der Rotation oder nicht (die Zahl ist ihr Platz in der Liste). Mindestens eine Szene bleibt.
menu-kiosk-in = in der Rotation
menu-kiosk-out = nicht in der Rotation
menu-kiosk-seconds = { $s } s
menu-kiosk-dwell = Zeit pro Szene
menu-kiosk-dwell-hint = Wie lange jede Szene der Liste bleibt, bevor die nächste mit etwas zu zeigen übernimmt.
menu-kiosk-hold = Anomalie halten
menu-kiosk-hold-hint = Eine neue Anomalie schaltet auf die Szene, die ihre Quelle zeigt, und hält sie mindestens so lange.
menu-kiosk-camera = Regiekamera
menu-kiosk-camera-hint = In den 3D-Szenen fährt die Kamera langsam zur Quelle einer Anomalie, zu einem neuen Gerät oder zum stärksten Fluss und ruht auf der Übersicht, wenn nichts hervorsticht. Aus: Die Kamera rahmt nur die ganze Szene.
menu-kiosk-quiet-from = Ruhezeit von
menu-kiosk-quiet-until = Ruhezeit bis
menu-kiosk-quiet-hint = Ortszeit. In der Ruhezeit wird das Bild gedimmt und der Ton stumm; eine Anomalie erscheint trotzdem in voller Helligkeit für ihre Haltezeit.
menu-kiosk-brightness = Helligkeit in der Ruhezeit
menu-kiosk-brightness-hint = Helligkeit des ganzen Bildschirms in der Ruhezeit.
scheme-ambient = Ambient
scheme-ambient-hint = Akkorde nach Verkehrsmix und Phase, Helligkeit nach Durchsatz, Stereo nach Herkunft (LAN links, Internet rechts), sparsame Töne aus einzelnen Ereignissen.
scheme-retro = Retro-Terminal
scheme-retro-hint = Kurze Pieptöne und Klicks für dieselben echten Ereignisse, ohne Pad.
scheme-minimal = Minimal
scheme-minimal-hint = Nur Anomalien (das Alarmmotiv) und zurückkehrende Geräte (das Glockenspiel).
scheme-off = Aus
scheme-off-hint = Kein Ton.
menu-devices = Geräte
menu-devices-hint = Die aus früheren Live-Mitschnitten bekannten Geräte: benennen, Rückkehr-Hinweis schalten, als bekannt markieren.
menu-devices-hidden = Auf der Privatsphäre-Stufe { $level } werden keine Geräte aufgelistet.
menu-devices-none = Noch keine Geräte – der Live-Mitschnitt merkt sich, was er sieht.
menu-device-unnamed = unbenanntes Gerät
menu-device-last = zuletzt { $time }
menu-device-randomized-short = zufällige MAC
menu-device-not-known-short = nicht bekannt
menu-device-no-alert-short = kein Rückkehr-Hinweis
menu-device-title = Gerät
menu-device-name = Name
menu-device-noname = (keiner – Enter zum Eingeben)
menu-device-name-hint = Ihr Name für das Gerät; erscheint an seinem Knoten und in der Infokarte statt der Adresse.
menu-device-alert = Rückkehr-Hinweis
menu-device-alert-hint = Der orange Hinweis, wenn das Gerät nach langer Abwesenheit zurückkommt. Gilt ab dem nächsten Live-Start.
menu-device-known = Bekannt
menu-device-known-hint = Aus: Das Gerät gilt als nie gesehen und wird wieder als neues Gerät gemeldet. Gilt ab dem nächsten Live-Start.
menu-device-mac = MAC-Adresse
menu-device-vendor = Hersteller
menu-device-randomized = Zufällige Adresse
menu-device-names = Angekündigte Namen
menu-device-first = Zuerst gesehen
menu-device-last-seen = Zuletzt gesehen
menu-device-iface = Schnittstelle
menu-on = an
menu-off = aus
menu-yes = ja
menu-no = nein
menu-about = Über
menu-about-hint = Was Bitfrost tut und nicht tut, empfohlene Hardware, die Projektseite und wie man es unterstützt.
menu-about-what-title = Was Bitfrost tut
menu-about-what = Bitfrost hört den Verkehr einer Netzwerkschnittstelle passiv mit (oder spielt die Demo oder eine pcap-Datei ab) und zeichnet die Pakete, Flüsse und Anomalien, die es wirklich sieht. Jede Form, Farbe, jeder Ton und jede Zahl stammt aus echten Daten; nichts ist für den Effekt erfunden.
menu-about-not = Es sendet nichts, blockiert nichts und ändert nichts: Es ist keine Firewall, kein Intrusion-Prevention-System und kein Scanner. Verschlüsselte Inhalte bleiben verschlüsselt; Bitfrost sieht Größen, Zeitverhalten, Adressen und Namen, die im Klartext unterwegs sind.
menu-about-limits = Grenzen: In einem geswitchten Netz sieht es nur den Verkehr dieses Rechners sowie Broadcast und Multicast (andere Geräte brauchen einen Spiegelport). Bei mehr Ereignissen, als gezeichnet werden können, nimmt es Stichproben und sagt das („1:N“). Ein Detektor meldet Ungewöhnliches, keinen Beweis für einen Angriff.
menu-about-hw-title = Empfohlene Hardware (gemessen)
menu-about-hw-1050 = NVIDIA GTX 1050 Ti: 60 fps bei 2560×1440 in jeder Szene.
menu-about-hw-hd520 = Intel HD Graphics 520: über 30 fps bei Full HD in der Regen-Szene.
menu-about-hw-warp = Software-Rendering (WARP, ohne GPU): etwa 15 fps im reduzierten Modus.
menu-about-hw-note = Die Qualitätsstufe folgt der gemessenen GPU-Zeit.
menu-about-repo = Projektseite
menu-about-copy = Bitcoin-Adresse kopieren
menu-about-donate = Das Projekt unterstützen (Bitcoin)
menu-note-copied = Bitcoin-Adresse in die Zwischenablage kopiert.
menu-note-opened = Die Projektseite wird im Browser geöffnet.
menu-copy-failed = Zwischenablage nicht verfügbar ({ $error }); die Adresse steht unter dem QR-Code.
menu-launch-failed = Start nicht möglich: { $error }
menu-back = Zurück
menu-quit = Beenden
menu-quit-hint = Bitfrost beenden (Q funktioniert überall).
menu-keys = ↑ ↓ wählen · Enter bestätigen · ← → ändern · Esc zurück · Q beenden
menu-keys-edit = Tippen · Enter speichern · Esc abbrechen
toast-group-none = Die Gruppierung (O) gehört zur Topologiekarte (Taste 8)
legend-section-panels = Panels, Infokarte, Bullet Time
legend-section-waterfall = Der Wasserfall
legend-section-trigram = Der Trigramm-Würfel
legend-panel-title-title = Panel-Titel (oben rechts)
legend-panel-title-body = Nummer des Panels, die Szene und die Quelle, die es zeigt. Darunter die Statuszeile der Szene.
legend-panel-active-title = Rahmen des aktiven Panels
legend-panel-active-body = Bei mehreren Panels markiert der helle Rahmen das aktive: L, ?, S, 1–8, V und Bullet Time beziehen sich darauf. Tab oder ein Klick verschiebt ihn.
legend-info-card-title = Infokarte
legend-info-card-body = Klicken Sie auf ein Objekt: Protokoll, Gegenstelle, Name, Volumen, Alter, Klasse und Entropie des Flusses, aus dem es entstand. Ein LAN-Gerät zeigt seinen Namen (N benennt es) oder seinen Hersteller; „zufällige MAC“ kennzeichnet eine lokal verwaltete Adresse: Namen, das Gedächtnis bekannter Geräte und Rückkehr-Hinweise folgen der MAC, ein Gerät mit wechselnder MAC erscheint also als neues. „möglicherweise <Name>“ ist nur ein Hinweis aus demselben angekündigten Hostnamen und wird nie zusammengeführt. Im Stealth-Modus verborgen, im Promo-Modus erfunden.
legend-bullet-time-title = Bullet Time (Leertaste)
legend-bullet-time-body = Alles steht still, die Kamera des aktiven Panels umkreist langsam den eingefrorenen Moment. Die Zähler laufen weiter; danach geht es ab jetzt weiter, verpasste Ereignisse werden nicht nachgespielt.

## Wasserfall (Szene 2)

wf-axis-port = Port →
wf-axis-time = ← Zeit
wf-status = letzte { $seconds } s · Zeile { $row } s · höchste Zelle { $peak }
legend-wf-row-title = Eine Zeile = eine Viertelsekunde
legend-wf-row-body = Jede Zeile zeigt den Verkehr von 0,25 s, die neueste hinten; die Zeilen wandern nach vorn, eine Minute ist sichtbar. Höhe = Bytes in der Zelle (logarithmisch).
legend-wf-color-title = Farbe einer Säule
legend-wf-color-body = Die Verkehrsart mit den meisten Bytes in der Zelle, Farben wie im Regen.
legend-wf-lanes-title = Bahnen bekannter Dienste
legend-wf-lanes-body = Links feste Bahnen für bekannte Dienste (ssh, dns, http, https, smb…), an der Achse beschriftet.
legend-wf-log-title = Andere Ports
legend-wf-log-body = Alle anderen Ports rechts der Bahnen, logarithmisch bis 65535.
legend-wf-age-title = Leere Zellen
legend-wf-age-body = Gezeichnet werden nur Zellen mit Verkehr. Ohne Daten ist der Wasserfall leer, Boden und Achsen stehen still.
legend-wf-scan-title = Diagonaler Grat = Portscan
legend-wf-scan-body = Jemand probiert viele Ports nacheinander: ein Grat verläuft schräg über die Ports.
legend-wf-beacon-title = Punktreihe = Beacon
legend-wf-beacon-body = Eine Verbindung, die sich in festem Abstand meldet: gleichmäßig verteilte Punkte auf einer Bahn.

## Trigramm-Würfel (Szene 3)

tri-status = Entropie { $entropy } b/B · druckbar { $printable } % · Proben 1:{ $n } · { $filter }
tri-filter-all = alle
tri-filter-text = Text
tri-filter-encrypted = verschlüsselt
tri-filter-compressed = komprimiert
tri-filter-flow = ein Fluss
tri-region-text = ASCII-Text
tri-region-low = Null- / niedrige Bytes
tri-region-fog = gleichmäßiger Nebel = verschlüsselt oder komprimiert
tri-side-lan = LAN
tri-side-internet = Internet
tri-cap-none = keine Stichproben in der letzten Sekunde
tri-cap-uniform = { $p } % gleichmäßig
tri-cap-text = { $p } % Text
tri-cap-binary = { $p } % binär
tri-cap-mixed = gemischt
tri-cap-mostly-encrypted = überwiegend verschlüsselt
tri-cap-mostly-compressed = überwiegend komprimiert
tri-cap-mostly-random = überwiegend zufällig wirkend
tri-cap-mostly-text = überwiegend Text
tri-cap-mostly-binary = überwiegend binär
legend-tri-point-title = Ein Punkt = drei Bytes
legend-tri-point-body = Je drei aufeinanderfolgende Bytes (a, b, c) einer Nutzdaten-Stichprobe sind ein Punkt in einem Würfel 256 × 256 × 256: die Position ist der Wert der Bytes und sonst nichts (die Ecken sind keine Orte im Netz). Die Farbe zeigt, woher das Paket kam. Punkte verblassen innerhalb von 8 s.
legend-tri-text-title = ASCII-Textbereich
legend-tri-text-body = Der grüne innere Rahmen ist der druckbare Teilwürfel 0x20–0x7E: lesbarer Text (HTTP, DNS-Namen, Logs) sammelt sich darin.
legend-tri-binary-title = Ebenen und Linien = Binärstrukturen
legend-tri-binary-body = Header und feste Felder binärer Protokolle ziehen Ebenen und Linien durch den Würfel.
legend-tri-low-title = Bereich Null- / niedrige Bytes
legend-tri-low-body = Der bernsteinfarbene Eckrahmen enthält Bytes unter 0x20: Null-Auffüllung, Steuerzeichen und kleine Binärfelder. Nur Nullen sind ein Punkt bei 0, 0, 0.
legend-tri-fog-title = Gleichmäßiger Nebel = verschlüsselt oder komprimiert
legend-tri-fog-body = Verschlüsselte und komprimierte Daten wirken zufällig: ihre Punkte füllen den ganzen Würfel gleichmäßig (komprimierte Daten zeigen schwache Struktur).
legend-tri-lan-title = LAN-Unicast
legend-tri-lan-body = Stichprobe eines Pakets, dessen Gegenseite ein Gerät im lokalen Netz ist (private Adresse, Unicast).
legend-tri-multicast-title = Multicast / Broadcast
legend-tri-multicast-body = Stichprobe eines Pakets an eine Multicast-Gruppe oder als Broadcast (mDNS, SSDP, DHCP, …).
legend-tri-internet-title = Internet
legend-tri-internet-body = Stichprobe eines Pakets, dessen Gegenseite eine öffentliche Adresse hat.
legend-tri-origin-unknown-title = Herkunft unbekannt
legend-tri-origin-unknown-body = Für die Stichprobe gibt es noch keinen Flussdatensatz: ihre Herkunft wird nicht geraten.
legend-tri-caption-title = Live-Beschreibung
legend-tri-caption-body = Fasst die Stichproben der letzten Sekunde nach der Nutzdatenklasse der Sonde in Zahlen, z. B. „88 % gleichmäßig: überwiegend verschlüsselt · 7 % Text“; „überwiegend“ ab 60 %, sonst „gemischt“.
legend-tri-split-title = Geteilte Ansicht (D)
legend-tri-split-body = Zwei Würfel nebeneinander: links das LAN (Unicast und Multicast), rechts das Internet, jeder mit eigener Beschreibung. Stichproben unbekannter Herkunft sind in keinem.
legend-tri-cube-title = Würfel und seine Bereiche
legend-tri-cube-body = Ecke 00 = Bytes 0, 0, 0; die Achsen a, b, c laufen bis 255. Rahmen markieren den ASCII-Textbereich und den Bereich der Null- / niedrigen Bytes.
legend-tri-filter-title = Filter (V)
legend-tri-filter-body = Alle / Text / verschlüsselt / komprimiert / ein Fluss (der Fluss der letzten Infokarte).
legend-tri-stats-title = Live-Statistik
legend-tri-stats-body = Mittlere Entropie der letzten Proben (0–8 Bit pro Byte) und der Anteil der Punkte im druckbaren Teilwürfel.
legend-tri-sampling-title = Proben 1:N
legend-tri-sampling-body = Die Sonde nimmt die ersten 64 Bytes jedes 8. Pakets eines Flusses (ratenbegrenzt); bei zu vielen Proben zeichnet der Würfel nur jede N-te. N ist das Gesamtverhältnis.

## Infokarte (Klick)

card-title = Fluss
card-protocol = Protokoll
card-peer = Gegenstelle
card-name = Name
card-device = Gerät
card-name-edit = neuer Name
card-provider = Provider
card-this-host = Dieser Rechner
card-gateway = Gateway
card-volume = Volumen
card-volume-value = { $total } (ein { $down }, aus { $up })
card-age = Alter
card-age-value = { $age } (untätig { $idle })
card-class = Klasse
card-entropy = Entropie
card-events = Ereignisse
card-events-value = { $packets ->
    [one] { $packets } Paket
   *[other] { $packets } Pakete
  }, zuerst bei { $first }
card-rtt = RTT
card-rtt-unknown = nicht gemessen
card-rtt-value = min { $min } / geglättet { $srtt } ({ $n ->
    [one] { $n } Messung
   *[other] { $n } Messungen
  })
card-rtt-mirror = min { $min } / geglättet { $srtt } zwischen beiden Hosts (Spiegelport, { $n ->
    [one] { $n } Messung
   *[other] { $n } Messungen
  })
card-source = Quelle
card-hidden = verborgen (Privatsphäre)
card-expired = der Fluss ist beendet, seine Statistik abgelaufen
card-disk-read = Lesen von Platte
card-disk-write = Schreiben auf Platte
card-hint-trigram = V im Trigramm-Würfel: nur dieser Fluss
card-hint-name = N benennt dieses Gerät
card-hint-name-edit = Namen eingeben · Enter speichert · Esc bricht ab
card-hint-close = Esc oder ein Klick daneben schließt die Karte
legend-sound-title = Ton (oben rechts)
legend-sound-body = Der Verkehr wird auch als Musik gespielt, nur aus echten Ereignissen. Ambient (Standard): ein Pad, dessen Akkord dem Verkehrsmix und der Phase (still, ruhig, normal, rege) folgt und nur auf einem Taktstrich wechselt, wenn sie sich ändern; mehr Durchsatz macht es heller, nicht lauter; stetige Flüsse halten leise Töne; einzelne Ereignisse (neue Verbindung, DNS-Antwort, Datei, Broadcast) sind sparsame Töne der Skala; Stereo nach Herkunft – LAN links, Internet rechts, Multicast in der Mitte. Eine Anomalie spielt das Alarmmotiv (die einzigen Töne außerhalb der Tonart), ein zurückkehrendes Gerät ein leises Glockenspiel. Retro-Terminal: kurze Pieptöne und Klicks; Minimal: nur Anomalien und Rückkehrer; Aus: nichts (Einstellungen, [audio] scheme). Bei mehr Ereignissen als Tönen spielt jedes N-te („Ton 1:N“). „Ton 50 %“ beim Spielen, „stumm“ nach M oder --mute, „kein Gerät“ ohne Tonausgabe. + und - ändern die Lautstärke.
gpu-low-scale = GPU-Speicher knapp – halbe Auflösung
gpu-low-bloom = GPU-Speicher knapp – halbe Auflösung, ohne Bloom
gpu-low-trails = GPU-Speicher knapp – halbe Auflösung, ohne Bloom und Spuren
hud-reduced = reduzierter Modus: { $reason }
quality-low = Niedrig
quality-medium = Mittel
quality-high = Hoch
quality-ultra = Ultra
hud-quality = Qualität { $preset }
hud-quality-lowered = Qualität { $preset } · gesenkt (fps < 30)
gpu-exhausted = GPU-Speicher erschöpft – Panels werden nicht gezeichnet

## Planetarium (Szene 4)

scene-planetarium = Planetarium
legend-section-planetarium = Das Planetarium
pl-no-rtt = RTT nicht gemessen
pl-sun = dieser Rechner
this-host = dieser Rechner
this-host-inferred = aus dem Verkehr abgeleitet
mode-host = Host
mode-mirror = Spiegelport
mode-why-forced = mit --mode gesetzt
mode-why-no-address = die Schnittstelle hat keine Adresse
mode-why-quiet = ihre Adressen in { $share } % der Pakete
mode-why-own = ihre Adressen in { $share } % der Pakete
mode-why-learning = Entscheidung nach den ersten 30 s
mode-why-dominant = Aufzeichnung: eine Adresse in { $share } % der Pakete
mode-why-no-dominant = Aufzeichnung: keine Adresse überwiegt ({ $share } %)
mode-why-demo = Demo
pl-gateway = Gateway
pl-observed = beobachtetes Netz
pl-no-gateway = kein Gateway ableitbar
gw-inferred = abgeleitet
gw-forced = mit --gateway angegeben
gw-evidence-dests = { $n ->
    [one] { $n } Adresse außerhalb des Subnetzes hinter seiner MAC
   *[other] { $n } Adressen außerhalb des Subnetzes hinter seiner MAC
}
gw-evidence-dhcp = DHCP-Router-Option
gw-evidence-arp = ARP
card-gateway-evidence = Belege
help-mode = Erfassungsmodus: { $mode }. Startoptionen: --mode auto | host | mirror, --gateway, --local-net
help-kiosk = Kiosk-Modus: Die Szenen wechseln nach der Liste in [kiosk]; eine Anomalie schaltet auf die Szene, die ihre Quelle zeigt. In den 3D-Szenen folgt die Regiekamera echten Dingen (das Abzeichen sagt, wem). Die Ruhezeit dimmt und schaltet stumm; das HUD verschiebt sich leicht gegen Einbrennen. F10 / Esc öffnet das Menü.
pl-rtt-none = RTT –
pl-status = { $planets } Hosts · { $measured } mit RTT · Kometen 1:{ $n } · { $rate }
legend-pl-sun-title = Der Stern = dieser Rechner (Spiegelport: das Gateway)
legend-pl-sun-body = Größe und Helligkeit = gesamter Durchsatz der letzten Sekunde. Ohne Verkehr leuchtet er schwach und steht still. An einem Spiegelport gibt es keinen „dieser Rechner“: Der Stern ist das aus dem Verkehr abgeleitete Gateway oder das „beobachtete Netz“, wenn keines ableitbar ist.
legend-pl-planet-title = Ein Planet = ein entfernter Host
legend-pl-planet-body = Größe = mit ihm ausgetauschte Bytes der letzten Minute. Farbe = Verkehrsart mit den meisten Bytes.
legend-pl-orbit-title = Bahnradius = RTT
legend-pl-orbit-body = Die niedrigste gemessene Umlaufzeit zum Host, logarithmisch: Ringe bei 1, 10 und 100 ms. Nahe Server kreisen eng, die andere Seite der Welt weit draußen. Passiv gemessen (TCP-Handshake und ACKs, DNS, Ping, QUIC) – Bitfrost sendet nie etwas.
legend-pl-no-rtt-title = Gestrichelter Außenring = RTT nicht gemessen
legend-pl-no-rtt-body = Ein Host ohne RTT-Messung wartet auf diesem Ring, nie in einer geschätzten Entfernung.
legend-pl-motion-title = Bewegung auf der Bahn = Daten
legend-pl-motion-body = Ein Planet rückt proportional zu den ausgetauschten Bytes vor (eine Umdrehung pro 8 MB). Ein untätiger Host steht still.
legend-pl-ice-title = Eisring = verschlüsselt
legend-pl-ice-body = Die meisten Bytes des Hosts in der letzten Minute waren verschlüsselt (TLS, QUIC, VPN, SSH).
legend-pl-moon-title = Monde = aktive Verbindungen
legend-pl-moon-body = Ein Mond pro Verbindung zum Host mit einem Paket in den letzten 10 s (höchstens 12, die aktivsten). Ein Mond rückt pro Paket einen festen Schritt vor, seine Geschwindigkeit ist also die Paketrate.
legend-pl-comet-title = Kometen = Pakete
legend-pl-comet-body = Ein Paket zwischen Stern und Planet: nach außen = von uns gesendet, nach innen = empfangen.
legend-pl-life-title = Neuer Host, stiller Host
legend-pl-life-body = Ein neuer Host bildet sich aus einem Staubring. Ein Host, der eine Minute schweigt, verblasst binnen 5 s.
legend-pl-scanner-title = Irrläufer = Scanner
legend-pl-scanner-body = Ein Host, der binnen 5 s viele Ports probiert (oder als Anomalie gemeldet ist), verlässt seine Bahn und fliegt mit roten Kometen gerade durch das System. Er bewegt sich nur mit seinen Versuchen.
legend-pl-labels-title = Beschriftungen
legend-pl-labels-body = Die aktivsten Planeten (mehr in einem größeren Panel) sowie ausgewählte, neue und anomale zeigen Name, Adresse und RTT. Der Name ist der Servername (SNI), der vom Gerät angekündigte Name (mDNS, DHCP), eine DNS-Antwort oder der Hersteller der Netzwerkkarte eines LAN-Geräts. Im Stealth-Modus verborgen, im Promo-Modus erfunden.
legend-pl-sampling-title = Kometen 1:N
legend-pl-sampling-body = Bei mehr Paketen als Kometen wird jedes N-te Paket gezeichnet (immer dieselbe Regel). Bei mehr als 200 Hosts jeder N-te Planet in Adressreihenfolge.

## Kollisionsdetektor (Szene 5)

scene-collider = Kollisionsdetektor
legend-section-collider = Der Kollisionsdetektor
col-layer-tracker = Spurkammer L2/L3
col-layer-calo = Kalorimeter L4
col-layer-muon = Myonkammern L7
col-status = { $rate } Kollisionen/s · Spuren 1:{ $n } · Trigger { $triggers }
legend-col-collision-title = Blitz in der Mitte = neue Verbindung
legend-col-collision-body = Jede neue Verbindung ist eine Kollision in der Mitte; ein größeres erstes Paket gibt einen größeren Blitz.
legend-col-track-title = Spur = ein Paket
legend-col-track-body = Die ersten 8 Pakete einer Verbindung, dann jedes 16. Farbe = Verkehrsart; eine Spur wird in 0,35 s gezeichnet und verblasst binnen 2,5 s.
legend-col-curvature-title = Krümmung = Paketgröße
legend-col-curvature-body = Große Pakete fliegen fast gerade, kleine rollen sich zu einer Schleife ein.
legend-col-charge-title = Biegerichtung = Richtung
legend-col-charge-body = Empfangene Pakete biegen sich zur einen Seite, gesendete zur anderen – wie Ladungen im Magnetfeld.
legend-col-jet-title = Jet = eine Verbindung
legend-col-jet-body = Die Spuren einer Verbindung starten um denselben Winkel, abgeleitet aus der Verbindung (für dieselbe Verbindung immer derselbe).
legend-col-hits-title = Punkte in der Spurkammer = Lagentreffer (L2/L3)
legend-col-hits-body = Wo eine Spur eine der drei Lagen der Spurkammer kreuzt.
legend-col-calo-title = Kalorimetertürme = Bytes nach Port (L4)
legend-col-calo-body = Ein Turm pro Portspur (bekannte Dienste, dann logarithmisch). Höhe = Bytes der letzten Sekunden (sie klingen binnen Sekunden ab), Farbe = Verkehrsart mit den meisten Bytes.
legend-col-muon-title = Goldring in den Myonkammern = Protokoll erkannt (L7)
legend-col-muon-body = Eine Verbindung mit erkanntem Anwendungsprotokoll (dns, tls, quic…) hinterlässt einen Treffer in ihrem Jetwinkel am äußeren Mantel, beschriftet mit dem Protokoll.
legend-col-trigger-title = TRIGGER
legend-col-trigger-body = Interessante Ereignisse: ein neuer Servername (SNI), eine neue Datei, eine Anomalie. Eine rote Marke mit Text im Winkel der Verbindung für 4 s; ihre Spuren werden heller gezeichnet.
legend-col-layers-title = Detektorrahmen
legend-col-layers-body = Statisch: Ringe der Spurkammer (L2/L3), Kalorimeter (L4), achteckiger Myonmantel (L7) und die Strahlachse. Ohne Pakete bewegt sich nichts.
legend-col-sampling-title = Spuren 1:N
legend-col-sampling-body = Bei mehr Paketen als der Detektor zeichnen kann, bekommt jedes N-te geeignete Paket eine Spur (immer dieselbe Regel); N ist das Gesamtverhältnis von Paketen zu Spuren.

hud-sound-shown = Ton 1:{ $n }
demo-phase-evening = Abend, ruhig
demo-phase-stream = Streaming
demo-phase-calm = ruhig
demo-phase-port-scan = Portscan
demo-phase-music = Musik
demo-phase-update = Firmware-Updates
demo-phase-new-device = neues Gerät
demo-phase-arp-spoof = ARP-Spoofing
demo-phase-rogue-dhcp = fremder DHCP-Server
demo-phase-dns-tunnel = DNS-Tunnel
demo-phase-llmnr = LLMNR-Poisoning
demo-phase-backup = Backup
demo-phase-night = Nacht, ruhig

legend-labels-title = Beschriftungen
legend-labels-body = Alle Szenen beschriften in einem Stil: Text auf dunklem, halbtransparentem, abgerundetem Hintergrund. Eine Beschriftung, die von ihrem Objekt abrücken musste, ist durch eine dünne Linie mit ihm verbunden. Beschriftungen verdecken nie einander oder das HUD; ohne Platz entfällt die am wenigsten aktive.
legend-camera-title = Kameraausschnitt
legend-camera-body = In den 3D-Szenen passt die Kamera den aktuellen Inhalt ins Panel ein. Sie gleitet nur, wenn sich der Inhalt ändert (ein Host, Zweig oder Vogel kommt oder geht), und hält dann an; von selbst bewegt sie sich nie. Ziehen dreht, das Mausrad zoomt zusätzlich, R setzt zurück.

## Yggdrasil (Szene 6)

scene-yggdrasil = Yggdrasil
legend-section-yggdrasil = Yggdrasil, der DNS-Baum
yg-root = Resolver
yg-nx = NXDOMAIN
yg-empty = leere Antwort
yg-error = Fehler
yg-unanswered = keine Antwort
yg-ttl = TTL { $s } s
yg-tunnel = sieht aus wie ein DNS-Tunnel
yg-tunnel-client = Client { $client }
yg-no-plain = in den letzten { $s } s kein unverschlüsseltes DNS gesehen
yg-encrypted-note = DNS über HTTPS / TLS ist verschlüsselt und kann nicht gezeigt werden
yg-encrypted = verschlüsselte DNS-Flüsse (DoH / DoT): { $n }
yg-status = { $names } Namen · { $rate } Anfragen/min · NXDOMAIN { $nx } · Pulse 1:{ $n } · Blätter 1:{ $ln }
legend-yg-root-title = Wurzel = der Resolver
legend-yg-root-body = Jede DNS-, mDNS- und LLMNR-Anfrage, die die Sonde sieht, beginnt hier. Die Größe wächst mit den Anfragen der letzten fünf Minuten. Kommt eine Minute lang kein unverschlüsseltes DNS, sagt die Wurzel es: DNS über HTTPS / TLS ist verschlüsselt und kann nicht gezeigt werden; die Zahl der verschlüsselten DNS-Flüsse (DoT, DoH zu bekannten Resolvern) steht dabei.
legend-yg-branch-title = Ast = Teil eines Namens
legend-yg-branch-body = Eine Anfrage nach api.github.com lässt Wurzel → com → github.com → api.github.com wachsen. Kein Ast ohne echte Anfrage. Dicke = Anfragen nach Namen im Ast in den letzten fünf Minuten (logarithmisch). Ein neuer Ast wächst innerhalb einer Sekunde heraus.
legend-yg-leaf-title = Grünes Blatt = beantworteter Name
legend-yg-leaf-body = Der Name hat eine Antwort mit Einträgen erhalten. Blattgröße = Anfragen nach diesem Namen in den letzten fünf Minuten; das Blatt blitzt bei einer Antwort auf.
legend-yg-pending-title = Weiße Knospe = wartet, graue Knospe = keine Antwort
legend-yg-pending-body = Eine weiße Knospe ist eine Anfrage, die noch auf ihre Antwort wartet. Kommt innerhalb von 5 s keine, wird sie grau.
legend-yg-nx-title = Roter Ring = NXDOMAIN
legend-yg-nx-body = Der Resolver sagt, dass der Name nicht existiert – ein Tippfehler, eine automatische Abfrage (wpad, isatap) oder ein erfundener Name, der einen Blick wert ist.
legend-yg-empty-title = Blasser Ring = leere Antwort, oranger Ring = Fehler
legend-yg-empty-body = Blass: Der Name existiert, hat aber keinen Eintrag des gefragten Typs (NODATA, oft IPv6). Orange: Der Resolver ist gescheitert oder hat abgelehnt (SERVFAIL, REFUSED…).
legend-yg-ttl-title = Gelbes Blatt, fallendes Blatt = TTL
legend-yg-ttl-body = Eine Antwort gilt für ihre TTL. Das Blatt vergilbt im letzten Fünftel und fällt, wenn sie abläuft. Negative und unbeantwortete Blätter fallen eine Minute nach ihrer letzten Anfrage. Ein kahler Ast geht mit seinem letzten Blatt.
legend-yg-graft-title = Gestrichelter cyanfarbener Bogen = CNAME-Pfropfung
legend-yg-graft-body = Der Name ist ein Alias: Sein Ziel wächst dort, wo es im Baum hingehört (oft ein CDN), und die Pfropfung verbindet beide. Der Alias lebt so lange wie der kürzeste Eintrag seiner Kette.
legend-yg-pulse-title = Lichtpuls = eine Anfrage
legend-yg-pulse-body = Jede Anfrage schickt einen Puls von der Wurzel den Ast hinauf zu ihrem Blatt.
legend-yg-tunnel-title = Roter Ast = sieht aus wie ein DNS-Tunnel
legend-yg-tunnel-body = Der Watcher hat gemessen, dass ein Client unter dieser Domain viele verschiedene, lange, kodiert aussehende Namen oder viele Daten sendet. Der Ast und alle Namen darunter bleiben bis 60 s nach der letzten Meldung rot; die Beschriftung nennt die Domain und den Client. Die Namen selbst werden nicht beschriftet. Es sieht aus wie ein Tunnel, ein Beweis ist es nicht. Beurteilt wird nur unverschlüsseltes DNS: DNS über HTTPS / TLS (DoH, DoT) ist verschlüsselt und nicht abgedeckt.
legend-yg-labels-title = Beschriftungen
legend-yg-labels-body = Der Resolver, die Top-Level-Domains und die meistgefragten Namen (mehr in einem größeren Panel), dazu ausgewählte, neue und NXDOMAIN-Namen, mit Zustand oder verbleibender TTL. In Stealth verborgen, in Promo erfunden.
legend-yg-sampling-title = Pulse 1:N, Blätter 1:N
legend-yg-sampling-body = Bei mehr Anfragen, als Pulse zeigen können, bekommt jede N-te Anfrage einen Puls; bei mehr als 2 500 Blättern wird jedes N-te in Namensreihenfolge gezeichnet (immer dieselbe Regel).

## Schwärme (Szene 7)

scene-flocks = Schwärme
legend-section-flocks = Die Schwärme
fl-lan = LAN
fl-nest = { $class } · { $n }
fl-predator = Raubvogel (Anomalie)
fl-pps = { $pps } Pakete/s
fl-status = { $birds } Vögel · { $flocks } Schwärme · { $predators } Raubvögel · Vögel 1:{ $n }
legend-fl-bird-title = Vogel = eine aktive Verbindung
legend-fl-bird-body = Jede Verbindung mit einem Paket in den letzten 15 s ist ein Vogel. Größe = Bytes der Verbindung (logarithmisch), Farbe = Art des Verkehrs.
legend-fl-speed-title = Fluggeschwindigkeit = Pakete pro Sekunde
legend-fl-speed-body = Die Pakete pro Sekunde der Verbindung in den letzten zwei Sekunden. Eine Verbindung ohne Pakete schwebt an Ort und Stelle – ohne Daten bewegt sich nichts.
legend-fl-flock-title = Schwarm und Nest = Art des Verkehrs
legend-fl-flock-body = Verbindungen derselben Art sammeln sich um ihr Nest. Sie umkreisen es (Richtung und Abstand aus der Verbindung selbst), halten sich an Mitte und Richtung des Schwarms und Abstand zu den Nachbarn – feste Regeln, kein Zufall.
legend-fl-takeoff-title = Start: LAN in der Mitte oder der Rand
legend-fl-takeoff-body = Eine von unserer Seite geöffnete Verbindung steigt aus dem LAN-Ring in der Mitte auf; eine von der Gegenseite geöffnete fliegt vom Rand herein. In beiden Fällen fliegt er innerhalb von 2,5 s zu seinem Platz am Nest – eine Reaktion auf die neue Verbindung; danach bewegen ihn nur noch seine Pakete.
legend-fl-landing-title = Landung = die Verbindung ist beendet
legend-fl-landing-body = Nach FIN oder RST oder 15 s ohne Paket sinkt der Vogel innerhalb von 2 s zu Boden und verschwindet.
legend-fl-predator-title = Roter Raubvogel = Anomalie
legend-fl-predator-body = Von den Detektoren markierte Pakete (ein Portscan, ein neues Gerät) bilden einen Raubvogel pro angreifendem Host. Er bewegt sich nur mit seinen markierten Paketen zum nächsten Schwarm; Vögel in seinem gestrichelten Kreis stieben auseinander, so schnell, wie er aktiv ist. Er verblasst 10 s nach seinem letzten markierten Paket.
legend-fl-labels-title = Beschriftungen
legend-fl-labels-body = Das LAN, jedes Nest mit Art und Zahl der Vögel, die Raubvögel mit der Adresse des Angreifers und die schnellsten Vögel mit Name oder Adresse und Paketen pro Sekunde. In Stealth verborgen, in Promo erfunden.
legend-fl-sampling-title = Vögel 1:N
legend-fl-sampling-body = Bei mehr als 2 000 aktiven Verbindungen ist jede N-te Verbindung (in fester Reihenfolge) ein Vogel.
scene-topology = Topologiekarte
legend-section-topology = Die Topologiekarte
topo-status = LAN { $lan } · Internet { $internet } · inaktiv { $idle } · Flüsse { $flows } · nach { $by } · Hosts 1:{ $n }
topo-by-provider = Anbieter (AS)
topo-by-owner = Eigentümer
topo-by-tld = Top-Level-Domain
topo-lan = LAN
topo-internet = Internet
topo-gateway = Gateway
topo-subnet = { $subnet } · { $n ->
    [one] { $n } Gerät
   *[other] { $n } Geräte
}
topo-subnet-behind = { $subnet } · hinter dem Gateway · { $n ->
    [one] { $n } Host
   *[other] { $n } Hosts
}
topo-no-address = noch ohne Adresse · { $n }
topo-switch = Switch ({ $proto })
topo-port = Port { $port }
topo-multicast = Multicast / Broadcast
topo-group = { $name } · { $n }
topo-group-unknown = unbekannt
topo-demo-data = Demodaten
topo-alert = Quelle der Anomalie
topo-new-device = neues Gerät
topo-returned = zurück nach Abwesenheit
topo-last-seen = zuletzt gesehen vor { $ago }
legend-topo-table-title = Der Tisch: LAN und Internet
legend-topo-table-body = Eine Karte aller Hosts, die die Aufzeichnung gesehen hat, von oben: das lokale Netz links, das Internet rechts, das Gateway dazwischen. Nichts verschwindet: ein Host bleibt auf der Karte, auch wenn er still wird.
legend-topo-gateway-title = Gateway
legend-topo-gateway-body = Das Gerät, dessen MAC-Adresse den Verkehr ins Internet trägt (der Router). Es ist der Mittelpunkt seines Subnetzes; Flüsse ins Internet laufen über es. An einem Spiegelport wird es abgeleitet (die meisten Adressen außerhalb des Subnetzes hinter seiner MAC, DHCP-Router-Option, ARP) und so markiert; weitere Gateways sind an ihrem Platz beschriftet. --gateway legt es fest. Es ist mit der Gateway-Adresse aus der Routing-Tabelle und seiner eigenen MAC beschriftet, nie mit der Adresse eines Hosts dahinter.
legend-topo-lan-host-title = LAN-Gerät
legend-topo-lan-host-body = Ein Gerät im lokalen Netz, benannt mit Ihrem Namen dafür (N in der Infokarte), seinem angekündigten mDNS- / DHCP-Hostnamen oder dem Hersteller seiner Netzwerkkarte, sonst mit seiner Adresse. Ein Klick öffnet seine Infokarte.
legend-topo-subnet-title = Subnetz
legend-topo-subnet-body = Geräte sind nach Subnetz gruppiert (IPv4 /24, IPv6 /64): das Subnetz des Gateways in Bögen um es herum, andere Subnetze als eigene Ringe, in Adressreihenfolge. Ein privates Subnetz, das über das Gateway erreicht wird, ist eine eigene Gruppe „hinter dem Gateway“: seine Hosts kommen mit der MAC des Routers an und werden daher nach Adresse gezeigt.
legend-topo-switch-title = Switch
legend-topo-switch-body = Ein quadratischer Rahmen: ein Switch, der sich selbst angekündigt hat (LLDP, CDP oder STP-BPDUs), mit Namen und Port, wenn er sie nannte. Switches werden nie aus dem Verkehr erschlossen.
legend-topo-net-host-title = Internet-Host
legend-topo-net-host-body = Ein entfernter Host mit öffentlicher Adresse, benannt nach dem dafür gesehenen Servernamen (TLS SNI, DNS), sonst mit seiner Adresse.
legend-topo-provider-title = Nach Anbieter gruppiert (O)
legend-topo-provider-body = Internet-Hosts in Gruppen nach ihrem autonomen System (dem Anbieter oder der Organisation, die die Adresse ankündigt) aus einer mit Bitfrost gelieferten Offline-Tabelle: IP-zu-ASN-Daten von DB-IP.com, CC BY 4.0, Stand 2026-12. Taste O wechselt Anbieter → Eigentümer → Top-Level-Domain.
legend-topo-demo-providers-title = Demo-Provider (Demodaten)
legend-topo-demo-providers-body = Die Demo nutzt Dokumentationsadressen, die keinem echten Provider gehören. Nur mit der Demo-Quelle erhalten sie erfundene Provider (für Dokumentation reservierte AS-Nummern), damit die Gruppierung nach Provider gezeigt werden kann; solche Gruppen und Infokarten-Zeilen sind als „Demodaten“ markiert. Live-Mitschnitt und Wiedergabe nutzen nur den echten IP-zu-ASN-Schnappschuss.
legend-topo-owner-title = Nach Eigentümer gruppiert (O)
legend-topo-owner-body = Internet-Hosts nach der Organisation, die den Servernamen betreibt, aus einer gepflegten Tabelle von Namenssuffixen (z. B. *.googlevideo.com → Google). Nur Domains, die eine Organisation selbst betreibt, sind aufgeführt.
legend-topo-tld-title = Nach Top-Level-Domain gruppiert (O)
legend-topo-tld-body = Internet-Hosts nach dem letzten Teil ihres Servernamens: .cz, .com, .eu, …
legend-topo-unknown-title = Unbekannte Gruppe
legend-topo-unknown-body = Ein gestrichelter Kreis: Hosts ohne Datenquelle für den aktuellen Schlüssel (kein AS in der Tabelle, kein Servername, kein aufgeführter Eigentümer). Eine Gruppe wird nie geraten.
legend-topo-multicast-title = Multicast / Broadcast
legend-topo-multicast-body = Gruppenadressen (mDNS, SSDP, DHCP, Broadcast) sind Ringe in einer Reihe hinter dem Gateway; Verkehr dorthin ist eine gestrichelte Linie, anders als die durchgezogenen Unicast-Kanten.
legend-topo-edge-title = Kante = ein Fluss
legend-topo-edge-body = Eine echte Verbindung zweier Hosts: je dicker, desto mehr Bytes pro Sekunde (logarithmisch); die Farbe ist ihre Verkehrsklasse. Sie verblasst, wenn der Fluss endet (FIN / RST oder 15 s ohne Paket); die Hosts bleiben.
legend-topo-idle-title = Inaktiver Host
legend-topo-idle-body = Ein Host ohne Pakete seit 30 s wird dunkler; sein Label sagt, wann er zuletzt gesehen wurde.
legend-topo-alert-title = Quelle der Anomalie
legend-topo-alert-body = Rot mit pulsierendem Ring: das Gerät, das die Belege einer Anomalie nennen (der Scanner, der ARP-Vergifter, der fremde DHCP-Server, der Client einer unverschlüsselten Anmeldung, …), wie im Anomalie-Panel.
legend-topo-new-title = Neues Gerät
legend-topo-new-body = Ein blinkender gelber Rahmen für 12 s: der Watcher sah ein Gerät, das er nicht kannte.
legend-topo-returned-title = Zurück nach Abwesenheit
legend-topo-returned-body = Ein oranger Ring: ein bekanntes Gerät kam nach langer Abwesenheit zurück (der Rückkehr-Hinweis).
legend-topo-layout-title = Festes Layout
legend-topo-layout-body = Plätze folgen festen Regeln (Adressreihenfolge auf den Ringen, Gruppen nach dem Hash ihres Schlüssels platziert); kommen Hosts hinzu, gleiten die anderen an ihren neuen Platz. Nichts bewegt sich zufällig.
legend-topo-labels-title = Labels
legend-topo-labels-body = Zuerst Anomaliequellen, neue Geräte, der ausgewählte Host, das Gateway, Subnetze, Switches und die größten Gruppen, dann die aktivsten Hosts und die zuletzt still gewordenen.
legend-topo-sampling-title = Stichprobe 1:N
legend-topo-sampling-body = Bei mehr als 4 096 Hosts wird jeder N-te (in fester Reihenfolge) gezeichnet; bei mehr als 4 000 Flüssen jeder N-te Fluss.

## Watcher: anomaly detectors (SPEC 2.7), their rules and evidence

w-arp-spoof = ARP-Spoofing
w-rogue-dhcp = fremder DHCP
w-rogue-ra = fremde Router-Ankündigung
w-llmnr-poison = Namensvergiftung
w-mac-flood = MAC-Flut
w-syn-flood = SYN-Flut
w-rst-storm = RST-Sturm
w-foreign-dns = fremdes DNS
w-looks-like-dns-tunnel = sieht aus wie ein DNS-Tunnel
w-password-unencrypted = Passwort unverschlüsselt gesendet
w-gateway-is-now = Gateway jetzt bei
w-is-now = jetzt bei
w-answers = antwortet für
w-arp-reply = Antwort auf eine Anfrage
w-arp-unsolicited-reply = unaufgeforderte Antwort
w-arp-gratuitous = unaufgeforderte Ankündigung
w-arp-request = Anfrage
w-back-after = ist zurück nach
w-randomized-mac = zufällige MAC
w-possibly = möglicherweise
watch-det-port-scan = Portscan
watch-det-new-device = Neues Gerät
watch-det-arp-spoof = ARP-Spoofing
watch-det-rogue-dhcp = Fremder DHCP-Server
watch-det-rogue-ra = Fremde IPv6-Router-Ankündigung
watch-det-llmnr-poison = LLMNR- / NetBIOS- / mDNS-Vergiftung
watch-det-mac-flood = MAC-Flut
watch-det-syn-flood = SYN-Flut
watch-det-rst-storm = RST-Sturm
watch-det-foreign-dns = Fremder DNS-Resolver
watch-det-dns-tunnel = Verdacht auf DNS-Tunnel
watch-det-cleartext-login = Unverschlüsselte Anmeldung
watch-det-return = Gerät zurück
watch-sev-info = Info
watch-sev-warn = Warnung
watch-sev-alert = Alarm
watch-sev-notice = Hinweis
watch-rule-port-scan = Eine Adresse hat innerhalb weniger Sekunden Verbindungsversuche (nacktes SYN) an viele verschiedene Ports eines Ziels geschickt.
watch-rule-new-device = Eine Netzwerkkarte, die Bitfrost beim Lernen des Netzes nicht gesehen hat (und die nicht in der Liste bekannter Geräte steht), hat mindestens zwei Rahmen gesendet.
watch-rule-arp-gateway = Ein Gerät beansprucht die IP-Adresse des Gateways mit seiner eigenen MAC, während das echte Gateway noch aktiv ist. Geräte, die ihm glauben, schicken ihren Internetverkehr über es (Man in the Middle).
watch-rule-arp-conflict = Zwei Netzwerkkarten beanspruchen dieselbe IP-Adresse, während der ursprüngliche Besitzer noch aktiv ist (Adresskonflikt oder ARP-Spoofing).
watch-rule-dhcp-rogue-server = Ein DHCP-Server, der weder konfiguriert noch bekannt ist, bietet Adressen an. Geräte, die sein Angebot annehmen, bekommen sein Gateway und seinen DNS-Server.
watch-rule-dhcp-options-changed = Der bekannte DHCP-Server verteilt plötzlich ein anderes Gateway oder einen anderen DNS-Server als zuvor.
watch-rule-ra-rogue-router = Ein unbekanntes Gerät kündigt sich als IPv6-Router an. Geräte können ihren IPv6-Verkehr über es senden.
watch-rule-ra-spoofed = Jemand sendet Router-Ankündigungen mit der Adresse des bekannten Routers von einer anderen MAC (mit Lebensdauer 0 entfernt das den echten Router).
watch-rule-ra-lifetime-zero = Ein unbekanntes Gerät sendet eine Router-Ankündigung mit Lebensdauer 0, die trotzdem ein Präfix oder DNS-Server enthält: Es konfiguriert Geräte, ohne ihr Router zu sein.
watch-rule-ra-prefix-changed = Der bekannte IPv6-Router kündigt ein anderes Präfix an als zuvor.
watch-rule-ra-rdnss-changed = Der bekannte IPv6-Router kündigt einen anderen DNS-Server an als zuvor.
watch-rule-name-owned-by-other = Ein Host beantwortet eine Namensanfrage (LLMNR, NetBIOS oder mDNS) mit seiner eigenen Adresse für einen Namen, den ein anderer Host angekündigt hat.
watch-rule-name-not-own = Ein Host beantwortet eine LLMNR- oder NetBIOS-Anfrage für einen fremden Namen mit seiner eigenen Adresse (Vergiftungswerkzeuge beantworten jede Frage).
watch-rule-names-many = Ein Host beantwortet innerhalb einer Minute LLMNR- oder NetBIOS-Anfragen für mehrere verschiedene Namen mit seiner eigenen Adresse.
watch-rule-mac-flood = In einer Sekunde sind weit mehr neue Netzwerkkarten aufgetaucht als üblich; das kann die Adresstabelle eines Switches überlaufen lassen, sodass er Verkehr an alle Ports schickt.
watch-rule-syn-flood = Ein Ziel erhält pro Sekunde weit mehr nie abgeschlossene Verbindungsversuche (halboffene SYN) als üblich.
watch-rule-rst-storm = Ein Ziel erhält pro Sekunde weit mehr Verbindungsabbrüche (RST) als üblich.
watch-rule-foreign-dns = Ein Gerät sendet DNS-Anfragen an einen Resolver, der im Netz weder konfiguriert noch angekündigt ist (fest eingetragener Resolver oder DNS, das den Filter des Netzes umgeht).
watch-rule-dns-tunnel = Sieht aus wie ein DNS-Tunnel: Innerhalb von zwei Minuten fragte ein Client unter einer Domain auf mindestens drei von vier verdächtige Arten – viele verschiedene Namen, lange kodiert aussehende Namen, überwiegend TXT- / NULL- / CNAME-Anfragen, viele übertragene Daten. Ein einzelnes Anzeichen genügt nicht. Sichtbar ist nur unverschlüsseltes DNS, nicht DoH oder DoT.
watch-rule-cleartext-login = Eine Anmeldung wurde ohne Verschlüsselung gesendet (FTP, POP3, IMAP, SMTP, Telnet oder HTTP Basic): Jeder auf dem Weg kann das Passwort lesen. Bitfrost vermerkt nur, dass ein Passwort gesendet wurde; weder Passwort noch Benutzername werden gespeichert.
watch-rule-device-returned = Ein bekanntes Gerät hat wieder einen Frame gesendet, nachdem es länger als die eingestellte Zeit still war (watch.return.absent_after, standardmäßig 2 Stunden). Eine bekannte MAC, die nach einer Abwesenheit wieder auftaucht, kann ein von außerhalb zurückgekehrtes Gerät oder eine geklonte MAC sein.
watch-field-mac = MAC
watch-field-ip = IP-Adresse
watch-field-peak-rate = Spitzenrate
watch-field-baseline = übliche Rate
watch-field-sample-mac = Beispiel-MAC
watch-field-claimed-ip = beanspruchte Adresse
watch-field-claiming-mac = beansprucht von
watch-field-owner-mac = echter Besitzer
watch-field-victim-mac = gesendet an
watch-field-arp-message = ARP-Nachricht
watch-field-server = Server
watch-field-server-mac = Server-MAC
watch-field-router-option = angebotenes Gateway
watch-field-dns-option = angebotenes DNS
watch-field-learned-router = bekanntes Gateway
watch-field-learned-dns = bekanntes DNS
watch-field-trusted-server = bekannter Server
watch-field-offered-ip = angebotene Adresse
watch-field-client-mac = Client
watch-field-router = Router
watch-field-router-mac = Router-MAC
watch-field-router-lifetime = Router-Lebensdauer (s)
watch-field-prefix = Präfix
watch-field-prefix-length = Präfixlänge
watch-field-rdnss = DNS-Server (RDNSS)
watch-field-trusted-mac = MAC des bekannten Routers
watch-field-responder = Antwortender
watch-field-responder-mac = MAC des Antwortenden
watch-field-protocol = Protokoll
watch-field-asked-by = gefragt von
watch-field-name-owner = Name gehört
watch-field-own-name = eigener Name
watch-field-name = Name
watch-field-target = Ziel
watch-field-port = Port
watch-field-sources = Quellen (ca.)
watch-field-device = Gerät
watch-field-device-mac = Geräte-MAC
watch-field-resolver = Resolver
watch-field-expected-resolver = erwarteter Resolver
watch-field-scanner = Scanner
watch-field-scanner-mac = Scanner-MAC
watch-field-ports = Ports
watch-field-window-s = Fenster (s)
watch-field-client = Client
watch-field-domain = Domain
watch-field-unique-names = verschiedene Namen
watch-field-bytes = übertragene Bytes
watch-field-encoded-names = kodiert aussehende Namen
watch-field-data-questions = TXT- / NULL- / CNAME-Anfragen
watch-field-away = abwesend
card-title-anomaly = Anomalie
card-anomaly = Anomalie
card-detector = Detektor
card-severity = Schwere
card-rule = Regel
card-seen = gesehen
card-seen-value = zuerst { $first }, zuletzt { $last } (Dauer { $span })
card-anomaly-packets = Pakete
card-anomaly-packets-value = { $packets ->
    [one] { $packets } Paket
   *[other] { $packets } Pakete
  }, { $times ->
    [one] einmal
   *[other] { $times }-mal
  }
