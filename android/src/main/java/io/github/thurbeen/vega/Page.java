package io.github.thurbeen.vega;

import android.content.ActivityNotFoundException;
import android.content.Intent;
import android.net.Uri;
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
        if (!request.isForMainFrame() || app.address().holds(request.getUrl().toString())) {
            return false;
        }
        openInTheBrowser(request.getUrl());
        return true;
    }

    private void openInTheBrowser(Uri link) {
        if (!"https".equals(link.getScheme()) && !"http".equals(link.getScheme())) {
            return;
        }
        try {
            app.startActivity(new Intent(Intent.ACTION_VIEW, link).addCategory(Intent.CATEGORY_BROWSABLE));
        } catch (ActivityNotFoundException noBrowser) {
            app.sayNoBrowser();
        }
    }

    @Override
    public void onReceivedError(WebView view, WebResourceRequest request, WebResourceError error) {
        if (request.isForMainFrame()) {
            app.show(Trouble.ofError(error.getErrorCode()));
        }
    }

    @Override
    public void onReceivedHttpError(
            WebView view, WebResourceRequest request, WebResourceResponse response) {
        if (request.isForMainFrame()) {
            app.show(Trouble.ofStatus(response.getStatusCode()));
        }
    }

    @Override
    public void onReceivedSslError(WebView view, SslErrorHandler handler, SslError error) {
        handler.cancel();
        if (app.address().holds(error.getUrl())) {
            app.show(Trouble.CERTIFICATE);
        }
    }

    @Override
    public boolean onRenderProcessGone(WebView view, RenderProcessGoneDetail detail) {
        app.recreate();
        return true;
    }
}
