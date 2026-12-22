# Bitfrost UI texts – Spanish (machine translation, to be reviewed)
# Every other file must have exactly the same message ids.
# Keys (F1, P, …) are not translated; only their descriptions.

## Language names (shown in the help overlay and when switching with F2)

lang-name-en = English
lang-name-cs = Čeština
lang-name-ja = 日本語
lang-name-de = Deutsch
lang-name-zh-CN = 简体中文
lang-name-es = Español
hud-lang-switched = Idioma: { $lang }

## HUD

hud-net-line = red { $pps } pps { $mbit } Mbit/s   disco { $iops } IOPS { $mbs } MB/s
hud-bar-net = red
hud-bar-disk = disco
hud-anomalies = !! ANOMALÍAS
hud-demo = DEMO
hud-promo = PROMO
hud-privacy = privacidad: { $level }
hud-shown = mostrado 1:{ $n }
hud-shown-ctrl = (SYN/FIN 1:{ $ctrl })
hud-frozen = CONGELADO
hud-corner-hint = ? = ayuda   L = leyenda
hud-kiosk = KIOSK · { $scene } · { $why }
kiosk-why-rotation = rotación
kiosk-why-key = elegida con una tecla
kiosk-why-anomaly = anomalía: { $detector }
kiosk-cam-overview = vista general
kiosk-cam-new-device = siguiendo: dispositivo nuevo
kiosk-cam-busiest = siguiendo: flujo con más tráfico
kiosk-cam-anomaly = siguiendo: origen – { $detector }
kiosk-quiet = horas de silencio
state-on = sí
state-off = no

privacy-lab = lab
privacy-office = oficina
privacy-stealth = sigilo
privacy-promo = promo

audio-muted = sonido: silenciado
audio-quiet = sonido: silenciado (horas de silencio)
audio-volume = sonido { $vol } %
audio-no-device = sonido: sin dispositivo
audio-error = sonido: error de dispositivo
audio-unsupported = sonido: no compatible

## F3 performance overlay

overlay-fps = fps { $fps }   cpu { $cpu } ms   gpu { $gpu }
overlay-events = eventos/s { $events }   descartados { $dropped }   del anillo/fotograma { $drained }
overlay-kernel = descartados por el kernel { $kernel }
overlay-particles = partículas { $particles }   gotas { $drops }  formas { $shapes }  chispas { $sparks }
overlay-flows = { $flows ->
    [one] { $flows } flujo
   *[other] { $flows } flujos
}   cadenas/s { $strings }   apariciones descartadas { $spawns }
overlay-adapter = adaptador { $adapter }
overlay-post = resplandor { $bloom }  estelas { $trails }  líneas { $scan }  crt { $crt }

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

w-to-us = hacia nosotros
w-from-us = desde nosotros
w-share = recurso compartido
w-encrypted = cifrado
w-opens = abre
w-negotiated = negociado
w-looking-for = busca
w-registers = registra
w-releases = libera
w-empty = vacío
w-service = servicio
w-leaving = sale
w-reply = respuesta
w-wants = quiere
w-no-sni = sin SNI
w-port-scan = escaneo de puertos
w-ports = puertos
w-new-unknown-mac = nueva MAC desconocida

## Traffic classes: short label (HUD bars) and description (legend)

class-plain = claro
class-tls = tls
class-quic = quic
class-vpn = vpn
class-ssh = ssh
class-media = medios
class-hi-ent = aleat
class-bcast = difus
class-icmp = icmp
class-disk-r = disco l
class-disk-w = disco e
class-anom = anom

class-desc-plain = Datos sin cifrar que cualquiera en el camino podría leer (HTTP, DNS, FTP, texto plano).
class-desc-tls = Tráfico cifrado de webs y aplicaciones (HTTPS y otras conexiones TLS).
class-desc-quic = Tráfico web cifrado mediante QUIC (HTTP/3), usado por navegadores y servicios de vídeo.
class-desc-vpn = Túneles (WireGuard, IPsec, OpenVPN): tráfico envuelto y cifrado en su conjunto.
class-desc-ssh = Terminal remoto y copia de archivos mediante SSH (cifrado).
class-desc-media = Multimedia y datos comprimidos: vídeo, imágenes, archivos comprimidos.
class-desc-hi-ent = Datos desconocidos que parecen aleatorios – probablemente cifrados o comprimidos.
class-desc-bcast = Mensajes para todos en la red local (ARP, mDNS, DHCP, descubrimiento de dispositivos).
class-desc-icmp = Mensajes de control de la red, p. ej. ping y «destino inalcanzable».
class-desc-disk-r = Datos leídos de un disco.
class-desc-disk-w = Datos escritos en un disco.
class-desc-anom = Algo inusual que merece un vistazo, encontrado por el Watcher (escaneo de puertos, dispositivo nuevo, suplantación ARP, DHCP no autorizado …).

## Help overlay (? or F1)

help-title = Teclas
help-close = ? / F1 / Esc cierra esta ayuda
help-group-view = Vista
help-group-privacy = Privacidad
help-group-effects = Efectos de imagen
help-group-sound = Sonido
help-group-app = Aplicación
help-key-fullscreen = pantalla completa
help-key-hud = mostrar u ocultar el HUD (con esta indicación en la esquina)
help-key-overlay = panel de rendimiento
help-key-labels = etiquetas de dirección junto a las formas
help-key-legend = leyenda: qué significa cada objeto de la escena
help-key-help = esta ayuda
help-key-language = cambiar idioma ({ $lang })
help-key-layout = disposición de paneles: 1, 2, 1+2, 2x2, 3x3
help-key-privacy = nivel de privacidad: lab / oficina / sigilo / promo (ahora { $level })
help-key-freeze = bullet time: congela todos los paneles, la cámara gira alrededor del instante congelado
help-key-bloom = resplandor (brillo)
help-key-trails = estelas
help-key-scanlines = líneas de barrido
help-key-crt = curvatura CRT y aberración de color
help-key-sound = sonido sí / no (activo al inicio, --mute empieza en silencio)
help-key-volume = volumen
help-key-screenshot = captura de pantalla (PNG)
help-key-menu = menú de inicio (Esc: tras cerrar una tarjeta o superposición)
help-key-quit = salir

## Legend (L)

legend-title = Leyenda – { $scene }
legend-close = L / Esc cierra la leyenda
legend-section-rain = La lluvia
legend-section-shapes = Formas de los paquetes
legend-section-colors = Colores – tipo de tráfico
legend-section-hud = Paneles e indicadores
scene-rain = Lluvia

