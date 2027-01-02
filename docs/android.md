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
- **It may use the network** and, if you allow it, [show a notice](#a-notice-when-a-card-waits).
  It may use nothing else of the phone. The camera is Android's own camera
  app, so VEGA needs no permission for it. The scripts of the page get no way into the app.
- **The versions**: the screen with the address, and the ones that wait or name a trouble,
  say `App 0.67.0` at their foot. In VEGA, the foot of the settings (the button with the
  two sliders) says which VEGA runs and which app shows it. The app puts its version after a
  `#` in the address of the page, which stays on the phone: neither your computer nor a
  page of a worker gets it.

There is no login yet: whoever reaches the address can steer your agents, with this app or
with any browser.

## A notice when a card waits

While the app is closed, one notice tells you that a card waits for you. A tap opens VEGA,
whose deck shows the card.

```text
a card waits ──▶ is VEGA in use on any screen? ──no──▶ the phone shows the notice
                              └─yes─▶ held back until 2 minutes after ──▶ it still waits: the notice
the card is answered, anywhere, or its worker closes it ──▶ the notice goes, or counts one less
```

- **Android asks once**, after the app has opened a VEGA for the first time (Android 13 or
  newer; before that, notices are on). After a no, nothing runs while the app is closed.
  Android's settings of the app turn notices on and off. Once they are on again, open VEGA.
- **On the locked screen** it says only `1 card waits for you` or `3 cards wait for you`,
  whatever the phone shows there of other apps, and the same while a screen saver runs. Unlocked, it says who asks and the question.
- **It sounds once for each card** that comes while the app is closed. All cards share one notice.
  There is none while the app is in front; a card that came then is shown without a sound when
  you leave the app. Do Not Disturb of the phone applies as to any app. So do Android's own
  limits: cards that come within a second of each other sound once, and a newer Android makes
  sounds that follow soon after another quieter or silent. Its settings call that
  `Notification cooldown`.
- **A card that you put aside** with Not now still waits, so it still counts.
- **The card about finished workers** whose work is saved nowhere else gives no notice: nobody
  waits for it. You find it in VEGA.
- **One connection stays open** to your VEGA, and to nothing else: no service of another company is
  in between. Android shows a silent line for it, `Tells you when a card waits`; you may
  swipe it away. To keep it away, turn `Connection to VEGA` off in Android's notification
  settings of the app and leave `Cards that wait for you` on: cards are still told. The
  connection starts again after an update of the app, and after a restart of the phone once
  you have unlocked it.
- **When the connection breaks**, the app tries again after longer and longer pauses, 5 minutes
  at most, and at once when the network returns. A connection that has died without a word is
  noticed after 9 minutes of silence. A sleeping phone may look later than that.
- **Some phones stop apps** that run while closed, whatever Android says. The silent line is then
  gone, and no notice comes until you open VEGA again.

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
cd tests && python3 -m unittest -v test_app test_notice
```

`test_app.py` and `test_notice.py` drive the app on the phone or emulator that `adb` finds,
against a fake VEGA on this computer. They clear the app's own data there; `test_notice.py` also
locks and restarts it, turns its network off and on, and needs an emulator with root. Only the debug
build opens `http://localhost`, and this computer as an emulator sees it, for these tests. CI does the same on emulators with
Android 14 and 17. The app targets Android 16: from 17 on, Android asks for one more
permission before an app may reach an address in the home network.
