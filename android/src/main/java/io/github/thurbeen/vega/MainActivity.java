package io.github.thurbeen.vega;

import android.Manifest;
import android.annotation.SuppressLint;
import android.app.Activity;
import android.content.ActivityNotFoundException;
import android.content.ClipData;
import android.content.Intent;
import android.content.SharedPreferences;
import android.content.pm.PackageManager;
import android.content.res.Configuration;
import android.graphics.Insets;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.os.Parcelable;
import android.provider.MediaStore;
import android.view.View;
import android.view.ViewGroup;
import android.view.WindowInsets;
import android.view.WindowInsetsController;
import android.view.inputmethod.InputMethodManager;
import android.webkit.WebView;
import android.widget.Button;
import android.widget.EditText;
import android.widget.TextView;
import android.widget.Toast;
import android.window.OnBackInvokedCallback;
import android.window.OnBackInvokedDispatcher;
import java.util.ArrayList;
import java.util.List;

public final class MainActivity extends Activity {
    private enum Showing {
        THE_ADDRESS,
        THE_WAIT,
        THE_PAGE,
        A_TROUBLE
    }

    private static final String ASKED_TO_NOTIFY = "asked_to_notify";
    private static final int FILES = 1;
    private static final int NOTICES = 2;
    private static final int MOST_PICTURES = 10;
    private static final int DARK_WORDS_ON_THE_BARS =
            WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS
                    | WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS;