legend-rain-column-title = Columna
legend-rain-column-body = Cada columna pertenece a una conexión (un «flujo»: una conversación entre dos programas). La misma conexión conserva su columna. Cuando una conexión termina, su columna se queda en silencio.
legend-rain-drop-title = Gota que cae
legend-rain-drop-body = Paquetes de una conexión que acaban de llegar. Gota más rápida = más datos por segundo. Estela más larga = más paquetes desde la gota anterior. Más brillante = más bytes. Color = tipo de tráfico.
legend-rain-glyph-text-title = Letras legibles
legend-rain-glyph-text-body = Los bytes reales de los datos sin cifrar, mostrados como texto (páginas web, nombres, comandos).
legend-rain-glyph-hex-title = Dígitos hexadecimales
legend-rain-glyph-hex-body = Datos binarios o simples cabeceras de paquetes, dos dígitos por byte.
legend-rain-glyph-kana-title = Katakana
legend-rain-glyph-kana-body = Datos cifrados o de aspecto aleatorio: sus bytes no significan nada para un observador, así que se dibujan como katakana. Los caracteres solo cambian con un paquete nuevo.
legend-rain-text-drop-title = Palabras que caen
legend-rain-text-drop-body = Un nombre reconocido en el tráfico (dirección web, nombre de archivo, dispositivo) cae como una palabra legible. Las palabras más largas caen algo más rápido para que se puedan leer.
legend-rain-white-head-title = Cabeza blanca
legend-rain-white-head-body = El primer carácter de una gota es blanco cuando los datos son texto plano sin cifrar.
legend-rain-shape-cube-solid-title = Cubo sólido
legend-rain-shape-cube-solid-body = Un paquete de datos TCP (conexión fiable). Tamaño = longitud del paquete, velocidad = caudal de la conexión, giro = paquetes por segundo. Desde arriba = entrante, desde abajo = saliente.
legend-rain-shape-cube-wire-title = Cubo de alambre
legend-rain-shape-cube-wire-body = Se está abriendo una nueva conexión TCP (SYN). Aparece una vez al inicio de una conexión.
legend-rain-shape-sphere-title = Esfera
legend-rain-shape-sphere-body = Un paquete UDP (mensaje rápido sin conexión), p. ej. una consulta de nombre DNS. Tamaño, velocidad y giro como en el cubo.
legend-rain-shape-needle-title = Aguja
legend-rain-shape-needle-body = Un paquete QUIC (web cifrada moderna, HTTP/3). Apunta en su dirección de movimiento y gira sobre su eje.
legend-rain-shape-crystal-title = Cristal
legend-rain-shape-crystal-body = Un paquete TLS (conexión cifrada). Cuanto más dura la conexión, más caras tiene el cristal (4, 6, 8, 12).
legend-rain-shape-hex-title = Hexágono
legend-rain-shape-hex-body = Un paquete de un túnel VPN: el hexágono se traga una pequeña esfera – otro tráfico oculto dentro del túnel.
legend-rain-shape-ring-title = Anillo
legend-rain-shape-ring-body = Un mensaje ICMP, p. ej. ping. Una petición crece hacia fuera, una respuesta se encoge hacia dentro, los errores crecen rápido. Tamaño = longitud del mensaje, posición = la pareja de ordenadores.
legend-rain-fin-title = Cubo que se desintegra
legend-rain-fin-body = Una conexión TCP se cierra con normalidad (FIN): el cubo se encoge en chispas. Más chispas = más paquetes transportó la conexión, chispas más rápidas = más datos.
legend-rain-rst-title = Destello rojo
legend-rain-rst-body = Una conexión TCP se corta de golpe (RST): un destello rojo con chispas.
legend-rain-wave-title = Onda por la pantalla
legend-rain-wave-body = Un mensaje de difusión a toda la red local (p. ej. ARP: «¿quién tiene esta dirección?»). Onda más alta = más difusiones en el último segundo.
legend-rain-glitch-title = Interferencia
legend-rain-glitch-body = La imagen se rasga en bandas rojas cuando se detecta una anomalía de nivel alerta (p. ej. suplantación ARP de la puerta de enlace o un servidor DHCP no autorizado). Las advertencias y la información no la rasgan; se desvanece en aproximadamente medio segundo.
legend-rain-labels-title = Etiquetas de dirección (I)
legend-rain-labels-body = Junto a las formas de las conexiones más activas: la dirección remota (un número por línea), el puerto y el protocolo, y un nombre reconocido.
legend-rain-ticker-title = Teletipo (abajo a la izquierda)
legend-rain-ticker-body = Nombres y mensajes reconocidos en el tráfico, escritos a medida que llegan: consultas de nombres, direcciones web, archivos, dispositivos. La etiqueta de la izquierda indica de dónde vienen.
legend-rain-bars-title = Barras de clases (arriba a la izquierda)
legend-rain-bars-body = Proporción de cada tipo de tráfico en los bytes de los últimos segundos, red y disco por separado, con paquetes y datos por segundo encima.
legend-rain-anomaly-panel-title = Panel de anomalías (abajo a la derecha)
legend-rain-anomaly-panel-body = Una línea por anomalía: tiempo desde el inicio, gravedad (○ información, ◆ aviso, ● advertencia, ▲ alerta), qué pasó, y ×N cuando se repitió. Tras una alerta el panel crece unos segundos. Un clic en una línea (o en el panel) muestra las pruebas.
legend-rain-notice-title = Aviso (◆ naranja)
legend-rain-notice-body = Entre información y advertencia: un dispositivo conocido volvió tras una larga ausencia («Teléfono volvió tras 2 h 14 min»); es relevante para la seguridad, puede ser una MAC clonada o un dispositivo que vuelve desde fuera de la red. Aparece en el panel de anomalías y en el registro de eventos con un suave campanilleo, sin alarma ni rasgado. [watch.return] en la configuración fija el tiempo.
legend-rain-sampling-title = mostrado 1:N
legend-rain-sampling-body = Cuando hay más paquetes de los que se pueden dibujar, solo uno de cada N recibe una forma (siempre con la misma regla, nunca al azar). Las gotas nunca se reducen.
legend-rain-demo-title = DEMO
legend-rain-demo-body = Los datos proceden del generador integrado, no de una red real. El perfil home (predeterminado) reproduce un ciclo de unos diez minutos; la insignia nombra su fase, p. ej. «DEMO · escaneo de puertos». Los ataques escenificados son paquetes normales que los detectores deben encontrar por sí solos.
legend-quality-title = Nivel de calidad
legend-quality-body = Baja, Media, Alta o Ultra. Los niveles altos muestran más datos reales (menor muestreo, historial de trigramas más largo) y dibujan más nítido (resolución completa, bloom; Ultra dibuja a 1,5× y reduce); ninguno añade un efecto sin datos. Por defecto el nivel se elige según el tiempo de GPU medido al arrancar y baja un nivel si los fotogramas por segundo se quedan por debajo de 30 – la insignia dice entonces «reducida». En Ajustes se puede fijar un nivel.
legend-kiosk-title = KIOSK
legend-kiosk-body = Modo quiosco para una pantalla de recepción (--kiosk): qué escena se ve y por qué se eligió. «rotación» = la siguiente escena de la lista tras su tiempo de permanencia ([kiosk] playlist, dwell; una escena sin sus datos se omite); «anomalía: …» = un aviso o una alerta de un detector cambió a la escena que resalta su origen, que se mantiene al menos anomaly_hold segundos. Nada se elige al azar; sin datos la imagen queda quieta.
legend-kiosk-camera-title = Cámara directora
legend-kiosk-camera-body = Solo en modo quiosco ([kiosk] director_camera): en las escenas 3D la cámara solo se mueve hacia cosas reales: el origen de la anomalía actual, un dispositivo nuevo o el flujo con más tráfico de los últimos 10 s si lleva al menos un cuarto de los bytes. Sin ellos descansa en la vista general y queda quieta. Los movimientos son lentos y cada objetivo se mantiene al menos 12 s (el origen de una anomalía 20 s). La insignia del quiosco dice qué sigue («siguiendo: …», «vista general»); un objetivo que la escena no dibuja la deja en la vista general.
legend-quiet-title = Horas de silencio
legend-quiet-body = Cuidado de la pantalla, no datos: en modo quiosco, durante las horas de silencio ([kiosk] quiet_hours, hora local, por defecto 22:00–07:00) toda la imagen se atenúa a quiet_brightness y el sonido se silencia; la insignia dice «horas de silencio». Una anomalía se muestra igualmente y devuelve el brillo completo durante su retención; después la pantalla vuelve a atenuarse.
legend-burnin-title = Protección contra quemado
legend-burnin-body = Cuidado de la pantalla, no datos: en modo quiosco todo el HUD se desplaza unos píxeles cada 3 minutos siguiendo un anillo lento (un ciclo de 27 minutos), y un recuadro del HUD cuyo texto no ha cambiado en 10 minutos se atenúa ligeramente hasta que cambie. Protege pantallas que funcionan durante días; no muestra nada sobre la red.
legend-rain-promo-title = PROMO
legend-rain-promo-body = Modo promocional para vídeos: las direcciones y los nombres de dispositivos y archivos se sustituyen por otros falsos pero realistas. El mismo valor real recibe siempre el mismo valor falso.

## Paneles y disposiciones (M3)

