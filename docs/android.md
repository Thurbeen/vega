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
  stays on the phone, outside Android's backup. Back shows it again, to change it.
- **When nothing shows**, the app says which it is: the computer cannot be reached, it
  answers but VEGA does not run, what answers is not VEGA, or the certificate is not valid.
  A certificate that is not valid has no way on.
- **Links** to another place open in the browser of the phone.
- **It may use the network**, and nothing else of the phone. The scripts of the page get no
  way into the app.

There is no login yet: whoever reaches the address can steer your agents, with this app or
with any browser.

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
`http://localhost`, for these tests. CI does the same on an emulator with Android 14.
