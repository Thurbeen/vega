package io.github.thurbeen.vega;

import android.webkit.WebViewClient;

enum Trouble {
    GONE(R.string.gone, R.string.gone_more),
    STOPPED(R.string.stopped, R.string.stopped_more),
    STRANGER(R.string.stranger, R.string.stranger_more),
    CERTIFICATE(R.string.certificate, R.string.certificate_more),
    BROKEN(R.string.broken, R.string.broken_more);

    final int title;
    final int more;

    Trouble(int title, int more) {
        this.title = title;
        this.more = more;
    }

    static Trouble ofError(int code) {
        return code == WebViewClient.ERROR_FAILED_SSL_HANDSHAKE ? CERTIFICATE : GONE;
    }

    static Trouble ofStatus(int status) {
        return status >= 500 ? STOPPED : STRANGER;
    }
}
