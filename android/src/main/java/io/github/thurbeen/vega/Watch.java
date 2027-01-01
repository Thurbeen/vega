package io.github.thurbeen.vega;

import android.annotation.SuppressLint;
import android.app.AlarmManager;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Service;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.net.ConnectivityManager;
import android.os.IBinder;
import android.os.SystemClock;

@SuppressWarnings("deprecation")
public final class Watch extends Service {
    static volatile boolean isAppInFront;

    private final BroadcastReceiver news = new BroadcastReceiver() {
        @Override
        public void onReceive(Context context, Intent intent) {
            boolean isOnline = ConnectivityManager.CONNECTIVITY_ACTION.equals(intent.getAction())
                    && !isInitialStickyBroadcast()
                    && !intent.getBooleanExtra(ConnectivityManager.EXTRA_NO_CONNECTIVITY, false);
            if (Intent.ACTION_DREAMING_STARTED.equals(intent.getAction())) {
                notice.isDreaming = true;
            } else if (Intent.ACTION_DREAMING_STOPPED.equals(intent.getAction())) {
                notice.isDreaming = false;
            }
            if (isOnline) {
                hangUp();
            }
            look();
        }
    };
    private Notice notice;
    private Line line;
    private PendingIntent nextLook;

    static void keep(Context context) {
        Intent watch = new Intent(context, Watch.class);
        if (Address.kept(context) == null || !Notice.isWanted(context)) {
            context.stopService(watch);
            return;
        }
        try {
            context.startForegroundService(watch);
        } catch (IllegalStateException notFromHere) {
            context.stopService(watch);
        }
    }

    @Override
    @SuppressLint("InlinedApi")
    public void onCreate() {
        super.onCreate();
        notice = new Notice(this);
        nextLook = PendingIntent.getForegroundService(
                this, 0, new Intent(this, Watch.class), PendingIntent.FLAG_IMMUTABLE);
        IntentFilter told = new IntentFilter(ConnectivityManager.CONNECTIVITY_ACTION);
        told.addAction(Intent.ACTION_SCREEN_OFF);
        told.addAction(Intent.ACTION_SCREEN_ON);
        told.addAction(Intent.ACTION_USER_PRESENT);
        told.addAction(Intent.ACTION_DREAMING_STARTED);
        told.addAction(Intent.ACTION_DREAMING_STOPPED);
        told.addAction(NotificationManager.ACTION_APP_BLOCK_STATE_CHANGED);
        told.addAction(NotificationManager.ACTION_NOTIFICATION_CHANNEL_BLOCK_STATE_CHANGED);
        registerReceiver(news, told, Context.RECEIVER_EXPORTED);
    }

    @Override
    public int onStartCommand(Intent intent, int flags, int id) {
        try {
            startForeground(Notice.WATCHING, notice.watching());
        } catch (IllegalStateException notFromHere) {
            stopSelf();
            return START_NOT_STICKY;
        }
        look();
        return START_STICKY;
    }

    @Override
    public IBinder onBind(Intent intent) {
        return null;
    }

    @Override
    public void onDestroy() {
        unregisterReceiver(news);
        hangUp();
        getSystemService(AlarmManager.class).cancel(nextLook);
        notice.end();
        super.onDestroy();
    }

    private void look() {
        Address address = Address.kept(this);
        if (address == null || !Notice.isWanted(this)) {
            stopSelf();
            return;
        }
        if (line != null && !line.leadsTo(address)) {
            hangUp();
            notice.end();
        }
        if (line == null) {
            call(address, Line.FIRST_PAUSE);
        } else if (line.isSilent()) {
            long pause = line.pause();
            hangUp();
            call(address, pause);
        }
        notice.refresh();
    }

    private void call(Address address, long pause) {
        line = new Line(this, address, pause);
        line.start();
        lookWhenSilent();
    }

    private void hangUp() {
        if (line != null) {
            line.end();
            line = null;
        }
    }

    void isHeard() {
        lookWhenSilent();
    }

    void isTold(Line from, String cards) {
        getMainExecutor().execute(() -> {
            if (from == line) {
                notice.take(cards);
            }
        });
    }

    private void lookWhenSilent() {
        getSystemService(AlarmManager.class).setAndAllowWhileIdle(
                AlarmManager.ELAPSED_REALTIME_WAKEUP,
                SystemClock.elapsedRealtime() + Line.SILENT_AT_MOST,
                nextLook);
    }
}
