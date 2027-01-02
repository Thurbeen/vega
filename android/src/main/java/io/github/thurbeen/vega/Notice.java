package io.github.thurbeen.vega;

import android.app.KeyguardManager;
import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.content.Context;
import android.content.Intent;
import android.content.SharedPreferences;
import android.os.PowerManager;
import android.service.notification.StatusBarNotification;
import java.util.ArrayList;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Set;
import org.json.JSONArray;
import org.json.JSONException;

final class Notice {
    static final int WATCHING = 1;
    private static final int CARDS = 2;
    private static final String WATCHING_CHANNEL = "watching";
    private static final String CARDS_CHANNEL = "cards";
    private static final String TOLD = "told";
    private static final int MOST_TOLD = 200;

    private final Context context;
    private final NotificationManager manager;
    private final SharedPreferences kept;
    private String said;
    private List<Card> waiting;
    private String newest;
    private boolean wasAppInFront;
    boolean isDreaming;

    Notice(Context context) {
        this.context = context;
        manager = context.getSystemService(NotificationManager.class);
        kept = context.getSharedPreferences(TOLD, Context.MODE_PRIVATE);
        manager.createNotificationChannel(new NotificationChannel(
                WATCHING_CHANNEL,
                context.getString(R.string.watching_channel),
                NotificationManager.IMPORTANCE_NONE));
        manager.createNotificationChannel(new NotificationChannel(
                CARDS_CHANNEL,
                context.getString(R.string.cards_channel),
                NotificationManager.IMPORTANCE_DEFAULT));
    }

    static boolean isWanted(Context context) {
        NotificationManager manager = context.getSystemService(NotificationManager.class);
        NotificationChannel cards = manager.getNotificationChannel(CARDS_CHANNEL);
        return manager.areNotificationsEnabled()
                && (cards == null || cards.getImportance() != NotificationManager.IMPORTANCE_NONE);
    }

    Notification watching() {
        return plain(WATCHING_CHANNEL)
                .setContentTitle(context.getString(R.string.watching))
                .setShowWhen(false)
                .build();
    }

    void take(String cards) {
        if (cards.equals(said)) {
            return;
        }
        try {
            waiting = Card.allIn(cards);
        } catch (JSONException notCards) {
            return;
        }
        said = cards;
        show(hasOneNotTold());
    }

    void refresh() {
        boolean cameOrWent = wasAppInFront != Watch.isAppInFront;
        wasAppInFront = Watch.isAppInFront;
        if (waiting == null || cameOrWent || isShown()) {
            show(false);
        }
    }

    void end() {
        said = null;
        waiting = null;
        manager.cancel(CARDS);
    }

    private void show(boolean isLoud) {
        if (waiting == null || waiting.isEmpty() || Watch.isAppInFront) {
            manager.cancel(CARDS);
        } else {
            manager.notify(CARDS, cards(isLoud));
        }
    }

    private boolean isShown() {
        for (StatusBarNotification shown : manager.getActiveNotifications()) {
            if (shown.getId() == CARDS) {
                return true;
            }
        }
        return false;
    }

    private boolean hasOneNotTold() {
        Set<String> told = told();
        boolean isOneNew = false;
        for (Card card : waiting) {
            if (!told.remove(card.id)) {
                isOneNew = true;
                newest = card.id;
            }
            told.add(card.id);
        }
        List<String> all = new ArrayList<>(told);
        List<String> last = all.subList(Math.max(0, all.size() - MOST_TOLD), all.size());
        kept.edit().putString(TOLD, new JSONArray(last).toString()).apply();
        return isOneNew;
    }

    private Set<String> told() {
        Set<String> told = new LinkedHashSet<>();
        try {
            JSONArray ids = new JSONArray(kept.getString(TOLD, "[]"));
            for (int at = 0; at < ids.length(); at++) {
                told.add(ids.getString(at));
            }
        } catch (JSONException notKept) {
            told.clear();
        }
        return told;
    }

    private Notification cards(boolean isLoud) {
        int count = waiting.size();
        String words = context.getResources().getQuantityString(R.plurals.wait, count, count);
        Notification.Builder notice = plain(CARDS_CHANNEL)
                .setContentTitle(words)
                .setVisibility(Notification.VISIBILITY_PRIVATE)
                .setPublicVersion(plain(CARDS_CHANNEL).setContentTitle(words).build())
                .setGroup(CARDS_CHANNEL)
                .setGroupAlertBehavior(
                        isLoud ? Notification.GROUP_ALERT_ALL : Notification.GROUP_ALERT_SUMMARY);
        if (!isLocked()) {
            Card card = first();
            notice.setContentTitle(context.getString(R.string.asks, card.who))
                    .setContentText(card.asks)
                    .setStyle(new Notification.BigTextStyle().bigText(card.asks));
            if (count > 1) {
                int more = count - 1;
                notice.setSubText(context.getResources().getQuantityString(R.plurals.more, more, more));
            }
        }
        return notice.build();
    }

    private Card first() {
        for (Card card : waiting) {
            if (card.id.equals(newest)) {
                return card;
            }
        }
        return waiting.get(0);
    }

    private boolean isLocked() {
        return isDreaming
                || !context.getSystemService(PowerManager.class).isInteractive()
                || context.getSystemService(KeyguardManager.class).isKeyguardLocked();
    }

    private Notification.Builder plain(String channel) {
        Intent app = new Intent(context, MainActivity.class)
                .setAction(Intent.ACTION_MAIN)
                .addCategory(Intent.CATEGORY_LAUNCHER);
        return new Notification.Builder(context, channel)
                .setSmallIcon(R.drawable.notice)
                .setColor(context.getColor(R.color.amber))
                .setContentIntent(PendingIntent.getActivity(context, 0, app, PendingIntent.FLAG_IMMUTABLE));
    }
}
