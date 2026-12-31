package io.github.thurbeen.vega;

import android.net.http.SslError;
import android.webkit.RenderProcessGoneDetail;
import android.webkit.SslErrorHandler;
import android.webkit.WebResourceError;
import android.webkit.WebResourceRequest;
import android.webkit.WebResourceResponse;
import android.webkit.WebView;
import android.webkit.WebViewClient;

final class Page extends WebViewClient {
    private final MainActivity app;

    Page(MainActivity app) {
        this.app = app;
    }

    @Override
    public boolean shouldOverrideUrlLoading(WebView view, WebResourceRequest request) {
        if (!request.isForMainFrame() || app.isAt(request.getUrl().toString())) {
            return false;
        }
        app.leadsElsewhere(request.getUrl(), request.hasGesture());
        return true;
    }

    @Override
    public void onPageCommitVisible(WebView view, String url) {
        if (app.isAt(url)) {
            app.opened();
        }
    }

    @Override
    public void onReceivedError(WebView view, WebResourceRequest request, WebResourceError error) {
        meet(request, Trouble.ofError(error.getErrorCode()));
    }

    @Override
    public void onReceivedHttpError(
            WebView view, WebResourceRequest request, WebResourceResponse response) {
        meet(request, Trouble.ofStatus(response.getStatusCode()));
    }

    private void meet(WebResourceRequest request, Trouble trouble) {
        if (request.isForMainFrame() && app.isAt(request.getUrl().toString())) {
            app.meet(trouble);
        }
    }

    @Override
    public void onReceivedSslError(WebView view, SslErrorHandler handler, SslError error) {
        handler.cancel();
        if (app.isAt(error.getUrl())) {
            app.meet(Trouble.CERTIFICATE);
        }
    }

    @Override
    public boolean onRenderProcessGone(WebView view, RenderProcessGoneDetail detail) {
        app.lostThePage(detail.didCrash());
        return true;
    }
}
