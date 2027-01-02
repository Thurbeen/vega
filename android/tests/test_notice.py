import re
import time
import unittest

from test_app import APK, APP, NOTIFY, FakeVega, Phone, adb, answer_the_dialog, picture, the_page_alone, until

HOME, BACK, SLEEP, WAKE = "3", "4", "223", "224"
FERRY = ("ferry.1", "ferry", "Which berth for the ferry?")
TUG = ("tug.1", "tug", "Merge the new tide table?")
CRANE = ("crane.1", "crane", "Trust harbour?")
HOST_SEEN_FROM_THE_EMULATOR = "10.0.2.2"
AFTER_A_RESTART = 240
WHILE_ANDROID_MUTES_A_SECOND_SOUND = 3
WHILE_ANDROID_MAY_HOLD_A_LINE_BACK = 12
QUIETER_AFTER_A_SOUND = "notification_cooldown_enabled"


def key(code):
    adb("shell", "input", "keyevent", code)


def told_by_the_app(which):
    told = adb("shell", "dumpsys", "notification", "--noredact")
    for record in told.split("NotificationRecord(")[1:]:
        if re.match(rf"\S+ pkg={re.escape(APP)} user=\S+ id={which} ", record):
            found = (re.search(rf"android\.{name}=\S+ \((.*)\)", record) for name in ("title", "text", "subText"))
            return tuple(words.group(1) if words else "" for words in found)
    return None


def notice():
    return told_by_the_app(2)


def line_about_the_connection():
    return told_by_the_app(1)


def switch_off_the_line_about_the_connection():
    adb(
        "shell", "am", "start", "-a", "android.settings.CHANNEL_NOTIFICATION_SETTINGS",
        "--es", "android.provider.extra.APP_PACKAGE", APP,
        "--es", "android.provider.extra.CHANNEL_ID", "watching",
    )
    tap(until(lambda: next((n for n in nodes() if n.get("checkable") == "true"), None), "the switch of the channel"))


def alerts():
    return adb("logcat", "-b", "events", "-d", "-s", "notification_alert")


def sounds():
    told = alerts()
    beeps = re.findall(rf"notification_alert\S*\s*: \[0\|{re.escape(APP)}\|2\|[^,]*,\d,(\d)", told)
    return beeps.count("1")


def shows(words):
    try:
        until(lambda: notice() == words, f"the notice {words}")
    except AssertionError as never:
        keyguard = re.findall(r".*(?:showing|Showing|Occluded)=.*", adb("shell", "dumpsys", "window", "policy"))
        raise AssertionError(f"{never}\nthe notice is {notice()}\n" + "\n".join(keyguard)) from None


def has_sounded(times, why):
    try:
        until(lambda: sounds() == times, why)
    except AssertionError as never:
        audio = re.findall(r".*(?:STREAM_NOTIFICATION|Ringer mode|ringer mode).*(?:\n.*){0,6}", adb("shell", "dumpsys", "audio"))
        raise AssertionError(f"{never}\nalerts: {alerts()}\n" + "\n".join(audio[:4])) from None


def is_gone():
    until(lambda: notice() is None, "no notice")


def watches():
    return f"{APP}/.Watch" in adb("shell", "dumpsys", "activity", "services", APP)


def is_behind():
    activities = adb("shell", "dumpsys", "activity", "activities")
    state = re.search(rf"Hist +#\d+: ActivityRecord{{\S+ \S+ {re.escape(APP)}/.*?\bstate=(\w+)", activities, re.DOTALL)
    return state is not None and state.group(1) == "STOPPED"


def deep_sleep():
    return adb("shell", "dumpsys", "deviceidle", "get", "deep").strip()


def this_start_of_the_phone():
    return adb("shell", "su", "0", "cat", "/proc/sys/kernel/random/boot_id", check=False).strip()


def what_the_phone_keeps_of_the_app():
    package = adb("shell", "dumpsys", "package", APP)
    return "\n".join(re.findall(rf".*(?:stopped=|{re.escape(NOTIFY)}: granted=).*", package))