    private ViewGroup screen;
    private WebView page;
    private View panel;
    private Address address;
    private Showing showing;
    private Trouble trouble;
    private boolean hasAPageToGoBackTo;
    private BackToTheAddress back;
    private final Chooser chooser = new Chooser(this);
    private Uri photo;

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        if (state == null) {
            Photos.forget(this);
        }
        screen = findViewById(android.R.id.content);
        page = webView();
        screen.addView(page);
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            back = new BackToTheAddress();
        }
        stayClearOfTheBars();
        layThePanel();
        address = Address.kept(this);
        if (address == null) {
            askForTheAddress();
        } else {
            open();
        }
    }

    private void stayClearOfTheBars() {
        int bars = WindowInsets.Type.systemBars()
                | WindowInsets.Type.displayCutout()
                | WindowInsets.Type.ime();
        getWindow().setDecorFitsSystemWindows(false);
        screen.setOnApplyWindowInsetsListener((view, all) -> {
            Insets taken = all.getInsets(bars);
            view.setPadding(taken.left, taken.top, taken.right, taken.bottom);
            return WindowInsets.CONSUMED;
        });
    }

    @SuppressLint("SetJavaScriptEnabled")
    private WebView webView() {
        WebView view = new WebView(this);
        view.setBackgroundColor(getColor(R.color.ground));
        view.getSettings().setJavaScriptEnabled(true);
        view.getSettings().setDomStorageEnabled(true);
        view.getSettings().setAllowFileAccess(false);
        view.getSettings().setAllowContentAccess(false);
        view.setWebViewClient(new Page(this));
        view.setWebChromeClient(chooser);
        return view;
    }

    private void layThePanel() {
        screen.removeView(panel);
        panel = getLayoutInflater().inflate(R.layout.panel, screen, false);
        screen.addView(panel);
        this.<TextView>findViewById(R.id.version).setText(getString(R.string.version, version()));
        this.<EditText>findViewById(R.id.address).setOnEditorActionListener((view, action, key) -> {
            takeTheAddress();
            return true;
        });
    }

    @Override
    public void onConfigurationChanged(Configuration now) {
        super.onConfigurationChanged(now);
        getWindow().setBackgroundDrawableResource(R.color.ground);
        page.setBackgroundColor(getColor(R.color.ground));
        int appearance = getResources().getBoolean(R.bool.is_day) ? DARK_WORDS_ON_THE_BARS : 0;
        getWindow().getInsetsController().setSystemBarsAppearance(appearance, DARK_WORDS_ON_THE_BARS);
        String typed = typed();
        layThePanel();
        switch (showing) {
            case THE_ADDRESS -> askForTheAddress(typed);
            case THE_WAIT -> sayItOpens();
            case THE_PAGE -> panel.setVisibility(View.GONE);
            case A_TROUBLE -> sayWhatIsWrong();
        }
    }

    private String version() {
        try {
            return getPackageManager().getPackageInfo(getPackageName(), 0).versionName;
        } catch (PackageManager.NameNotFoundException notInstalled) {
            return "";
        }
    }

    boolean isAt(String url) {
        return address.holds(url);
    }

    void opened() {
        if (showing == Showing.THE_WAIT) {
            hasAPageToGoBackTo = true;
            showThePage();
            askOnceToNotify();
            Watch.keep(this);
        }
    }

    private void askOnceToNotify() {
        SharedPreferences kept = Address.store(this);
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU
                || kept.getBoolean(ASKED_TO_NOTIFY, false)
                || Notice.isWanted(this)) {
            return;
        }
        kept.edit().putBoolean(ASKED_TO_NOTIFY, true).apply();
        requestPermissions(new String[] {Manifest.permission.POST_NOTIFICATIONS}, NOTICES);
    }

    @Override
    public void onRequestPermissionsResult(int asked, String[] permissions, int[] results) {
        super.onRequestPermissionsResult(asked, permissions, results);
        Watch.keep(this);
    }

    void meet(Trouble met) {
        if (showing == Showing.THE_ADDRESS) {
            hasAPageToGoBackTo = false;
            findViewById(R.id.change).setVisibility(View.GONE);
            return;
        }
        trouble = met;
        sayWhatIsWrong();
    }

    void leadsElsewhere(Uri link, boolean isPressed) {
        if (showing == Showing.THE_WAIT) {
            meet(Trouble.STRANGER);
        } else if (isPressed && ("https".equals(link.getScheme()) || "http".equals(link.getScheme()))) {
            openInTheBrowser(link);
        }
    }

    private void openInTheBrowser(Uri link) {
        try {
            startActivity(new Intent(Intent.ACTION_VIEW, link).addCategory(Intent.CATEGORY_BROWSABLE));
        } catch (ActivityNotFoundException noBrowser) {
            Toast.makeText(this, R.string.no_browser, Toast.LENGTH_LONG).show();
        }
    }

    void askForFiles(boolean several) {
        photo = Photos.next(this);
        Intent files = new Intent(Intent.ACTION_OPEN_DOCUMENT)
                .addCategory(Intent.CATEGORY_OPENABLE)
                .setType("*/*")
                .putExtra(Intent.EXTRA_ALLOW_MULTIPLE, several);
        List<Intent> more = new ArrayList<>();
        Intent camera = new Intent(MediaStore.ACTION_IMAGE_CAPTURE)
                .putExtra(MediaStore.EXTRA_OUTPUT, photo)
                .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION | Intent.FLAG_GRANT_WRITE_URI_PERMISSION);
        camera.setClipData(ClipData.newRawUri(null, photo));
        more.add(camera);
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            Intent pictures = new Intent(MediaStore.ACTION_PICK_IMAGES);
            if (several) {
                pictures.putExtra(MediaStore.EXTRA_PICK_IMAGES_MAX, MOST_PICTURES);
            }
            more.add(pictures);
        }
        Intent all = Intent.createChooser(files, getString(R.string.add_files))
                .putExtra(Intent.EXTRA_INITIAL_INTENTS, more.toArray(new Parcelable[0]));
        try {
            startActivityForResult(all, FILES);
        } catch (ActivityNotFoundException noChooser) {
            chooser.give(null);
        }
    }

    @Override
    protected void onActivityResult(int asked, int result, Intent data) {
        super.onActivityResult(asked, result, data);
        if (asked == FILES) {
            List<Uri> chosen = result == RESULT_OK ? chosenIn(data) : new ArrayList<>();
            boolean isGiven = chooser.give(chosen.isEmpty() ? null : chosen.toArray(new Uri[0]));
            if (result == RESULT_OK && !isGiven) {
                Toast.makeText(this, R.string.add_again, Toast.LENGTH_LONG).show();
            }
        }
    }

    private List<Uri> chosenIn(Intent data) {
        List<Uri> chosen = new ArrayList<>();
        ClipData several = data == null ? null : data.getClipData();
        for (int at = 0; several != null && at < several.getItemCount(); at++) {
            chosen.add(several.getItemAt(at).getUri());
        }
        if (chosen.isEmpty() && data != null && data.getData() != null) {
            chosen.add(data.getData());
        }
        if (chosen.isEmpty() && Photos.isTaken(this, photo)) {
            chosen.add(photo);
        }
        chosen.removeIf(file -> file == null || !"content".equals(file.getScheme()));
        return chosen;
    }

    void lostThePage(boolean byItsOwnFault) {
        chooser.give(null);
        screen.removeView(page);
        page.destroy();
        page = webView();
        screen.addView(page, 0);
        hasAPageToGoBackTo = false;
        if (showing == Showing.THE_ADDRESS) {
            askForTheAddress(typed());
        } else if (byItsOwnFault) {
            meet(Trouble.BROKEN);
        } else {
            open();
        }
    }

    private void askForTheAddress() {
        askForTheAddress(address == null ? "" : address.shown());
    }

    private void askForTheAddress(String typed) {
        if (showing == Showing.THE_WAIT) {
            page.stopLoading();
        }
        showing = Showing.THE_ADDRESS;
        say(getString(R.string.where), getString(R.string.where_more));
        EditText field = findViewById(R.id.address);
        field.setVisibility(View.VISIBLE);
        field.setText(typed);
        field.setSelection(field.length());
        offer(R.id.main, R.string.open, this::takeTheAddress);
        if (hasAPageToGoBackTo) {
            offer(R.id.change, R.string.back, this::showThePage);
        }
    }

    private String typed() {
        return this.<EditText>findViewById(R.id.address).getText().toString();
    }

    private void takeTheAddress() {
        Address given = Address.read(typed());
        if (given == null) {
            findViewById(R.id.wrong).setVisibility(View.VISIBLE);
            return;
        }
        address = given;
        given.keep(this);
        Watch.keep(this);
        open();
    }

    private void open() {
        hasAPageToGoBackTo = false;
        page.stopLoading();
        sayItOpens();
        String url = address.origin() + "/#app=" + version();
        if (url.equals(page.getUrl())) {
            page.reload();
        } else {
            page.loadUrl(url);
        }
    }

    private void sayItOpens() {
        showing = Showing.THE_WAIT;
        say(getString(R.string.opening), getString(R.string.opening_more, address.shown()));
        offer(R.id.change, R.string.change, this::askForTheAddress);
    }

    private void sayWhatIsWrong() {
        showing = Showing.A_TROUBLE;
        hasAPageToGoBackTo = false;
        say(getString(trouble.title), getString(trouble.more, address.shown()));
        offer(R.id.main, R.string.again, this::open);
        offer(R.id.change, R.string.change, this::askForTheAddress);
    }

    private void say(String title, String more) {
        putTheKeyboardAway();
        this.<TextView>findViewById(R.id.title).setText(title);
        this.<TextView>findViewById(R.id.more).setText(more);
        for (int part : new int[] {R.id.address, R.id.wrong, R.id.main, R.id.change}) {
            findViewById(part).setVisibility(View.GONE);
        }
        panel.setVisibility(View.VISIBLE);
        page.setFocusable(false);
        page.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS);
        if (back != null) {
            back.rest();
        }
    }

    private void offer(int place, int words, Runnable deed) {
        Button button = findViewById(place);
        button.setText(words);
        button.setOnClickListener(pressed -> deed.run());
        button.setVisibility(View.VISIBLE);
    }

    private void showThePage() {
        showing = Showing.THE_PAGE;
        putTheKeyboardAway();
        panel.setVisibility(View.GONE);
        page.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_AUTO);
        page.setFocusableInTouchMode(true);
        page.requestFocus();
        if (back != null) {
            back.watch();
        }
    }

    private void putTheKeyboardAway() {
        getSystemService(InputMethodManager.class).hideSoftInputFromWindow(screen.getWindowToken(), 0);
    }

    @Override
    protected void onStart() {
        super.onStart();
        Watch.isAppInFront = true;
        Watch.keep(this);
    }

    @Override
    protected void onStop() {
        super.onStop();
        Watch.isAppInFront = false;
        Watch.keep(this);
    }

    @Override
    protected void onRestart() {
        super.onRestart();
        if (showing == Showing.A_TROUBLE) {
            open();
        }
    }

    @Override
    protected void onDestroy() {
        screen.removeView(page);
        page.destroy();
        super.onDestroy();
    }

    @Override
    @SuppressLint("GestureBackNavigation")
    @SuppressWarnings("deprecation")
    public void onBackPressed() {
        if (showing == Showing.THE_PAGE) {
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