help-group-panels = Paneles
help-key-panel = siguiente panel (L, ?, S, 1–8 y V se refieren al panel activo)
help-key-zoom = panel activo a pantalla completa y de vuelta
help-key-source = fuente del panel activo: todas, luego cada una
help-key-scene = escena del panel activo: 1 lluvia, 2 cascada, 3 cubo de trigramas, 4 planetario, 5 detector de colisiones, 6 Yggdrasil (árbol DNS), 7 bandadas, 8 mapa de topología
help-key-filter = filtro del cubo de trigramas: todo / texto / cifrado / comprimido / un flujo
help-key-split = cubo de trigramas: un cubo / LAN e Internet lado a lado
help-key-group = mapa de topología: agrupar Internet por proveedor / propietario / dominio de nivel superior
help-mouse-click = clic
help-mouse-drag = arrastrar, rueda
help-key-click = ficha del objeto bajo el cursor o de una línea de anomalía (Esc la cierra)
help-key-name = poner nombre al dispositivo de la red local de la ficha abierta (Enter guarda, Esc cancela)
help-key-drag = girar y acercar la cámara de un panel 3D
panel-title = { $n } · { $scene } · { $source }
panel-source-all = todas las fuentes
panel-source-missing = { $source } (no activa)
scene-waterfall = Cascada
scene-trigram = Cubo de trigramas
toast-layout = Disposición { $layout }
toast-layout-reloaded = Disposición recargada de la configuración: { $layout }
toast-layout-error = Error de configuración – la disposición no cambia (ver el registro)
toast-source = Fuente: { $source }
toast-name-saved = Nombre guardado
toast-name-session = Nombre fijado para esta sesión (solo se guarda con captura en vivo)
toast-name-removed = Nombre eliminado
toast-name-lan-only = Solo se puede nombrar un dispositivo de la red local
toast-scene = Escena: { $scene }
toast-scene-later = La escena { $n } aún no está disponible
toast-filter = Filtro: { $filter }
toast-filter-none = El filtro (V) pertenece al cubo de trigramas (tecla 3)
toast-split-on = Cubo de trigramas: LAN e Internet lado a lado
toast-split-off = Cubo de trigramas: un cubo
toast-topo-group = Mapa de topología: Internet agrupado por { $by }
toast-split-none = La vista dividida (D) pertenece al cubo de trigramas (tecla 3)
toast-quality-lowered = Menos de 30 fps: calidad reducida a { $preset }
menu-tagline = visualización pasiva de la red
menu-running = En marcha: { $source }
menu-resume = Volver a la visualización
menu-resume-hint = Cierra el menú; { $source } sigue en marcha (Esc, F10).
menu-demo = Iniciar demo
menu-demo-hint = Tráfico sintético del generador integrado: sin acceso a la red ni permisos de captura. Elija el perfil hogar u oficina.
menu-profile-home = Hogar
menu-profile-home-hint = Un hogar en un puerto espejo: paquetes reales por el clasificador real, una línea de tiempo de diez minutos con ataques escenificados que los detectores deben encontrar.
menu-profile-office = Oficina
menu-profile-office-hint = Un ordenador de oficina con mucha actividad: todas las clases de tráfico a la vez.
menu-live = Iniciar captura en vivo
menu-live-hint = Observa pasivamente una interfaz de red real (no se envía nada). La interfaz con la ruta predeterminada está preseleccionada.
menu-live-unavailable = La captura en vivo solo existe en Linux por ahora (la demo y la reproducción pcap funcionan en todas partes).
menu-live-none = No se encontraron interfaces de red.
menu-live-default = ruta predeterminada
menu-replay = Reproducir un archivo pcap
menu-replay-hint = Reproduce una captura pcap o pcapng a su propia velocidad.
menu-replay-path = Archivo
menu-replay-path-empty = (Enter para escribir una ruta)
menu-replay-path-hint = Enter, escriba la ruta de un archivo .pcap o .pcapng, Enter otra vez.
menu-replay-start = Iniciar la reproducción
menu-replay-found = Encontrados aquí y en Descargas:
menu-settings = Ajustes
menu-settings-hint = Idioma, privacidad, sonido, calidad, disposición y qué ocurre en el próximo inicio. Se guarda al instante.
menu-set-lang = Idioma
menu-set-privacy = Nivel de privacidad
menu-set-privacy-hint = Lab y office muestran direcciones y nombres, stealth los oculta, promo los sustituye por otros inventados (para grabaciones de pantalla).
menu-set-scheme = Esquema de sonido
menu-set-volume = Volumen
menu-set-quality = Calidad
menu-set-quality-hint = Los niveles altos muestran más datos reales y dibujan más nítido. Automático elige según el tiempo de GPU medido y baja un nivel por debajo de 30 fps.
menu-quality-auto = automático ({ $preset })
menu-set-layout = Disposición predeterminada
menu-set-layout-hint = Paneles en pantalla: 1, 2, 1+2, 2x2 o 3x3 (G cambia en marcha).
menu-set-start = Al iniciar
menu-set-start-hint = Qué hace Bitfrost al iniciarse sin una orden: mostrar este menú, iniciar la demo, iniciar la captura en vivo en la interfaz con la ruta predeterminada o el modo quiosco para una pantalla de recepción (captura en vivo a pantalla completa, la demo donde la captura no puede iniciarse, escenas en rotación).
menu-start-menu = mostrar el menú
menu-start-demo = iniciar la demo
menu-start-live = iniciar la captura en vivo
menu-start-kiosk = iniciar en modo quiosco
menu-detectors = Detectores
menu-detectors-hint = Activa o desactiva cada detector. Tiene efecto inmediato, también para la fuente en marcha, y se guarda con los ajustes.
menu-kiosk = Modo quiosco
menu-kiosk-hint = La pantalla de recepción: qué escenas se turnan y durante cuánto tiempo, la cámara directora y las horas de silencio. Se guarda con los ajustes; un quiosco en marcha aplica los cambios al momento.
menu-kiosk-scene = Escena: { $scene }
menu-kiosk-scene-hint = En la rotación o no (el número es su lugar en la lista). Al menos una escena se queda.
menu-kiosk-in = en rotación
menu-kiosk-out = fuera de rotación
menu-kiosk-seconds = { $s } s
menu-kiosk-dwell = Tiempo por escena
menu-kiosk-dwell-hint = Cuánto tiempo se queda cada escena de la lista antes de que la siguiente con algo que mostrar tome el relevo.
menu-kiosk-hold = Retención de anomalía
menu-kiosk-hold-hint = Una anomalía nueva cambia a la escena que muestra su origen y la mantiene al menos este tiempo.
menu-kiosk-camera = Cámara directora
menu-kiosk-camera-hint = En las escenas 3D la cámara se mueve despacio hacia el origen de una anomalía, un dispositivo nuevo o el flujo con más tráfico, y descansa en la vista general cuando nada destaca. Desactivada: la cámara solo encuadra toda la escena.
menu-kiosk-quiet-from = Horas de silencio desde
menu-kiosk-quiet-until = Horas de silencio hasta
menu-kiosk-quiet-hint = Hora local. En las horas de silencio la imagen se atenúa y el sonido se silencia; una anomalía se muestra igualmente con brillo completo durante su retención.
menu-kiosk-brightness = Brillo en silencio
menu-kiosk-brightness-hint = Brillo de toda la pantalla durante las horas de silencio.
scheme-ambient = Ambient
scheme-ambient-hint = Acordes según la mezcla de tráfico y la fase, brillo según el caudal, estéreo según el origen (LAN a la izquierda, Internet a la derecha), notas escasas de eventos sueltos.
scheme-retro = Terminal retro
scheme-retro-hint = Pitidos y clics cortos para los mismos eventos reales, sin pad.
scheme-minimal = Mínimo
scheme-minimal-hint = Solo anomalías (el motivo de alarma) y dispositivos que vuelven (el carillón).
scheme-off = Apagado
scheme-off-hint = Sin sonido.
menu-devices = Dispositivos
menu-devices-hint = Los dispositivos conocidos de capturas en vivo anteriores: póngales nombre, active o desactive el aviso de regreso, márquelos como conocidos.
menu-devices-hidden = Con el nivel de privacidad { $level } no se listan dispositivos.
menu-devices-none = Aún no hay dispositivos: la captura en vivo recuerda los que ve.
menu-device-unnamed = dispositivo sin nombre
menu-device-last = visto por última vez { $time }
menu-device-randomized-short = MAC aleatoria
menu-device-not-known-short = no conocido
menu-device-no-alert-short = sin aviso de regreso
menu-device-title = Dispositivo
menu-device-name = Nombre
menu-device-noname = (ninguno – Enter para escribir)
menu-device-name-hint = Su nombre para el dispositivo; aparece en su nodo y en la tarjeta en lugar de la dirección.
menu-device-alert = Aviso de regreso
menu-device-alert-hint = El aviso naranja cuando el dispositivo vuelve tras una larga ausencia. Se aplica desde el próximo inicio en vivo.
menu-device-known = Conocido
menu-device-known-hint = Desactivado: el dispositivo se trata como nunca visto y se vuelve a avisar como nuevo. Se aplica desde el próximo inicio en vivo.
menu-device-mac = Dirección MAC
menu-device-vendor = Fabricante
menu-device-randomized = Dirección aleatoria
menu-device-names = Nombres anunciados
menu-device-first = Visto por primera vez
menu-device-last-seen = Visto por última vez
menu-device-iface = Interfaz
menu-on = activado
menu-off = desactivado
menu-yes = sí
menu-no = no
menu-about = Acerca de
menu-about-hint = Qué hace y qué no hace Bitfrost, hardware recomendado, la página del proyecto y cómo apoyarlo.
menu-about-what-title = Qué hace Bitfrost
menu-about-what = Bitfrost escucha pasivamente el tráfico de una interfaz de red (o reproduce la demo o un archivo pcap) y dibuja los paquetes, flujos y anomalías que realmente ve. Cada forma, color, sonido y número proviene de datos reales; nada se inventa por efecto.
menu-about-not = No envía nada, no bloquea nada y no cambia nada: no es un cortafuegos, ni un sistema de prevención de intrusiones, ni un escáner. El contenido cifrado sigue cifrado; Bitfrost ve tamaños, tiempos, direcciones y nombres que viajan en claro.
menu-about-limits = Límites: en una red conmutada solo ve el tráfico de este ordenador más broadcast y multicast (otros dispositivos requieren un puerto espejo). Con más eventos de los que puede dibujar toma muestras y lo indica («1:N»). Un detector avisa de lo inusual, no prueba un ataque.
menu-about-hw-title = Hardware recomendado (medido)
menu-about-hw-1050 = NVIDIA GTX 1050 Ti: 60 fps a 2560×1440 en todas las escenas.
menu-about-hw-hd520 = Intel HD Graphics 520: más de 30 fps a Full HD en la escena de lluvia.
menu-about-hw-warp = Renderizado por software (WARP, sin GPU): unos 15 fps en modo reducido.
menu-about-hw-note = El nivel de calidad sigue el tiempo de GPU medido.
menu-about-repo = Página del proyecto
menu-about-copy = Copiar la dirección Bitcoin
menu-about-donate = Apoye el proyecto (Bitcoin)
menu-note-copied = Dirección Bitcoin copiada al portapapeles.
menu-note-opened = Abriendo la página del proyecto en el navegador.
menu-copy-failed = No se puede usar el portapapeles ({ $error }); la dirección está bajo el código QR.
menu-launch-failed = No se puede iniciar: { $error }
menu-back = Atrás
menu-quit = Salir
menu-quit-hint = Cerrar Bitfrost (Q funciona en todas partes).
menu-keys = ↑ ↓ elegir · Enter aceptar · ← → cambiar · Esc atrás · Q salir
menu-keys-edit = Escriba · Enter guardar · Esc cancelar
toast-group-none = La agrupación (O) pertenece al mapa de topología (tecla 8)
legend-section-panels = Paneles, ficha, bullet time
legend-section-waterfall = La cascada
legend-section-trigram = El cubo de trigramas
legend-panel-title-title = Título del panel (arriba a la derecha)
legend-panel-title-body = Número del panel, la escena y la fuente que muestra. Debajo, la línea de estado de la escena.
legend-panel-active-title = Marco del panel activo
legend-panel-active-body = Con varios paneles, el marco brillante marca el activo: L, ?, S, 1–8, V y bullet time se refieren a él. Tab o un clic lo mueven.
legend-info-card-title = Ficha
legend-info-card-body = Haga clic en cualquier objeto: protocolo, interlocutor, nombre, volumen, edad, clase y entropía del flujo del que proviene. Un dispositivo de la red local muestra su nombre (N le pone nombre) o su fabricante; «MAC aleatoria» marca una dirección administrada localmente: los nombres, la memoria de dispositivos conocidos y los avisos de vuelta siguen a la MAC, así que un dispositivo que cambia su MAC aparece como nuevo. «posiblemente <nombre>» es solo una pista por el mismo nombre de host anunciado, nunca se fusiona. Oculto en sigilo, inventado en promo.
legend-bullet-time-title = Bullet time (espacio)
legend-bullet-time-body = Todo se detiene, la cámara del panel activo gira despacio alrededor del instante congelado. Los contadores siguen; después la escena continúa desde ahora, los eventos perdidos no se reproducen.

