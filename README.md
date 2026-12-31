# Butaca

Cliente personal de YouTube para Android, escrito en Rust y Slint. Muestra tu portada, tus suscripciones, el historial y tus listas; reproduce sin anuncios y envía los vídeos a la tele.

No tiene relación con YouTube ni con Google. Ver vídeos sin anuncios fuera de su app va contra las condiciones de YouTube.

## Instalar

1. En [Releases](https://github.com/manoloGith/mi-tube/releases), descarga el archivo `.apk` de la versión más reciente.
2. Ábrelo en el móvil y permite instalar apps desde el navegador si Android lo pide.

Cada cambio deja también un APK de prueba en **Actions › Compilar APK › Artifacts** (hay que tener la sesión de GitHub iniciada).

Hace falta Android 8 o posterior y un procesador de 64 bits.

## Usar

- **Cuenta:** en *Cuenta › Conectar mi cuenta* aparece un código para escribir en la página de Google. La contraseña nunca pasa por la app. El permiso figura como «YouTube en la tele» y se puede retirar desde la app o en [myaccount.google.com/connections](https://myaccount.google.com/connections).
- **Enlaces:** en *Cuenta › Abrir el ajuste de Android*, activa «Abrir enlaces admitidos» y añade las direcciones de la lista. También se puede compartir un enlace con Butaca desde cualquier app.
- **Tele:** toca el icono de la tele y elige una. No hay que instalar nada en ella.
- **Teclado** (DeX o tableta): `/` busca, `F5` actualiza y `Esc` vuelve. En el reproductor: espacio pausa, las flechas mueven 10 segundos, `0`–`9` saltan a esa parte, `F` pantalla completa, `C` subtítulos, `M` silencio, `N` y `P` siguiente y anterior.

### Funciones

- **Inicio:** tu portada, música, juegos, noticias, deportes y directos.
- **Cada vídeo** (tres puntos o botón derecho): ver más tarde, guardar en una lista, ir al canal, ver en la tele, compartir y «No me interesa».
- **Canales:** vídeos, directos, Shorts y listas, y suscribirse.
- **Reproductor:** subtítulos (también automáticos y traducidos), calidad, velocidad, idioma del audio, solo audio, capítulos, miniaturas al buscar, repetir, temporizador, encaje de la imagen, estadísticas, ventana flotante y segundo plano.
- **Bajo el vídeo:** Me gusta y No me gusta, recomendaciones, comentarios con respuestas y chat en directo. Mantener pulsada una recomendación la añade a la cola.
- **Gestos:** doble toque para mover 10 segundos, mantener pulsado para ir al doble de velocidad, pellizcar para llenar la pantalla y, a pantalla completa, deslizar a la izquierda para el brillo y a la derecha para el volumen.
- **SponsorBlock:** eliges qué partes se saltan.

### En la tele

| Tele | Cómo se envía | Se puede mover el vídeo |
| --- | --- | --- |
| Android TV, Google TV, Chromecast | Google Cast | Sí |
| Samsung, LG, Sony, Philips… | DLNA | Sí, volviendo a cargar desde ese punto |

YouTube entrega la imagen y el sonido por separado, y las teles los esperan juntos. El móvil los une sin recodificar, hasta 1080p, y se los pasa a la tele. Por eso debe seguir en la misma wifi, aunque la pantalla esté apagada. Con Google Cast se prueba antes a que la tele lea directamente de YouTube; si lo consigue, la app avisa de que el móvil puede apagarse.

## Si algo deja de funcionar

YouTube cambia a menudo. Según lo que falle:

| Falla | Qué actualizar |
| --- | --- |
| Portada, listas, búsqueda o cuenta | El crate [`crates/youtube`](crates/youtube). Empieza por `src/constantes.rs` |
| La reproducción | La versión del extractor en [`android/gradle.properties`](android/gradle.properties). Para probar la última sin tocar nada: *Actions › Compilar APK › Run workflow*, con la casilla marcada |
| El envío a la tele | El crate [`crates/tele`](crates/tele) |

## Cómo está hecho

- `crates/youtube`: cuenta y contenidos, con la misma interfaz que usa la app de YouTube para teles.
- `crates/tele`: busca teles, une imagen y sonido, y las controla.
- `crates/app`: interfaz en Slint y unión de todo.
- `android`: reproductor (Media3) y extracción de vídeos (NewPipeExtractor), en Java.

El vídeo se descarga siempre sin la cuenta. Con ella se leen tus listas, se guardan tus acciones y se anota lo que ves en tu historial, salvo en modo incógnito. Además se consulta [SponsorBlock](https://sponsor.ajay.app), que no recibe qué vídeo es, y [Return YouTube Dislike](https://returnyoutubedislike.com), que sí lo recibe, para estimar los «No me gusta».

```sh
cargo test                                            # pruebas
cargo run -p butaca --example capturas -- capturas    # imágenes de cada pantalla con datos inventados
```

## Firma

Para que Android acepte las actualizaciones, todos los APK deben llevar la misma firma. De forma predeterminada se guarda en la caché de GitHub, que se borra tras siete días sin compilar. Si se pierde, hay que desinstalar la app antes de instalar el nuevo APK. Para que sea permanente, guarda un almacén de claves con el alias `butaca` en los secretos `KEYSTORE_BASE64` y `KEYSTORE_PASSWORD`.

## Agradecimientos y licencia

[SmartTube](https://github.com/yuliskov/SmartTube), [NewPipe](https://github.com/TeamNewPipe/NewPipe) y [SponsorBlock](https://sponsor.ajay.app). Licencia [GPL-3.0 o posterior](LICENSE).
