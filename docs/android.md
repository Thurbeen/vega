# VEGA on Android

A small app that asks for the address of a running VEGA, remembers it and opens it.
It is one screen around the web view of the phone: every card, plan and worker is the
page that `vega serve` serves on your computer.

```text
phone: the app ──▶ https://vega.example.net:8445, your proxy ──▶ VEGA on your computer
```

Give VEGA that address first: [On another device](agent.md#on-another-device).
Android 11 or newer is needed.

- **The address** is typed or pasted once. `https://` is added when you leave it out, and
  another scheme is refused. Only the place is kept, never a path or a password in it. It
  stays on the phone, outside Android's backup. Back shows it again: `Open` loads the page
  anew, `Back to VEGA` returns to it as it was.
- **When nothing shows**, the app says which it is: the computer cannot be reached, it
  answers but VEGA does not run, the address refuses or leads elsewhere, or the certificate
  is not valid. A page of something else that answers as VEGA would is shown as it is.
- **A certificate** that is not valid has no way on. One from an authority that you added to
  the phone yourself counts as not valid too, as Android has it for apps.
- **Links** to another place open in the browser of the phone.
- **Files** go to a message with the paperclip. Android asks where from: its files, its
  pictures (Android 13 or newer) or its camera. VEGA gets what you choose and sees nothing
  else. The app keeps a photo you take there until it starts again.
- **It may use the network**, and nothing else of the phone. The camera is Android's own camera
  app, so VEGA needs no permission for it. The scripts of the page get no way into the app.
- **The versions**: the screen with the address, and the ones that wait or name a trouble,
  say `App 0.67.0` at their foot. In VEGA, the foot of the workers (the button in the
  corner) says which VEGA runs and which app shows it. The app puts its version after a
  `#` in the address of the page, which stays on the phone: neither your computer nor a
  page of a worker gets it.

There is no login yet: whoever reaches the address can steer your agents, with this app or
with any browser.

## Install

1. On the computer, [give VEGA an address](agent.md#on-another-device) that your phone reaches.
2. On the phone, open the [releases](https://github.com/Thurbeen/vega/releases) and
   download `VEGA.apk` from the newest one named VEGA. No account is needed.
3. Open the file. Android asks once whether your browser may install apps: allow it.
4. Open VEGA and type the address.

To update, install the newer `VEGA.apk` over it: the address stays. The app does not look
for updates by itself.

Google checks app makers in some countries, and extends this to more from 2027 on. VEGA is not
registered there, since that needs an account. Where the check applies, set up Android's
[advanced flow](https://developer.android.com/developer-verification/guides/faq) once: turn
on developer mode, confirm, restart the phone, and wait one day before you can install.
Android then allows such apps for 7 days or indefinitely; updates need it too. Without the
wait, install from a computer with `adb install VEGA.apk`.

Each release is signed with VEGA's own key. The SHA-256 of its certificate is in
`android/certificate.sha256`, and `apksigner verify --print-certs VEGA.apk` shows the one of
a file. Android refuses an update that another key signed.

## What is inside

The app is MIT, as VEGA. It has no library: neither Google Play services nor AndroidX. The
icon is `brand/icon.svg`. Gradle and the Android Gradle plugin, both Apache-2.0, build it
and are not part of it.

## Build and test

With JDK 17 or newer and an Android SDK in `ANDROID_HOME`:

```sh
cd android
./gradlew lintRelease assembleDebug assembleRelease
python3 -m unittest discover -s tests -p test_apk.py -v
python3 -m unittest discover -s tests -p test_app.py -v
```

`test_app.py` drives the app on the phone or emulator that `adb` finds, against a fake VEGA
on this computer. It clears the app's own data there. Only the debug build opens
`http://localhost`, for these tests. CI does the same on emulators with
Android 14 and 17. The app targets Android 16: from 17 on, Android asks for one more
permission before an app may reach an address in the home network.