## Cascada (escena 2)

wf-axis-port = puerto →
wf-axis-time = ← tiempo
wf-status = últimos { $seconds } s · fila { $row } s · celda más alta { $peak }
legend-wf-row-title = Una fila = un cuarto de segundo
legend-wf-row-body = Cada fila muestra el tráfico de 0,25 s, la más nueva al fondo; las filas avanzan, se ve un minuto. Altura = bytes en la celda (logarítmica).
legend-wf-color-title = Color de una columna
legend-wf-color-body = El tipo de tráfico con más bytes en la celda, colores como en la lluvia.
legend-wf-lanes-title = Carriles de servicios conocidos
legend-wf-lanes-body = A la izquierda, carriles fijos para servicios conocidos (ssh, dns, http, https, smb…), rotulados en el eje.
legend-wf-log-title = Otros puertos
legend-wf-log-body = Todos los demás puertos a la derecha de los carriles, en escala logarítmica hasta 65535.
legend-wf-age-title = Celdas vacías
legend-wf-age-body = Solo se dibujan celdas con tráfico. Sin datos la cascada está vacía, el suelo y los ejes quietos.
legend-wf-scan-title = Cresta diagonal = escaneo de puertos
legend-wf-scan-body = Alguien prueba muchos puertos uno tras otro: una cresta cruza los puertos en diagonal.
legend-wf-beacon-title = Fila de puntos = baliza
legend-wf-beacon-body = Una conexión que llama a casa a intervalos fijos: puntos equidistantes en un carril.

## Cubo de trigramas (escena 3)

tri-status = entropía { $entropy } b/B · imprimible { $printable } % · muestras 1:{ $n } · { $filter }
tri-filter-all = todo
tri-filter-text = texto
tri-filter-encrypted = cifrado
tri-filter-compressed = comprimido
tri-filter-flow = un flujo
tri-region-text = texto ASCII
tri-region-low = bytes cero / bajos
tri-region-fog = niebla uniforme = cifrado o comprimido
tri-side-lan = LAN
tri-side-internet = Internet
tri-cap-none = sin muestras en el último segundo
tri-cap-uniform = { $p } % uniforme
tri-cap-text = { $p } % texto
tri-cap-binary = { $p } % binario
tri-cap-mixed = mezclado
tri-cap-mostly-encrypted = sobre todo cifrado
tri-cap-mostly-compressed = sobre todo comprimido
tri-cap-mostly-random = sobre todo de aspecto aleatorio
tri-cap-mostly-text = sobre todo texto
tri-cap-mostly-binary = sobre todo binario
legend-tri-point-title = Un punto = tres bytes
legend-tri-point-body = Cada tres bytes consecutivos (a, b, c) de una muestra de contenido son un punto en un cubo de 256 × 256 × 256: la posición es el valor de los bytes y nada más (las esquinas no son lugares de la red). El color indica de dónde vino el paquete. Los puntos se desvanecen en 8 s.
legend-tri-text-title = Región de texto ASCII
legend-tri-text-body = El marco interior verde es el subcubo imprimible 0x20–0x7E: el texto legible (HTTP, nombres DNS, registros) se agrupa dentro.
legend-tri-binary-title = Planos y líneas = estructuras binarias
legend-tri-binary-body = Las cabeceras y los campos fijos de protocolos binarios trazan planos y líneas en el cubo.
legend-tri-low-title = Región de bytes cero / bajos
legend-tri-low-body = El marco ámbar de la esquina contiene bytes por debajo de 0x20: relleno de ceros, caracteres de control y campos binarios pequeños. Los ceros solos son un punto en 0, 0, 0.
legend-tri-fog-title = Niebla uniforme = cifrado o comprimido
legend-tri-fog-body = Los datos cifrados y comprimidos parecen aleatorios: sus puntos llenan todo el cubo de forma uniforme (los comprimidos muestran una estructura tenue).
legend-tri-lan-title = Unicast de LAN
legend-tri-lan-body = Muestra de un paquete cuyo otro extremo es un dispositivo de la red local (dirección privada, unicast).
legend-tri-multicast-title = Multicast / broadcast
legend-tri-multicast-body = Muestra de un paquete enviado a un grupo multicast o como broadcast (mDNS, SSDP, DHCP, …).
legend-tri-internet-title = Internet
legend-tri-internet-body = Muestra de un paquete cuyo otro extremo tiene una dirección pública.
legend-tri-origin-unknown-title = Origen desconocido
legend-tri-origin-unknown-body = Aún no hay registro de flujo para la muestra: su origen no se adivina.
legend-tri-caption-title = Descripción en vivo
legend-tri-caption-body = Resume en números las muestras del último segundo según la clase de contenido de la sonda, p. ej. «88 % uniforme: sobre todo cifrado · 7 % texto»; «sobre todo» desde el 60 %, si no «mezclado».
legend-tri-split-title = Vista dividida (D)
legend-tri-split-body = Dos cubos lado a lado: la LAN (unicast y multicast) a la izquierda, Internet a la derecha, cada uno con su descripción. Las muestras de origen desconocido no están en ninguno.
legend-tri-cube-title = El cubo y sus regiones
legend-tri-cube-body = Esquina 00 = bytes 0, 0, 0; los ejes a, b, c llegan a 255. Los marcos señalan la región de texto ASCII y la de bytes cero / bajos.
legend-tri-filter-title = Filtro (V)
legend-tri-filter-body = Todo / texto / cifrado / comprimido / un flujo (el flujo de la última ficha).
legend-tri-stats-title = Estadística en vivo
legend-tri-stats-body = Entropía media de las muestras recientes (0–8 bits por byte) y la parte de puntos dentro del subcubo imprimible.
legend-tri-sampling-title = Muestras 1:N
legend-tri-sampling-body = La sonda toma los primeros 64 bytes de cada 8.º paquete de un flujo (con límite de tasa); con demasiadas muestras el cubo dibuja solo una de cada N. N es la proporción total.

