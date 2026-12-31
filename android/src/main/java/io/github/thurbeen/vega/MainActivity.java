package io.github.thurbeen.vega;

import android.annotation.SuppressLint;
import android.app.Activity;
import android.content.SharedPreferences;
import android.graphics.Insets;
import android.os.Build;
import android.os.Bundle;
import android.view.View;
import android.view.WindowInsets;
import android.view.inputmethod.InputMethodManager;
import android.webkit.WebView;
import android.widget.Button;
import android.widget.EditText;
import android.widget.TextView;
import android.widget.Toast;
import android.window.OnBackInvokedCallback;
import android.window.OnBackInvokedDispatcher;

public final class MainActivity extends Activity {
    private static final String ADDRESS = "address";

    private SharedPreferences kept;
    private WebView page;
    private View panel;
    private TextView title;
    private TextView more;
    private TextView wrong;
    private EditText field;
    private Button main;
    private Button change;
    private Address address;
    private Trouble trouble;
    private boolean isLoaded;
    private BackToTheAddress back;

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        setContentView(R.layout.main);
        page = findViewById(R.id.page);
        panel = findViewById(R.id.panel);
        title = findViewById(R.id.title);
        more = findViewById(R.id.more);
        wrong = findViewById(R.id.wrong);
        field = findViewById(R.id.address);
        main = findViewById(R.id.main);
        change = findViewById(R.id.change);
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            back = new BackToTheAddress();
        }
        stayClearOfTheBars();
        prepare(page);
        change.setOnClickListener(pressed -> askForTheAddress());
        field.setOnEditorActionListener((view, action, key) -> {
            takeTheAddress();
            return true;
        });
        kept = getPreferences(MODE_PRIVATE);
        String before = kept.getString(ADDRESS, null);
        if (before == null) {
            askForTheAddress();
        } else {
            address = new Address(before);
            load();
        }
    }

    private void stayClearOfTheBars() {
        int bars = WindowInsets.Type.systemBars()
                | WindowInsets.Type.displayCutout()
                | WindowInsets.Type.ime();
        findViewById(android.R.id.content).setOnApplyWindowInsetsListener((root, all) -> {
            Insets taken = all.getInsets(bars);
            root.setPadding(taken.left, taken.top, taken.right, taken.bottom);
            return WindowInsets.CONSUMED;
        });
    }

    @SuppressLint("SetJavaScriptEnabled")
    private void prepare(WebView view) {
        view.setBackgroundColor(getColor(R.color.ground));
        view.getSettings().setJavaScriptEnabled(true);
        view.getSettings().setDomStorageEnabled(true);
        view.getSettings().setAllowFileAccess(false);
        view.getSettings().setAllowContentAccess(false);
        view.setWebViewClient(new Page(this));
    }

    Address address() {
        return address;
    }

    void sayNoBrowser() {
        Toast.makeText(this, R.string.no_browser, Toast.LENGTH_LONG).show();
    }

    private void askForTheAddress() {
        trouble = null;
        title.setText(R.string.where);
        more.setText(R.string.where_more);
        if (address != null) {
            field.setText(address.shown());
            field.setSelection(field.length());
        }
        wrong.setVisibility(View.GONE);
        main.setText(R.string.open);
        main.setOnClickListener(pressed -> takeTheAddress());
        field.setVisibility(View.VISIBLE);
        change.setVisibility(View.GONE);
        showPanel();
    }

    private void takeTheAddress() {
        Address given = Address.read(field.getText().toString());
        if (given == null) {
            wrong.setVisibility(View.VISIBLE);
            return;
        }
        getSystemService(InputMethodManager.class).hideSoftInputFromWindow(field.getWindowToken(), 0);
        if (isLoaded && address.holds(given.origin())) {
            showPage();
            return;
        }
        address = given;
        kept.edit().putString(ADDRESS, given.origin()).apply();
        load();
    }

    private void load() {
        trouble = null;
        isLoaded = true;
        showPage();
        page.loadUrl(address.origin() + "/");
    }

    void show(Trouble met) {
        trouble = met;
        isLoaded = false;
        title.setText(met.title);
        more.setText(getString(met.more, address.shown()));
        main.setText(R.string.again);
        main.setOnClickListener(pressed -> load());
        wrong.setVisibility(View.GONE);
        field.setVisibility(View.GONE);
        change.setVisibility(View.VISIBLE);
        showPanel();
    }

    private void showPanel() {
        page.setVisibility(View.GONE);
        panel.setVisibility(View.VISIBLE);
        if (back != null) {
            back.rest();
        }
    }

    private void showPage() {
        panel.setVisibility(View.GONE);
        page.setVisibility(View.VISIBLE);
        page.requestFocus();
        if (back != null) {
            back.watch();
        }
    }

    @Override
    protected void onRestart() {
        super.onRestart();
        if (trouble != null) {
            load();
        }
    }

    @Override
    protected void onDestroy() {
        page.destroy();
        super.onDestroy();
    }

    @Override
    @SuppressLint("GestureBackNavigation")
    @SuppressWarnings("deprecation")
    public void onBackPressed() {
        if (page.getVisibility() == View.VISIBLE) {
            askForTheAddress();
        } else {
            super.onBackPressed();
        }
    }

    @SuppressLint("NewApi")
    private final class BackToTheAddress {
        private final OnBackInvokedCallback ask = MainActivity.this::askForTheAddress;
        private boolean isWatching;

        void watch() {
            if (!isWatching) {
                getOnBackInvokedDispatcher()
                        .registerOnBackInvokedCallback(OnBackInvokedDispatcher.PRIORITY_DEFAULT, ask);
            }
            isWatching = true;
        }

        void rest() {
            if (isWatching) {
                getOnBackInvokedDispatcher().unregisterOnBackInvokedCallback(ask);
            }
            isWatching = false;
        }
    }
}