class Watched(Phone):
    def setUp(self):
        super().setUp()
        self.addCleanup(adb, "shell", "settings", "delete", "system", QUIETER_AFTER_A_SOUND)
        adb("shell", "settings", "put", "system", QUIETER_AFTER_A_SOUND, "0")
        adb("logcat", "-b", "events", "-c")

    def watch(self, address=None):
        adb("shell", "pm", "grant", APP, NOTIFY)
        self.start_with(address or self.vega.address)
        until(self.vega.shown, "the page")
        until(lambda: self.vega.lines == 1, "the connection")

    def watch_from_behind(self, address=None):
        self.watch(address)
        key(HOME)
        until(is_behind, "the app behind the home screen")


class Notices(Watched):
    def test_the_phone_asks_once_and_a_no_leaves_nothing_running(self):
        self.start()
        self.type(self.vega.address)
        until(self.vega.shown, "the page")
        answer_the_dialog("permission_deny_button")
        until(the_page_alone, "the page after a no")
        key(HOME)
        adb("shell", "am", "force-stop", APP)
        self.start()
        until(the_page_alone, "the page without a second question")
        self.assertFalse(watches())
        self.assertEqual(self.vega.calls(), 0)

    def test_after_a_yes_a_card_is_told_while_the_app_is_closed(self):
        self.start()
        self.type(self.vega.address)
        until(self.vega.shown, "the page")
        answer_the_dialog("permission_allow_button")
        until(lambda: self.vega.lines == 1, "the connection")
        key(HOME)
        self.vega.tell(FERRY)
        shows(("ferry asks", "Which berth for the ferry?", ""))

    def test_one_notice_holds_all_cards_and_sounds_for_a_new_one_alone(self):
        self.watch_from_behind()
        self.vega.tell(FERRY)
        shows(("ferry asks", "Which berth for the ferry?", ""))
        has_sounded(1, "a sound for the first card")
        time.sleep(WHILE_ANDROID_MUTES_A_SECOND_SOUND)
        self.vega.tell(FERRY, TUG, CRANE)
        shows(("crane asks", "Trust harbour?", "and 2 more"))
        adb("shell", "cmd", "statusbar", "expand-notifications")
        time.sleep(2)
        picture("the_notice")
        adb("shell", "cmd", "statusbar", "collapse")
        has_sounded(2, "a sound for the new cards")
        self.vega.tell(TUG, CRANE)
        shows(("crane asks", "Trust harbour?", "and 1 more"))
        self.vega.tell(TUG)
        shows(("tug asks", "Merge the new tide table?", ""))
        self.vega.tell()
        is_gone()
        self.vega.tell(TUG)
        shows(("tug asks", "Merge the new tide table?", ""))
        time.sleep(2)
        self.assertEqual(sounds(), 2)

    def test_there_is_no_notice_while_the_app_is_in_front(self):
        self.watch()
        self.vega.tell(FERRY)
        time.sleep(3)
        self.assertIsNone(notice())
        key(HOME)
        shows(("ferry asks", "Which berth for the ferry?", ""))
        self.start()
        is_gone()
        self.assertEqual(sounds(), 0)

    def test_a_locked_phone_shows_how_many_and_no_words_of_a_card(self):
        before = adb("shell", "locksettings", "get-disabled").strip()
        adb("shell", "locksettings", "set-disabled", "false")
        self.addCleanup(adb, "shell", "locksettings", "set-disabled", before)
        self.addCleanup(adb, "shell", "wm", "dismiss-keyguard")
        self.addCleanup(key, WAKE)
        self.watch_from_behind()
        self.vega.tell(FERRY)
        shows(("ferry asks", "Which berth for the ferry?", ""))
        key(SLEEP)
        shows(("1 card waits for you", "", ""))
        time.sleep(WHILE_ANDROID_MUTES_A_SECOND_SOUND)
        self.vega.tell(FERRY, TUG, CRANE)
        shows(("3 cards wait for you", "", ""))
        key(WAKE)
        time.sleep(3)
        picture("the_locked_screen")
        self.assertEqual(notice(), ("3 cards wait for you", "", ""))
        adb("shell", "wm", "dismiss-keyguard")
        shows(("crane asks", "Trust harbour?", "and 2 more"))
        self.assertEqual(sounds(), 2)

    def test_a_killed_app_comes_back_and_does_not_tell_a_card_twice(self):
        self.watch_from_behind()
        self.vega.tell(FERRY)
        has_sounded(1, "a sound for the first card")
        calls = self.vega.calls()
        adb("shell", f"su 0 kill -9 $(pidof {APP})")
        until(lambda: self.vega.calls() > calls, "the connection of a new start", AFTER_A_RESTART)
        shows(("ferry asks", "Which berth for the ferry?", ""))
        time.sleep(2)
        self.assertEqual(sounds(), 1)

    def test_a_connection_that_breaks_is_made_again(self):
        self.watch_from_behind()
        self.vega.hang_up()
        until(lambda: self.vega.calls() > 1 and self.vega.lines == 1, "the second connection")
        self.vega.tell(FERRY)
        shows(("ferry asks", "Which berth for the ferry?", ""))

    def test_a_connection_that_is_dropped_again_and_again_is_tried_less_and_less(self):
        self.watch_from_behind()
        end = time.monotonic() + 60
        while time.monotonic() < end:
            if self.vega.lines:
                time.sleep(3)
                self.vega.hang_up()
            time.sleep(0.5)
        self.assertLessEqual(self.vega.calls(), 7)

    def test_a_screen_saver_hides_the_words_of_a_card(self):
        self.addCleanup(adb, "shell", "su 0 am broadcast -a android.intent.action.DREAMING_STOPPED")
        self.watch_from_behind()
        self.vega.tell(FERRY)
        shows(("ferry asks", "Which berth for the ferry?", ""))
        adb("shell", "su 0 am broadcast -a android.intent.action.DREAMING_STARTED")
        shows(("1 card waits for you", "", ""))
        self.vega.tell(FERRY, TUG)
        shows(("2 cards wait for you", "", ""))
        adb("shell", "su 0 am broadcast -a android.intent.action.DREAMING_STOPPED")
        shows(("tug asks", "Merge the new tide table?", "and 1 more"))

    def test_the_network_coming_back_ends_a_long_pause(self):
        self.watch_from_behind()
        port = self.vega.port
        self.vega.stop()
        time.sleep(70)
        back = FakeVega(port)
        self.addCleanup(back.stop)
        self.addCleanup(adb, "shell", "cmd", "connectivity", "airplane-mode", "disable")
        adb("shell", "cmd", "connectivity", "airplane-mode", "enable")
        time.sleep(3)
        adb("shell", "cmd", "connectivity", "airplane-mode", "disable")
        until(lambda: back.lines == 1, "the connection with the network", 30)

    def test_a_sleeping_phone_still_tells(self):
        if adb("shell", "getprop", "ro.boot.qemu").strip() != "1":
            self.skipTest("only an emulator reaches this computer without adb")
        self.addCleanup(key, WAKE)
        self.addCleanup(adb, "shell", "dumpsys", "battery", "reset")
        self.addCleanup(adb, "shell", "dumpsys", "deviceidle", "unforce")
        self.watch_from_behind(f"http://{HOST_SEEN_FROM_THE_EMULATOR}:{self.vega.port}")
        adb("shell", "dumpsys", "battery", "unplug")
        key(SLEEP)
        if adb("shell", "dumpsys", "deviceidle", "enabled", "deep").strip() == "0":
            self.addCleanup(adb, "shell", "dumpsys", "deviceidle", "disable", "deep")
            adb("shell", "dumpsys", "deviceidle", "enable", "deep")
        answer = adb("shell", "dumpsys", "deviceidle", "force-idle")
        self.assertEqual(deep_sleep(), "IDLE", answer)
        self.vega.tell(FERRY)
        shows(("1 card waits for you", "", ""))
        self.vega.hang_up()
        until(lambda: self.vega.calls() > 1 and self.vega.lines == 1, "the connection in Doze")
        self.assertEqual(deep_sleep(), "IDLE")

    def test_another_address_moves_the_connection(self):
        self.watch()
        self.vega.tell(FERRY)
        other = FakeVega()
        self.addCleanup(other.stop)
        until(the_page_alone, "the page alone")
        key(BACK)
        self.type(other.address)
        until(lambda: other.lines == 1, "the connection to the other VEGA")
        until(lambda: self.vega.lines == 0, "the end of the first connection")
        key(HOME)
        time.sleep(2)
        self.assertIsNone(notice())

    def test_notices_turned_off_end_the_connection(self):
        self.watch_from_behind()
        adb("shell", "pm", "revoke", APP, NOTIFY)
        until(lambda: self.vega.lines == 0, "the end of the connection")
        until(lambda: not watches(), "the end of the service")

    def install_anew(self):
        adb("uninstall", APP)
        adb("install", str(APK))

    def test_on_a_new_install_only_the_cards_are_told(self):
        self.install_anew()
        self.addCleanup(self.install_anew)
        self.watch_from_behind()
        time.sleep(WHILE_ANDROID_MAY_HOLD_A_LINE_BACK)
        picture("the_shade_on_a_new_install")
        self.assertIsNone(line_about_the_connection())
        self.assertTrue(watches())
        self.vega.tell(FERRY)
        shows(("ferry asks", "Which berth for the ferry?", ""))

    def test_the_line_about_the_connection_stays_off_and_cards_are_still_told(self):
        self.addCleanup(self.install_anew)
        self.watch_from_behind()
        until(line_about_the_connection, "the line about the connection")
        switch_off_the_line_about_the_connection()
        until(lambda: line_about_the_connection() is None, "the end of the line")
        key(HOME)
        adb("shell", "am", "kill", APP)
        self.start()
        until(self.vega.shown, "the page")
        key(HOME)
        until(is_behind, "the app behind the home screen")
        time.sleep(WHILE_ANDROID_MAY_HOLD_A_LINE_BACK)
        self.assertIsNone(line_about_the_connection())
        self.assertTrue(watches())
        self.vega.tell(FERRY)
        shows(("ferry asks", "Which berth for the ferry?", ""))

    def test_the_connection_follows_no_other_address(self):
        other = FakeVega()
        self.addCleanup(other.stop)
        self.vega.waiting_leads_to = f"{other.address}/waiting"
        adb("shell", "pm", "grant", APP, NOTIFY)
        self.start_with(self.vega.address)
        until(lambda: self.vega.calls() > 1, "a second try")
        self.assertEqual(other.asked, [])

    def test_words_that_are_no_cards_change_nothing(self):
        self.watch_from_behind()
        self.vega.tell(FERRY)
        shows(("ferry asks", "Which berth for the ferry?", ""))
        self.vega.cards = [{"id": "x"}]
        time.sleep(2)
        self.vega.cards = [{"id": "long", "who": "ferry", "asks": "x" * 70_000}]
        until(lambda: self.vega.calls() > 1, "a new connection after a line without end")
        self.assertEqual(notice(), ("ferry asks", "Which berth for the ferry?", ""))
        self.vega.tell()
        is_gone()

    def test_an_update_of_the_app_keeps_it_telling(self):
        self.watch_from_behind()
        calls = self.vega.calls()
        adb("install", "-r", str(APK))
        until(lambda: self.vega.calls() > calls, "the connection after the update")


class Restart(Watched):
    def test_a_restarted_phone_tells_without_the_app_being_opened(self):
        self.watch_from_behind()
        calls = self.vega.calls()
        before = this_start_of_the_phone()
        kept = what_the_phone_keeps_of_the_app()
        adb("shell", "svc", "power", "reboot", check=False)
        until(
            lambda: this_start_of_the_phone() not in ("", before)
            and adb("shell", "getprop", "sys.boot_completed", check=False).strip() == "1",
            "the phone again",
            AFTER_A_RESTART,
        )
        adb("reverse", f"tcp:{self.vega.port}", f"tcp:{self.vega.port}")
        try:
            until(lambda: self.vega.calls() > calls, "the connection after the restart", AFTER_A_RESTART)
        except AssertionError as never:
            now = what_the_phone_keeps_of_the_app()
            raise AssertionError(f"{never}\nbefore the restart:\n{kept}\nafter it:\n{now}") from None
        self.vega.tell(FERRY)
        until(lambda: notice() is not None, "a notice after the restart")


if __name__ == "__main__":
    unittest.main()