## Ficha (clic)

card-title = Flujo
card-protocol = protocolo
card-peer = interlocutor
card-name = nombre
card-device = dispositivo
card-name-edit = nombre nuevo
card-provider = Proveedor
card-this-host = Este equipo
card-gateway = Puerta de enlace
card-volume = volumen
card-volume-value = { $total } (entrada { $down }, salida { $up })
card-age = edad
card-age-value = { $age } (inactivo { $idle })
card-class = clase
card-entropy = entropía
card-events = eventos
card-events-value = { $packets ->
    [one] { $packets } paquete
   *[other] { $packets } paquetes
  }, primero a las { $first }
card-rtt = RTT
card-rtt-unknown = sin medir
card-rtt-value = mín { $min } / suavizado { $srtt } ({ $n ->
    [one] { $n } muestra
   *[other] { $n } muestras
  })
card-rtt-mirror = mín { $min } / suavizado { $srtt } entre los dos hosts (puerto espejo, { $n ->
    [one] { $n } muestra
   *[other] { $n } muestras
  })
card-source = fuente
card-hidden = oculto (privacidad)
card-expired = el flujo terminó, sus estadísticas caducaron
card-disk-read = lectura de disco
card-disk-write = escritura en disco
card-hint-trigram = V en el cubo de trigramas: solo este flujo
card-hint-name = N pone nombre a este dispositivo
card-hint-name-edit = Escriba un nombre · Enter guarda · Esc cancela
card-hint-close = Esc o un clic fuera cierra la ficha
legend-sound-title = Sonido (arriba a la derecha)
legend-sound-body = El tráfico también suena como música, solo a partir de eventos reales. Ambient (predeterminado): un pad cuyo acorde sigue la mezcla de tráfico y la fase (silencio, calma, normal, intenso) y cambia solo en una barra de compás cuando estas cambian; más caudal lo hace más brillante, no más fuerte; los flujos constantes mantienen tonos suaves; los eventos sueltos (nueva conexión, respuesta DNS, archivo, broadcast) son notas escasas de la escala; estéreo según el origen – LAN a la izquierda, Internet a la derecha, multicast al centro. Una anomalía toca el motivo de alarma (las únicas notas fuera de la tonalidad), un dispositivo que vuelve, un carillón suave. Terminal retro: pitidos y clics cortos; Mínimo: solo anomalías y regresos; Apagado: nada (Ajustes, [audio] scheme). Con más eventos que notas suena cada N-ésimo («sonido 1:N»). «sonido 50 %» mientras suena, «silenciado» tras M o --mute, «sin dispositivo» sin salida de audio. + y - cambian el volumen.
gpu-low-scale = poca memoria de GPU – media resolución
gpu-low-bloom = poca memoria de GPU – media resolución, sin resplandor
gpu-low-trails = poca memoria de GPU – media resolución, sin resplandor ni estelas
hud-reduced = modo reducido: { $reason }
quality-low = Baja
quality-medium = Media
quality-high = Alta
quality-ultra = Ultra
hud-quality = calidad { $preset }
hud-quality-lowered = calidad { $preset } · reducida (fps < 30)
gpu-exhausted = memoria de GPU agotada – los paneles no se dibujan

## Planetario (escena 4)

scene-planetarium = Planetario
legend-section-planetarium = El planetario
pl-no-rtt = RTT sin medir
pl-sun = este equipo
this-host = este equipo
this-host-inferred = deducido del tráfico
mode-host = host
mode-mirror = puerto espejo
mode-why-forced = fijado con --mode
mode-why-no-address = la interfaz no tiene dirección
mode-why-quiet = sus direcciones en el { $share } % de los paquetes
mode-why-own = sus direcciones en el { $share } % de los paquetes
mode-why-learning = se decide con los primeros 30 s
mode-why-dominant = grabación: una dirección en el { $share } % de los paquetes
mode-why-no-dominant = grabación: ninguna dirección domina ({ $share } %)
mode-why-demo = demo
pl-gateway = puerta de enlace
pl-observed = red observada
pl-no-gateway = no se deduce ninguna puerta de enlace
gw-inferred = deducida
gw-forced = indicada con --gateway
gw-evidence-dests = { $n ->
    [one] { $n } dirección fuera de la subred tras su MAC
   *[other] { $n } direcciones fuera de la subred tras su MAC
}
gw-evidence-dhcp = opción router de DHCP
gw-evidence-arp = ARP
card-gateway-evidence = Pruebas
help-mode = Modo de captura: { $mode }. Opciones de inicio: --mode auto | host | mirror, --gateway, --local-net
help-kiosk = Modo quiosco: las escenas se turnan según la lista de [kiosk]; una anomalía cambia a la escena que muestra su origen. En las escenas 3D la cámara directora sigue cosas reales (la insignia dice qué). Las horas de silencio atenúan y silencian; el HUD se desplaza un poco contra el quemado. F10 / Esc abre el menú.
pl-rtt-none = RTT –
pl-status = { $planets } hosts · { $measured } con RTT · cometas 1:{ $n } · { $rate }
legend-pl-sun-title = La estrella = este equipo (puerto espejo: la puerta de enlace)
legend-pl-sun-body = Tamaño y brillo = caudal total del último segundo. Sin tráfico brilla débilmente y queda quieta. En un puerto espejo no hay «este equipo»: la estrella es la puerta de enlace deducida del tráfico, o la «red observada» si no se puede deducir ninguna.
legend-pl-planet-title = Un planeta = un host remoto
legend-pl-planet-body = Tamaño = bytes intercambiados con él en el último minuto. Color = el tipo de tráfico con más bytes.
legend-pl-orbit-title = Radio de la órbita = RTT
legend-pl-orbit-body = El tiempo de ida y vuelta más bajo medido hacia el host, logarítmico: anillos de 1, 10 y 100 ms. Los servidores cercanos orbitan cerca, el otro lado del mundo lejos. Medido de forma pasiva (handshake y ACK de TCP, DNS, ping, QUIC): Bitfrost nunca envía nada.
legend-pl-no-rtt-title = Anillo exterior discontinuo = RTT sin medir
legend-pl-no-rtt-body = Un host sin ninguna muestra de RTT espera en este anillo, nunca a una distancia supuesta.
legend-pl-motion-title = Movimiento en la órbita = datos
legend-pl-motion-body = Un planeta avanza en proporción a los bytes intercambiados (una vuelta por cada 8 MB). Un host inactivo queda quieto.
legend-pl-ice-title = Anillo helado = cifrado
legend-pl-ice-body = La mayoría de los bytes del host en el último minuto estaban cifrados (TLS, QUIC, VPN, SSH).
legend-pl-moon-title = Lunas = conexiones activas
legend-pl-moon-body = Una luna por conexión con el host con un paquete en los últimos 10 s (como máximo 12, las más activas). Una luna avanza un paso fijo por paquete: su velocidad es la tasa de paquetes.
legend-pl-comet-title = Cometas = paquetes
legend-pl-comet-body = Un paquete entre la estrella y el planeta: hacia fuera = enviado por nosotros, hacia dentro = recibido.
legend-pl-life-title = Host nuevo, host callado
legend-pl-life-body = Un host nuevo se forma a partir de un anillo de polvo. Un host callado durante un minuto se desvanece en 5 s.
legend-pl-scanner-title = Cuerpo errante = escáner
legend-pl-scanner-body = Un host que prueba muchos puertos en 5 s (o señalado como anomalía) abandona su órbita y cruza el sistema en línea recta arrastrando cometas rojos. Solo se mueve con sus intentos.
legend-pl-labels-title = Etiquetas
legend-pl-labels-body = Los planetas más activos (más en un panel mayor), además de los seleccionados, nuevos y anómalos, muestran nombre, dirección y RTT. El nombre es el del servidor (SNI), el que anunció el dispositivo (mDNS, DHCP), una respuesta DNS o el fabricante de la tarjeta de red de un dispositivo de la LAN. Ocultos en stealth, inventados en promo.
legend-pl-sampling-title = cometas 1:N
legend-pl-sampling-body = Con más paquetes de los que caben como cometas se dibuja cada N-ésimo paquete (siempre la misma regla). Con más de 200 hosts, cada N-ésimo planeta por orden de dirección.

## Detector de colisiones (escena 5)

