#!/bin/bash
# Abre la app en el emulador y deja en el registro las capturas, en base64, y los fallos.
foto() {
  adb exec-out screencap -p > /tmp/foto.png
  convert /tmp/foto.png -resize 300x -quality 60 "/tmp/$1.jpg"
  echo "FOTO $1 $(base64 -w0 "/tmp/$1.jpg") FIN"
}
adb install -r android/app/build/outputs/apk/release/app-release.apk
adb logcat -c
adb shell am start -W -n app.butaca/android.app.NativeActivity
sleep 12; foto inicio
adb shell am start -W -a android.intent.action.VIEW -d '"https://www.youtube.com/@NASA"' app.butaca
sleep 15; foto canal
adb shell am start -W -a android.intent.action.VIEW -d '"https://youtu.be/aqz-KE-bpKQ?t=30"' app.butaca
sleep 25; foto video
adb shell dumpsys media_session | grep -A12 butaca | head -30
adb shell input keyevent KEYCODE_ESCAPE; sleep 3
adb shell wm size 1920x1080; adb shell wm density 160; sleep 6; foto escritorio
echo "PROCESO $(adb shell pidof app.butaca)"
adb logcat -d -v brief | grep -iE "butaca|AndroidRuntime|DEBUG   |RustStdoutStderr|ExoPlayer|libc    " | tail -70
adb shell pidof app.butaca > /dev/null
