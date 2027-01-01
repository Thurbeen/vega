package io.github.thurbeen.vega;

import android.content.Context;
import android.content.SharedPreferences;
import android.security.NetworkSecurityPolicy;
import java.net.URI;
import java.net.URISyntaxException;
import java.util.Locale;

final class Address {
    private static final String KEPT_IN = "MainActivity";
    private static final String KEPT_AS = "address";
    private static final int USUAL_PORT = 443;
    private static final int LAST_PORT = 65535;

    private final String origin;

    private Address(String origin) {
        this.origin = origin;
    }

    static SharedPreferences store(Context context) {
        return context.getSharedPreferences(KEPT_IN, Context.MODE_PRIVATE);
    }

    static Address kept(Context context) {
        String origin = store(context).getString(KEPT_AS, null);
        return origin == null ? null : new Address(origin);
    }

    void keep(Context context) {
        store(context).edit().putString(KEPT_AS, origin).apply();
    }

    static Address read(String typed) {
        String text = typed.trim();
        try {
            URI uri = new URI(text.contains("://") ? text : "https://" + text);
            if (uri.getHost() == null || uri.getUserInfo() != null || uri.getPort() > LAST_PORT) {
                return null;
            }
            String scheme = uri.getScheme().toLowerCase(Locale.ROOT);
            String host = uri.getHost().toLowerCase(Locale.ROOT);
            if (!scheme.equals("https") && !mayGoUnprotected(scheme, host)) {
                return null;
            }
            boolean hasOwnPort = uri.getPort() != -1 && uri.getPort() != USUAL_PORT;
            return new Address(scheme + "://" + host + (hasOwnPort ? ":" + uri.getPort() : ""));
        } catch (URISyntaxException notAnAddress) {
            return null;
        }
    }

    private static boolean mayGoUnprotected(String scheme, String host) {
        return scheme.equals("http")
                && NetworkSecurityPolicy.getInstance().isCleartextTrafficPermitted(host);
    }

    String origin() {
        return origin;
    }

    boolean holds(String url) {
        Address other = read(url);
        return other != null && other.origin.equals(origin);
    }

    String shown() {
        return origin.replaceFirst("^https://", "");
    }
}