scene-collider = Detector de colisiones
legend-section-collider = El detector de colisiones
col-layer-tracker = cámara de trazas L2/L3
col-layer-calo = calorímetro L4
col-layer-muon = cámaras de muones L7
col-status = { $rate } colisiones/s · trazas 1:{ $n } · triggers { $triggers }
legend-col-collision-title = Destello en el centro = conexión nueva
legend-col-collision-body = Cada conexión nueva es una colisión en el centro; un primer paquete mayor da un destello mayor.
legend-col-track-title = Traza = un paquete
legend-col-track-body = Los primeros 8 paquetes de una conexión, luego uno de cada 16. Color = tipo de tráfico; una traza se dibuja en 0,35 s y se apaga en 2,5 s.
legend-col-curvature-title = Curvatura = tamaño del paquete
legend-col-curvature-body = Los paquetes grandes vuelan casi rectos, los pequeños se enrollan en un bucle.
legend-col-charge-title = Lado de la curva = dirección
legend-col-charge-body = Los paquetes recibidos se curvan hacia un lado, los enviados hacia el otro, como cargas en un campo magnético.
legend-col-jet-title = Jet = una conexión
legend-col-jet-body = Las trazas de una conexión salen alrededor del mismo ángulo, derivado de la conexión (siempre el mismo para la misma conexión).
legend-col-hits-title = Puntos en la cámara de trazas = impactos en capas (L2/L3)
legend-col-hits-body = Donde una traza cruza una de las tres capas de la cámara de trazas.
legend-col-calo-title = Torres del calorímetro = bytes por puerto (L4)
legend-col-calo-body = Una torre por carril de puertos (servicios conocidos, luego escala logarítmica). Altura = bytes de los últimos segundos (decaen en segundos), color = tipo de tráfico con más bytes.
legend-col-muon-title = Anillo dorado en las cámaras de muones = protocolo conocido (L7)
legend-col-muon-body = Una conexión cuyo protocolo de aplicación se ha identificado (dns, tls, quic…) deja un impacto en su ángulo en el barril exterior, con el nombre del protocolo.
legend-col-trigger-title = TRIGGER
legend-col-trigger-body = Eventos interesantes: un nombre de servidor nuevo (SNI), un archivo nuevo, una anomalía. Una marca roja con el texto en el ángulo de la conexión durante 4 s; sus trazas se dibujan más brillantes.
legend-col-layers-title = Marco del detector
legend-col-layers-body = Estático: anillos de la cámara de trazas (L2/L3), calorímetro (L4), barril octogonal de muones (L7) y el eje del haz. Sin paquetes nada se mueve.
legend-col-sampling-title = trazas 1:N
legend-col-sampling-body = Con más paquetes de los que el detector puede dibujar, uno de cada N paquetes aptos recibe una traza (siempre la misma regla); N es la proporción total de paquetes por traza.

hud-sound-shown = sonido 1:{ $n }
demo-phase-evening = tarde, en calma
demo-phase-stream = streaming
demo-phase-calm = en calma
demo-phase-port-scan = escaneo de puertos
demo-phase-music = música
demo-phase-update = actualizaciones de firmware
demo-phase-new-device = dispositivo nuevo
demo-phase-arp-spoof = suplantación ARP
demo-phase-rogue-dhcp = DHCP falso
demo-phase-dns-tunnel = túnel DNS
demo-phase-llmnr = envenenamiento LLMNR
demo-phase-backup = copia de seguridad
demo-phase-night = noche, en calma

legend-labels-title = Etiquetas
legend-labels-body = Todas las escenas etiquetan con un mismo estilo: texto sobre un fondo redondeado oscuro y semitransparente. Una etiqueta que tuvo que alejarse de su objeto se une a él con una línea fina. Las etiquetas nunca se tapan entre sí ni tapan el HUD; sin espacio se omite la menos activa.
legend-camera-title = Encuadre de la cámara
legend-camera-body = En las escenas 3D la cámara encaja el contenido actual en el panel. Solo se desliza cuando el contenido cambia (aparece o se va un host, una rama o un pájaro) y luego se detiene; nunca se mueve sola. Arrastrar gira, la rueda acerca sobre el encuadre, R vuelve.

## Yggdrasil (escena 6)

scene-yggdrasil = Yggdrasil
legend-section-yggdrasil = Yggdrasil, el árbol DNS
yg-root = resolvedor
yg-nx = NXDOMAIN
yg-empty = respuesta vacía
yg-error = error
yg-unanswered = sin respuesta
yg-ttl = TTL { $s } s
yg-tunnel = parece un túnel DNS
yg-tunnel-client = cliente { $client }
yg-no-plain = ningún DNS sin cifrar en los últimos { $s } s
yg-encrypted-note = DNS sobre HTTPS / TLS está cifrado y no se puede mostrar
yg-encrypted = flujos DNS cifrados (DoH / DoT): { $n }
yg-status = { $names } nombres · { $rate } consultas/min · NXDOMAIN { $nx } · pulsos 1:{ $n } · hojas 1:{ $ln }
legend-yg-root-title = Raíz = el resolvedor
legend-yg-root-body = Aquí empieza cada consulta DNS, mDNS y LLMNR que ve la sonda. Su tamaño crece con las consultas de los últimos cinco minutos. Si durante un minuto no llega DNS sin cifrar, la raíz lo indica: DNS sobre HTTPS / TLS está cifrado y no se puede mostrar; se da el número de flujos DNS cifrados (DoT, DoH a resolutores conocidos).
legend-yg-branch-title = Rama = parte de un nombre
legend-yg-branch-body = Una consulta por api.github.com hace crecer raíz → com → github.com → api.github.com. No hay rama sin una consulta real detrás. Grosor = consultas por nombres de la rama en los últimos cinco minutos (logarítmico). Una rama nueva crece en un segundo.
legend-yg-leaf-title = Hoja verde = nombre respondido
legend-yg-leaf-body = El nombre recibió una respuesta con registros. Tamaño de la hoja = consultas por este nombre en los últimos cinco minutos; la hoja destella al llegar una respuesta.
legend-yg-pending-title = Brote blanco = esperando, brote gris = sin respuesta
legend-yg-pending-body = Un brote blanco es una consulta que aún espera su respuesta. Si no llega en 5 s, el brote se vuelve gris.
legend-yg-nx-title = Anillo rojo = NXDOMAIN
legend-yg-nx-body = El resolvedor dice que el nombre no existe: un error tipográfico, una sonda automática (wpad, isatap) o un nombre inventado que merece un vistazo.
legend-yg-empty-title = Anillo pálido = respuesta vacía, anillo naranja = error
legend-yg-empty-body = Pálido: el nombre existe pero no tiene registro del tipo pedido (NODATA, a menudo IPv6). Naranja: el resolvedor falló o se negó (SERVFAIL, REFUSED…).
legend-yg-ttl-title = Hoja amarilla, hoja que cae = TTL
legend-yg-ttl-body = Una respuesta vale durante su TTL. La hoja amarillea en su último quinto y cae cuando se agota. Las hojas negativas y sin respuesta caen un minuto después de su última consulta. Una rama desnuda se va con su última hoja.
legend-yg-graft-title = Arco cian discontinuo = injerto CNAME
legend-yg-graft-body = El nombre es un alias: su destino crece donde le corresponde en el árbol (a menudo una CDN) y el injerto une ambos. El alias vive lo que el registro más corto de su cadena.
legend-yg-pulse-title = Pulso de luz = una consulta
legend-yg-pulse-body = Cada consulta envía un pulso desde la raíz, rama arriba, hasta su hoja.
legend-yg-tunnel-title = Rama roja = parece un túnel DNS
legend-yg-tunnel-body = El Watcher midió que un cliente envía bajo este dominio muchos nombres distintos, largos y con aspecto codificado, o muchos datos. La rama y todos los nombres bajo ella siguen en rojo hasta 60 s después del último aviso; la etiqueta indica el dominio y el cliente. Los nombres en sí no se etiquetan. Parece un túnel, no es una prueba. Solo se juzga el DNS sin cifrar: DNS sobre HTTPS / TLS (DoH, DoT) está cifrado y no está cubierto.
legend-yg-labels-title = Etiquetas
legend-yg-labels-body = El resolvedor, los dominios de nivel superior y los nombres más consultados (más en un panel mayor), además de los seleccionados, nuevos y NXDOMAIN, con su estado o el TTL restante. Ocultas en stealth, inventadas en promo.
legend-yg-sampling-title = pulsos 1:N, hojas 1:N
legend-yg-sampling-body = Con más consultas de las que los pulsos pueden mostrar, cada N-ésima consulta recibe un pulso; con más de 2 500 hojas se dibuja cada N-ésima en orden de nombre (siempre la misma regla).

## Bandadas (escena 7)

