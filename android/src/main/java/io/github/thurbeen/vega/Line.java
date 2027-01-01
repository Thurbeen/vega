package io.github.thurbeen.vega;

import android.os.SystemClock;
import java.io.BufferedInputStream;
import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.net.HttpURLConnection;
import java.net.URL;

final class Line extends Thread {
    static final int SILENT_AT_MOST = 9 * 60_000;
    static final long FIRST_PAUSE = 1_000;
    private static final long LONGEST_PAUSE = 5 * 60_000;
    private static final long HELD_PAST_A_BEAT = 5 * 60_000;
    private static final int CONNECTS_WITHIN = 30_000;
    private static final int LONGEST_LINE = 64 * 1024;
    private static final String EVENTS = "text/event-stream";
    private static final String DATA = "data:";

    private final Watch watch;
    private final String origin;
    private volatile HttpURLConnection connection;
    private volatile boolean isOver;
    private volatile long pause;
    private volatile long heardAt = SystemClock.elapsedRealtime();
    private long openSince;

    Line(Watch watch, Address address, long pause) {
        this.watch = watch;
        this.origin = address.origin();
        this.pause = pause;
    }

    boolean leadsTo(Address address) {
        return origin.equals(address.origin());
    }

    boolean isSilent() {
        return SystemClock.elapsedRealtime() - heardAt >= SILENT_AT_MOST;
    }

    long pause() {
        return pause;
    }

    void end() {
        isOver = true;
        interrupt();
        HttpURLConnection open = connection;
        if (open != null) {
            new Thread(open::disconnect).start();
        }
    }

    @Override
    public void run() {
        while (!isOver) {
            openSince = 0;
            listen();
            boolean wasHeld = openSince > 0 && SystemClock.elapsedRealtime() - openSince > HELD_PAST_A_BEAT;
            long now = wasHeld ? FIRST_PAUSE : pause;
            pause = Math.min(now * 2, LONGEST_PAUSE);
            try {
                sleep(now);
            } catch (InterruptedException ended) {
                return;
            }
        }
    }

    private void listen() {
        HttpURLConnection asked = null;
        try {
            asked = (HttpURLConnection) new URL(origin + "/waiting").openConnection();
            asked.setInstanceFollowRedirects(false);
            asked.setUseCaches(false);
            asked.setConnectTimeout(CONNECTS_WITHIN);
            asked.setReadTimeout(SILENT_AT_MOST);
            asked.setRequestProperty("Accept", EVENTS);
            asked.setRequestProperty("Accept-Encoding", "identity");
            connection = asked;
            if (asked.getResponseCode() == HttpURLConnection.HTTP_OK && isEvents(asked.getContentType())) {
                openSince = SystemClock.elapsedRealtime();
                follow(new BufferedInputStream(asked.getInputStream()));
            }
        } catch (IOException broken) {
            connection = null;
        } finally {
            if (asked != null) {
                asked.disconnect();
            }
        }
    }

    private static boolean isEvents(String kind) {
        return kind != null && kind.startsWith(EVENTS);
    }

    private void follow(InputStream events) throws IOException {
        ByteArrayOutputStream line = new ByteArrayOutputStream();
        for (int next = events.read(); next != -1 && !isOver; next = events.read()) {
            if (next == '\n') {
                hear(line.toString("UTF-8").trim());
                line.reset();
            } else if (line.size() < LONGEST_LINE) {
                line.write(next);
            } else {
                throw new IOException("a line is too long");
            }
        }
    }

    private void hear(String line) {
        if (line.isEmpty()) {
            return;
        }
        heardAt = SystemClock.elapsedRealtime();
        watch.isHeard();
        if (line.startsWith(DATA)) {
            watch.isTold(this, line.substring(DATA.length()));
        }
    }
}
