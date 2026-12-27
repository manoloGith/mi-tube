#!/bin/bash
# Comprueba que Android y Chrome entregan los enlaces de YouTube a Butaca.
ADB=$(command -v adb)
adb() { timeout 60 "$ADB" "$@"; }
foto() {
  adb exec-out screencap -p > /tmp/foto.png
  convert /tmp/foto.png -resize 340x340 -quality 55 "/tmp/$1.jpg"
  echo "FOTO $1 $(base64 -w0 "/tmp/$1.jpg") FIN"
}
delante() { adb shell dumpsys activity activities | grep -m1 -E "topResumedActivity|mResumedActivity"; }
timeout 200 "$ADB" install -r android/app/build/outputs/apk/release/app-release.apk
echo "VER navegador $(adb shell dumpsys package com.android.chrome | grep -m1 versionName)"
echo "VER youtube $(adb shell pm list packages | grep -i youtube | tr '\n' ' ')"
adb shell pm set-app-links-allowed --user 0 --package app.butaca true
adb shell pm set-app-links-user-selection --user 0 --package app.butaca true all
adb shell pm get-app-links --user 0 app.butaca | sed 's/^/VER /'
for u in "https://www.youtube.com/watch?v=aqz-KE-bpKQ" "https://youtu.be/aqz-KE-bpKQ" "https://m.youtube.com/watch?v=aqz-KE-bpKQ"; do
  echo "VER resuelve $u"
  adb shell cmd package query-activities --brief -a android.intent.action.VIEW -c android.intent.category.BROWSABLE -d "'$u'" | sed 's/^/VER   /'
done
mkdir -p /tmp/web
enlace() { echo "<meta name=viewport content='width=device-width'><a href='$1' style='display:block;height:100vh;font-size:40px;background:#cde'>$2</a>" > "/tmp/web/$2.html"; }
enlace "https://www.youtube.com/watch?v=aqz-KE-bpKQ" normal
enlace "https://youtu.be/aqz-KE-bpKQ" corto
enlace "https://m.youtube.com/watch?v=aqz-KE-bpKQ" movil
python3 -m http.server 8099 --directory /tmp/web < /dev/null > /dev/null 2>&1 &
SERVIDOR=$!
trap "kill $SERVIDOR" EXIT
adb shell pm grant com.android.chrome android.permission.POST_NOTIFICATIONS
adb shell "echo 'chrome --disable-fre --no-default-browser-check --no-first-run' > /data/local/tmp/chrome-command-line"
adb shell am set-debug-app --persistent com.android.chrome
tocar() {
  adb shell am force-stop app.butaca; adb shell am force-stop com.google.android.youtube
  adb shell am start -n com.android.chrome/com.google.android.apps.chrome.Main -a android.intent.action.VIEW -d "http://10.0.2.2:8099/$1.html"
  sleep 12; foto "chrome-$1-$2"
  adb shell input tap 150 300; sleep 8
  echo "VER $2, tras tocar $1: $(delante)"; foto "tras-$1-$2"
}
android() {
  adb shell am force-stop app.butaca; adb shell am force-stop com.google.android.youtube; adb shell input keyevent KEYCODE_HOME
  adb shell am start -a android.intent.action.VIEW -c android.intent.category.BROWSABLE -d "'https://www.youtube.com/watch?v=aqz-KE-bpKQ'"
  sleep 6; echo "VER $1, enlace suelto: $(delante)"
}
android con-oficial
tocar normal con-oficial
adb shell pm set-app-links-allowed --user 0 --package com.google.android.youtube false
android oficial-sin-enlaces
tocar normal oficial-sin-enlaces
adb shell pm disable-user --user 0 com.google.android.youtube
android sin-oficial
for p in normal corto movil; do tocar $p sin-oficial; done
