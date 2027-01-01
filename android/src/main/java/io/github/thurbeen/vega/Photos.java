package io.github.thurbeen.vega;

import android.content.ContentProvider;
import android.content.ContentValues;
import android.content.Context;
import android.database.Cursor;
import android.database.MatrixCursor;
import android.net.Uri;
import android.os.ParcelFileDescriptor;
import android.provider.OpenableColumns;
import java.io.File;
import java.io.FileNotFoundException;

public final class Photos extends ContentProvider {
    private static final String NAME = "photo-\\d+\\.jpg";

    static Uri next(Context app) {
        String name = "photo-" + System.currentTimeMillis() + ".jpg";
        return new Uri.Builder().scheme("content").authority(app.getPackageName() + ".photos").path(name).build();
    }

    static boolean isTaken(Context app, Uri photo) {
        return photo != null && new File(folder(app), photo.getLastPathSegment()).length() > 0;
    }

    static void forget(Context app) {
        File[] old = folder(app).listFiles();
        for (File photo : old == null ? new File[0] : old) {
            photo.delete();
        }
    }

    private static File folder(Context app) {
        return new File(app.getCacheDir(), "photos");
    }

    private File file(Uri photo) throws FileNotFoundException {
        String name = photo.getLastPathSegment();
        if (name == null || !name.matches(NAME)) {
            throw new FileNotFoundException();
        }
        return new File(folder(getContext()), name);
    }

    @Override
    public boolean onCreate() {
        return true;
    }

    @Override
    public ParcelFileDescriptor openFile(Uri photo, String mode) throws FileNotFoundException {
        File file = file(photo);
        file.getParentFile().mkdirs();
        return ParcelFileDescriptor.open(file, ParcelFileDescriptor.parseMode(mode));
    }

    @Override
    public String getType(Uri photo) {
        return "image/jpeg";
    }

    @Override
    public Cursor query(Uri photo, String[] columns, String where, String[] with, String order) {
        MatrixCursor told = new MatrixCursor(new String[] {OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE});
        try {
            File file = file(photo);
            told.addRow(new Object[] {file.getName(), file.length()});
        } catch (FileNotFoundException noPhoto) {
            return told;
        }
        return told;
    }

    @Override
    public Uri insert(Uri photo, ContentValues values) {
        throw new UnsupportedOperationException();
    }

    @Override
    public int delete(Uri photo, String where, String[] with) {
        throw new UnsupportedOperationException();
    }

    @Override
    public int update(Uri photo, ContentValues values, String where, String[] with) {
        throw new UnsupportedOperationException();
    }
}