scene-flocks = Bandadas
legend-section-flocks = Las bandadas
fl-lan = LAN
fl-nest = { $class } · { $n }
fl-predator = depredador (anomalía)
fl-pps = { $pps } paquetes/s
fl-status = { $birds } aves · { $flocks } bandadas · { $predators } depredadores · aves 1:{ $n }
legend-fl-bird-title = Ave = una conexión activa
legend-fl-bird-body = Cada conexión con un paquete en los últimos 15 s es un ave. Tamaño = bytes de la conexión (logarítmico), color = tipo de tráfico.
legend-fl-speed-title = Velocidad de vuelo = paquetes por segundo
legend-fl-speed-body = Los paquetes por segundo de la conexión en los últimos dos segundos. Una conexión sin paquetes se queda suspendida en su sitio: sin datos nada se mueve.
legend-fl-flock-title = Bandada y nido = tipo de tráfico
legend-fl-flock-body = Las conexiones del mismo tipo se reúnen alrededor de su nido. Lo rodean (sentido y distancia según la propia conexión), siguen el centro y el rumbo de la bandada y guardan distancia con sus vecinas: reglas fijas, sin azar.
legend-fl-takeoff-title = Despegue: LAN en el centro o el borde
legend-fl-takeoff-body = Una conexión abierta desde nuestro lado sube desde el anillo LAN del centro; una abierta por el otro lado llega volando desde el borde. En ambos casos vuela a su sitio junto al nido en 2,5 s, como reacción a la nueva conexión; después solo la mueven sus paquetes.
legend-fl-landing-title = Aterrizaje = la conexión terminó
legend-fl-landing-body = Tras FIN o RST, o 15 s sin paquetes, el ave baja al suelo en 2 s y desaparece.
legend-fl-predator-title = Depredador rojo = anomalía
legend-fl-predator-body = Los paquetes marcados por los detectores (un escaneo de puertos, un dispositivo nuevo) forman un depredador por host atacante. Solo se mueve hacia la bandada más cercana con sus paquetes marcados; las aves dentro de su círculo discontinuo se dispersan, tan rápido como él está activo. Se desvanece 10 s después de su último paquete marcado.
legend-fl-labels-title = Etiquetas
legend-fl-labels-body = La LAN, cada nido con su tipo y número de aves, los depredadores con la dirección del atacante y las aves más rápidas con nombre o dirección y paquetes por segundo. Ocultas en stealth, inventadas en promo.
legend-fl-sampling-title = aves 1:N
legend-fl-sampling-body = Con más de 2 000 conexiones activas, cada N-ésima conexión (en un orden fijo) es un ave.
scene-topology = Mapa de topología
legend-section-topology = El mapa de topología
topo-status = LAN { $lan } · Internet { $internet } · inactivos { $idle } · flujos { $flows } · por { $by } · hosts 1:{ $n }
topo-by-provider = proveedor (AS)
topo-by-owner = propietario
topo-by-tld = dominio de nivel superior
topo-lan = LAN
topo-internet = Internet
topo-gateway = puerta de enlace
topo-subnet = { $subnet } · { $n ->
    [one] { $n } dispositivo
   *[other] { $n } dispositivos
}
topo-subnet-behind = { $subnet } · tras la puerta de enlace · { $n ->
    [one] { $n } host
   *[other] { $n } hosts
}
topo-no-address = aún sin dirección · { $n }
topo-switch = conmutador ({ $proto })
topo-port = puerto { $port }
topo-multicast = multicast / broadcast
topo-group = { $name } · { $n }
topo-group-unknown = desconocido
topo-demo-data = datos de demo
topo-alert = origen de la anomalía
topo-new-device = dispositivo nuevo
topo-returned = de vuelta tras una ausencia
topo-last-seen = visto por última vez hace { $ago }
legend-topo-table-title = La mesa: LAN e Internet
legend-topo-table-body = Un mapa de todos los hosts que ha visto la captura, desde arriba: la red local en la mitad izquierda, Internet en la derecha, la puerta de enlace entre ambas. Nada desaparece: un host sigue en el mapa aunque se quede callado.
legend-topo-gateway-title = Puerta de enlace
legend-topo-gateway-body = El dispositivo cuya dirección MAC lleva el tráfico a Internet (el router). Es el centro de su subred; los flujos a Internet pasan por él. En un puerto espejo se deduce (la mayoría de direcciones fuera de la subred tras su MAC, la opción router de DHCP, ARP) y se marca así; otras puertas de enlace se rotulan en su sitio. --gateway la fija. Se rotula con la dirección de la puerta de enlace de la tabla de rutas y su propia MAC, nunca con la dirección de un host tras ella.
legend-topo-lan-host-title = Dispositivo de la LAN
legend-topo-lan-host-body = Un dispositivo de la red local, con el nombre que le diste (N en la tarjeta de información), su nombre anunciado por mDNS / DHCP o el fabricante de su tarjeta de red; si no, su dirección. Un clic abre su tarjeta.
legend-topo-subnet-title = Subred
legend-topo-subnet-body = Los dispositivos se agrupan por subred (IPv4 /24, IPv6 /64): la subred de la puerta de enlace en arcos a su alrededor, las demás como anillos propios, en orden de dirección. Una subred privada alcanzada a través de la puerta de enlace es un grupo propio marcado «tras la puerta de enlace»: sus hosts llegan con la MAC del router, así que se muestran por dirección.
legend-topo-switch-title = Conmutador
legend-topo-switch-body = Un marco cuadrado: un conmutador que se anunció a sí mismo (LLDP, CDP o BPDU de STP), con su nombre y puerto si los indicó. Los conmutadores nunca se deducen del tráfico.
legend-topo-net-host-title = Host de Internet
legend-topo-net-host-body = Un host remoto con dirección pública, con el nombre de servidor (TLS SNI, DNS) visto para él; si no, su dirección.
legend-topo-provider-title = Agrupado por proveedor (O)
legend-topo-provider-body = Hosts de Internet agrupados por su sistema autónomo (el proveedor u organización que anuncia la dirección) según una tabla sin conexión incluida en Bitfrost: datos IP a ASN de DB-IP.com, CC BY 4.0, instantánea 2026-12. La tecla O alterna proveedor → propietario → dominio de nivel superior.
legend-topo-demo-providers-title = Proveedores de demo (datos de demo)
legend-topo-demo-providers-body = La demo usa direcciones de documentación, que no pertenecen a ningún proveedor real. Solo con la fuente demo reciben proveedores inventados (números AS reservados para documentación) para poder mostrar la agrupación por proveedor; esos grupos y líneas de la ficha se marcan como «datos de demo». La captura en vivo y las reproducciones usan solo la instantánea real IP→ASN.
legend-topo-owner-title = Agrupado por propietario (O)
legend-topo-owner-body = Hosts de Internet por la organización que opera el nombre del servidor, según una tabla curada de sufijos (p. ej. *.googlevideo.com → Google). Solo figuran dominios que la organización opera ella misma.
legend-topo-tld-title = Agrupado por dominio de nivel superior (O)
legend-topo-tld-body = Hosts de Internet por la última parte de su nombre de servidor: .cz, .com, .eu, …
legend-topo-unknown-title = Grupo desconocido
legend-topo-unknown-body = Un círculo discontinuo: hosts sin fuente de datos para la clave actual (sin AS en la tabla, sin nombre de servidor, sin propietario listado). Un grupo nunca se adivina.
legend-topo-multicast-title = Multicast / broadcast
legend-topo-multicast-body = Las direcciones de grupo (mDNS, SSDP, DHCP, broadcast) son anillos en una fila detrás de la puerta de enlace; el tráfico hacia ellas es una línea discontinua, a diferencia de las aristas unicast continuas.
legend-topo-edge-title = Arista = un flujo
legend-topo-edge-body = Una conexión real entre dos hosts: cuanto más gruesa, más bytes por segundo (escala logarítmica); el color es su clase de tráfico. Se desvanece cuando el flujo termina (FIN / RST o 15 s sin paquetes); los hosts se quedan.
legend-topo-idle-title = Host inactivo
legend-topo-idle-body = Un host sin paquetes durante 30 s se atenúa; su etiqueta dice cuándo se vio por última vez.
legend-topo-alert-title = Origen de la anomalía
legend-topo-alert-body = Rojo con un anillo pulsante: el dispositivo que nombran las pruebas de una anomalía (el escáner, el envenenador ARP, el servidor DHCP ajeno, el cliente de un inicio de sesión sin cifrar, …), igual que el panel de anomalías.
legend-topo-new-title = Dispositivo nuevo
legend-topo-new-body = Un marco amarillo parpadeante durante 12 s: el Watcher vio un dispositivo que no conocía.
legend-topo-returned-title = De vuelta tras una ausencia
legend-topo-returned-body = Un anillo naranja: un dispositivo conocido volvió tras una larga ausencia (el aviso de regreso).
legend-topo-layout-title = Disposición fija
legend-topo-layout-body = Los lugares siguen reglas fijas (orden de direcciones en los anillos, grupos situados por el hash de su clave); cuando se añaden hosts, los demás se deslizan a su nuevo lugar. Nada se mueve al azar.
legend-topo-labels-title = Etiquetas
legend-topo-labels-body = Primero los orígenes de anomalías, los dispositivos nuevos, el host seleccionado, la puerta de enlace, las subredes, los conmutadores y los grupos más grandes; después los hosts más activos y los que se callaron hace menos.
legend-topo-sampling-title = Muestreo 1:N
legend-topo-sampling-body = Con más de 4 096 hosts se dibuja uno de cada N (en orden fijo); con más de 4 000 flujos, uno de cada N flujos.

