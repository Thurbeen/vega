package io.github.thurbeen.vega;

import android.net.Uri;
import android.webkit.ValueCallback;
import android.webkit.WebChromeClient;
import android.webkit.WebView;

final class Chooser extends WebChromeClient {
    private final MainActivity app;
    private ValueCallback<Uri[]> waiting;

    Chooser(MainActivity app) {
        this.app = app;
    }

    @Override
    public boolean onShowFileChooser(WebView view, ValueCallback<Uri[]> page, FileChooserParams asked) {
        give(null);
        waiting = page;
        app.askForFiles(asked.getMode() == FileChooserParams.MODE_OPEN_MULTIPLE);
        return true;
    }

    void give(Uri[] files) {
        if (waiting != null) {
            waiting.onReceiveValue(files);
        }
        waiting = null;
    }
}
