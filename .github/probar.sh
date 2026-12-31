#!/bin/bash
# Abre la app en el emulador y deja en el registro las capturas, en base64, y los fallos.
# No se usa "am start -W": espera para siempre a las pantallas que se cierran solas.
ADB=$(command -v adb)
adb() { timeout 60 "$ADB" "$@"; }
foto() {
  adb exec-out screencap -p > /tmp/foto.png
  convert /tmp/foto.png -resize 340x340 -quality 55 "/tmp/$1.jpg"
  echo "FOTO $1 $(base64 -w0 "/tmp/$1.jpg") FIN"
}
abrir() { adb shell am start -a android.intent.action.VIEW -d "'$1'" app.butaca; }
timeout 200 "$ADB" install -r android/app/build/outputs/apk/release/app-release.apk
adb logcat -c
adb shell am start -n app.butaca/android.app.NativeActivity
sleep 12; foto inicio
abrir "https://www.youtube.com/@NASA"
sleep 15; foto canal
abrir "https://youtu.be/aqz-KE-bpKQ?t=30"
sleep 25; foto video
adb shell input swipe 150 560 150 260 400; sleep 3; foto video-abajo
adb shell settings put system accelerometer_rotation 0
adb shell settings put system user_rotation 1; sleep 5; foto video-apaisado
adb shell settings put system user_rotation 0; sleep 2
# Al volver del reproductor, que oculta las barras, la cabecera no debe quedar debajo de ellas.
adb shell input keyevent KEYCODE_BACK; sleep 3; foto vuelta
abrir "https://youtu.be/aqz-KE-bpKQ"; sleep 12
adb shell settings put system user_rotation 1; sleep 4
adb shell input keyevent KEYCODE_BACK; sleep 2; foto vuelta-apaisada
adb shell settings put system user_rotation 0; sleep 4; foto vuelta-derecha
adb shell wm size 1920x1080; adb shell wm density 160; sleep 6; foto escritorio
abrir "https://youtu.be/aqz-KE-bpKQ"; sleep 20; foto video-escritorio
echo "PROCESO $(adb shell pidof app.butaca)"
adb logcat -d -v brief | grep -iE "butaca|AndroidRuntime|DEBUG   |RustStdoutStderr|ExoPlayer|libc    " | cut -c1-260 | tail -90
adb shell pidof app.butaca > /dev/null