## Watcher: anomaly detectors (SPEC 2.7), their rules and evidence

w-arp-spoof = suplantación ARP
w-rogue-dhcp = DHCP no autorizado
w-rogue-ra = anuncio de router no autorizado
w-llmnr-poison = envenenamiento de nombres
w-mac-flood = inundación de MAC
w-syn-flood = inundación SYN
w-rst-storm = tormenta de RST
w-foreign-dns = DNS ajeno
w-looks-like-dns-tunnel = parece un túnel DNS
w-password-unencrypted = contraseña enviada sin cifrar
w-gateway-is-now = puerta de enlace ahora en
w-is-now = ahora en
w-answers = responde por
w-arp-reply = respuesta a una consulta
w-arp-unsolicited-reply = respuesta no solicitada
w-arp-gratuitous = anuncio gratuito
w-arp-request = consulta
w-back-after = volvió tras
w-randomized-mac = MAC aleatoria
w-possibly = posiblemente
watch-det-port-scan = Escaneo de puertos
watch-det-new-device = Dispositivo nuevo
watch-det-arp-spoof = Suplantación ARP
watch-det-rogue-dhcp = Servidor DHCP no autorizado
watch-det-rogue-ra = Anuncio de router IPv6 no autorizado
watch-det-llmnr-poison = Envenenamiento LLMNR / NetBIOS / mDNS
watch-det-mac-flood = Inundación de MAC
watch-det-syn-flood = Inundación SYN
watch-det-rst-storm = Tormenta de RST
watch-det-foreign-dns = Resolvedor DNS ajeno
watch-det-dns-tunnel = Sospecha de túnel DNS
watch-det-cleartext-login = Inicio de sesión sin cifrar
watch-det-return = Dispositivo de vuelta
watch-sev-info = información
watch-sev-warn = advertencia
watch-sev-alert = alerta
watch-sev-notice = aviso
watch-rule-port-scan = Una dirección envió intentos de conexión (SYN sin más) a muchos puertos distintos de un objetivo en pocos segundos.
watch-rule-new-device = Una tarjeta de red que Bitfrost no vio mientras aprendía la red (y que no está en la lista de dispositivos conocidos) envió al menos dos tramas.
watch-rule-arp-gateway = Un dispositivo reclama la dirección IP de la puerta de enlace con su propia MAC mientras la puerta de enlace real sigue activa. Los dispositivos que le creen envían su tráfico de internet a través de él (intermediario).
watch-rule-arp-conflict = Dos tarjetas de red reclaman la misma dirección IP mientras el propietario original sigue activo (un conflicto de direcciones o suplantación ARP).
watch-rule-dhcp-rogue-server = Un servidor DHCP que ni está configurado ni es el conocido ofrece direcciones. Los dispositivos que aceptan su oferta reciben su puerta de enlace y su servidor DNS.
watch-rule-dhcp-options-changed = El servidor DHCP conocido entrega de repente otra puerta de enlace u otro servidor DNS que antes.
watch-rule-ra-rogue-router = Un dispositivo desconocido se anuncia como router IPv6. Los dispositivos pueden enviar su tráfico IPv6 a través de él.
watch-rule-ra-spoofed = Alguien envía anuncios de router con la dirección del router conocido desde otra MAC (con vida útil 0 esto elimina el router real).
watch-rule-ra-lifetime-zero = Un dispositivo desconocido envía un anuncio de router con vida útil 0 que aun así lleva un prefijo o servidores DNS: configura dispositivos sin ser su router.
watch-rule-ra-prefix-changed = El router IPv6 conocido anuncia otro prefijo que antes.
watch-rule-ra-rdnss-changed = El router IPv6 conocido anuncia otro servidor DNS que antes.
watch-rule-name-owned-by-other = Un equipo responde a una consulta de nombre (LLMNR, NetBIOS o mDNS) con su propia dirección para un nombre que anunció otro equipo.
watch-rule-name-not-own = Un equipo responde a una consulta LLMNR o NetBIOS por un nombre que no es suyo con su propia dirección (las herramientas de envenenamiento responden a todo).
watch-rule-names-many = Un equipo responde en un minuto a consultas LLMNR o NetBIOS por varios nombres distintos con su propia dirección.
watch-rule-mac-flood = En un segundo aparecieron muchas más tarjetas de red nuevas de lo habitual; esto puede desbordar la tabla de direcciones de un switch, que entonces envía el tráfico a todos los puertos.
watch-rule-syn-flood = Un objetivo recibe por segundo muchos más intentos de conexión que nunca se completan (SYN semiabiertos) de lo habitual.
watch-rule-rst-storm = Un objetivo recibe por segundo muchos más reinicios de conexión (RST) de lo habitual.
watch-rule-foreign-dns = Un dispositivo envía consultas DNS a un resolvedor que no está configurado ni anunciado en la red (un resolvedor fijo, o DNS que evita el filtro de la red).
watch-rule-dns-tunnel = Parece un túnel DNS: en dos minutos un cliente preguntó bajo un mismo dominio de al menos tres de cuatro formas sospechosas: muchos nombres distintos, nombres largos con aspecto codificado, sobre todo consultas TXT / NULL / CNAME, muchos datos transportados. Un solo indicio no basta. Solo se ve el DNS sin cifrar, no DoH ni DoT.
watch-rule-cleartext-login = Se envió un inicio de sesión sin cifrar (FTP, POP3, IMAP, SMTP, Telnet o HTTP Basic): cualquiera en el camino puede leer la contraseña. Bitfrost solo anota que se envió una contraseña; no guarda ni la contraseña ni el nombre de usuario.
watch-rule-device-returned = Un dispositivo conocido volvió a enviar una trama tras estar en silencio más tiempo del configurado (watch.return.absent_after, 2 horas por defecto). Una MAC conocida que reaparece tras una ausencia puede ser un dispositivo que vuelve desde fuera de la red o una MAC clonada.
watch-field-mac = MAC
watch-field-ip = dirección IP
watch-field-peak-rate = tasa máxima
watch-field-baseline = tasa habitual
watch-field-sample-mac = MAC de ejemplo
watch-field-claimed-ip = dirección reclamada
watch-field-claiming-mac = reclamada por
watch-field-owner-mac = propietario real
watch-field-victim-mac = enviado a
watch-field-arp-message = mensaje ARP
watch-field-server = servidor
watch-field-server-mac = MAC del servidor
watch-field-router-option = puerta de enlace ofrecida
watch-field-dns-option = DNS ofrecido
watch-field-learned-router = puerta de enlace conocida
watch-field-learned-dns = DNS conocido
watch-field-trusted-server = servidor conocido
watch-field-offered-ip = dirección ofrecida
watch-field-client-mac = cliente
watch-field-router = router
watch-field-router-mac = MAC del router
watch-field-router-lifetime = vida útil del router (s)
watch-field-prefix = prefijo
watch-field-prefix-length = longitud del prefijo
watch-field-rdnss = servidor DNS (RDNSS)
watch-field-trusted-mac = MAC del router conocido
watch-field-responder = responde
watch-field-responder-mac = MAC de quien responde
watch-field-protocol = protocolo
watch-field-asked-by = preguntó
watch-field-name-owner = el nombre es de
watch-field-own-name = su propio nombre
watch-field-name = nombre
watch-field-target = objetivo
watch-field-port = puerto
watch-field-sources = orígenes (aprox.)
watch-field-device = dispositivo
watch-field-device-mac = MAC del dispositivo
watch-field-resolver = resolvedor
watch-field-expected-resolver = resolvedor esperado
watch-field-scanner = escáner
watch-field-scanner-mac = MAC del escáner
watch-field-ports = puertos
watch-field-window-s = ventana (s)
watch-field-client = cliente
watch-field-domain = dominio
watch-field-unique-names = nombres distintos
watch-field-bytes = bytes transportados
watch-field-encoded-names = nombres con aspecto codificado
watch-field-data-questions = consultas TXT / NULL / CNAME
watch-field-away = ausente
card-title-anomaly = Anomalía
card-anomaly = anomalía
card-detector = detector
card-severity = gravedad
card-rule = regla
card-seen = visto
card-seen-value = primero { $first }, último { $last } (dura { $span })
card-anomaly-packets = paquetes
card-anomaly-packets-value = { $packets ->
    [one] { $packets } paquete
   *[other] { $packets } paquetes
  }, { $times ->
    [one] una vez
   *[other] { $times } veces
  }
