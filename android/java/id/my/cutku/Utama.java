package id.my.cutku;

import android.Manifest;
import android.app.NativeActivity;
import android.app.PendingIntent;
import android.content.ClipData;
import android.content.ClipboardManager;
import android.content.ContentResolver;
import android.content.ContentUris;
import android.content.ContentValues;
import android.content.Context;
import android.content.Intent;
import android.content.SharedPreferences;
import android.content.pm.ActivityInfo;
import android.content.pm.PackageInstaller;
import android.content.pm.PackageManager;
import android.database.Cursor;
import android.graphics.Insets;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.os.Process;
import android.provider.DocumentsContract;
import android.provider.MediaStore;
import android.provider.OpenableColumns;
import android.provider.Settings;
import android.security.keystore.KeyGenParameterSpec;
import android.security.keystore.KeyProperties;
import android.speech.tts.TextToSpeech;
import android.speech.tts.UtteranceProgressListener;
import android.speech.tts.Voice;
import android.text.Editable;
import android.text.InputType;
import android.text.Selection;
import android.util.Base64;
import android.view.KeyEvent;
import android.view.View;
import android.view.ViewGroup;
import android.view.WindowInsets;
import android.view.WindowInsetsController;
import android.view.WindowManager;
import android.view.inputmethod.BaseInputConnection;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputConnection;
import android.view.inputmethod.InputMethodManager;
import android.widget.Toast;
import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.InputStream;
import java.io.OutputStream;
import java.nio.charset.StandardCharsets;
import java.security.KeyStore;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Locale;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;
import javax.crypto.Cipher;
import javax.crypto.KeyGenerator;
import javax.crypto.SecretKey;
import javax.crypto.spec.GCMParameterSpec;

/** Jendela CutKu. Tampilan dan mesin editornya ada di pustaka Rust; kelas ini hanya mengurus hal milik Android. */
public class Utama extends NativeActivity {
    static {
        System.loadLibrary("cutku");
    }

    /** Kirim kabar ke Rust. */
    static native void kabar(String jenis, String isi);

    static volatile Utama kini;
    /** Tempat tampil di galeri ke alamat sebenarnya. */
    private static final HashMap<String, Uri> hasil = new HashMap<>();
    private Papan papan;
    private boolean banyak;
    private String jenis = "media";

    // ---------- Siklus hidup ----------

    @Override
    protected void onCreate(Bundle b) {
        kini = this;
        super.onCreate(b);
        papan = new Papan(this);
        addContentView(papan, new ViewGroup.LayoutParams(1, 1));
        View d = getWindow().getDecorView();
        if (Build.VERSION.SDK_INT >= 30) {
            getWindow().setDecorFitsSystemWindows(false);
        } else {
            d.setSystemUiVisibility(View.SYSTEM_UI_FLAG_LAYOUT_STABLE | View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN | View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION);
        }
        d.setOnApplyWindowInsetsListener((v, i) -> {
            if (Build.VERSION.SDK_INT >= 30) {
                Insets n = i.getInsets(WindowInsets.Type.systemBars() | WindowInsets.Type.displayCutout() | WindowInsets.Type.ime());
                kabar("tepi", n.left + "," + n.top + "," + n.right + "," + n.bottom);
            } else {
                kabar("tepi", i.getSystemWindowInsetLeft() + "," + i.getSystemWindowInsetTop() + "," + i.getSystemWindowInsetRight() + "," + i.getSystemWindowInsetBottom());
            }
            return i;
        });
    }

    @Override
    protected void onDestroy() {
        boolean selesai = isFinishing();
        super.onDestroy();
        if (selesai) {
            // Mesin Rust hanya bisa dimulai sekali per proses.
            Process.killProcess(Process.myPid());
        }
    }

    // ---------- Pintu dari Rust ----------

    /** Jawaban yang diawali "!" berarti gagal. Dipanggil dari utas mana saja. */
    static String minta(String perintah, String a, String b) {
        Utama u = kini;
        if (u == null) {
            return "!CutKu sedang ditutup";
        }
        try {
            switch (perintah) {
                case "tempat":
                    return u.getFilesDir().getPath() + "\n" + u.getApplicationInfo().nativeLibraryDir;
                case "pilih":
                    u.jenis = a;
                    u.banyak = !b.isEmpty();
                    u.runOnUiThread(u::izinLaluPilih);
                    return "";
                case "simpan":
                    return u.simpan(new File(a));
                case "buka":
                    return u.tampilkan(a, false, "");
                case "bagikan":
                    return u.tampilkan(a, true, b);
                case "jelajah":
                    u.startActivity(new Intent(Intent.ACTION_VIEW, Uri.parse(a)).addCategory(Intent.CATEGORY_BROWSABLE));
                    return "";
                case "papan":
                    u.runOnUiThread(() -> u.papan.tampil(!a.isEmpty()));
                    return "";
                case "salin":
                    u.getSystemService(ClipboardManager.class).setPrimaryClip(ClipData.newPlainText("CutKu", a));
                    return "";
                case "penuh":
                    u.runOnUiThread(() -> u.penuh(!a.isEmpty(), !b.isEmpty()));
                    return "";
                case "tema":
                    u.runOnUiThread(() -> u.tema(!a.isEmpty()));
                    return "";
                case "mikrofon":
                    if (u.checkSelfPermission(Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED) {
                        return "1";
                    }
                    u.runOnUiThread(() -> u.requestPermissions(new String[] {Manifest.permission.RECORD_AUDIO}, MIK));
                    return "0";
                case "sibuk":
                    u.runOnUiThread(() -> u.sibuk(!a.isEmpty()));
                    return "";
                case "keluar":
                    u.runOnUiThread(() -> u.moveTaskToBack(true));
                    return "";
                case "gagal":
                    u.runOnUiThread(() -> new android.app.AlertDialog.Builder(u).setMessage(a).setPositiveButton("Tutup", (d, w) -> u.finish()).setCancelable(false).show());
                    return "";
                case "kunci-simpan":
                    return u.kunciSimpan(a, b);
                case "kunci-baca":
                    return u.kunciBaca(a);
                case "kunci-hapus":
                    u.rahasia().edit().remove(a).commit();
                    return "";
                case "suara":
                    return u.daftarSuara();
                case "ucap":
                    return u.ucap(a.split("\n"), b);
                case "pasang":
                    return u.pasang(new File(a));
                default:
                    return "!Perintah tidak dikenal: " + perintah;
            }
        } catch (Exception e) {
            return "!" + (e.getMessage() == null ? e.toString() : e.getMessage());
        }
    }

    // ---------- Pilih file ----------

    private static final int IZIN = 1, PILIH = 2, MIK = 3, PASANG = 4;
    private File menunggu;

    private void izinLaluPilih() {
        String[] p = Build.VERSION.SDK_INT >= 33
                ? new String[] {Manifest.permission.READ_MEDIA_VIDEO, Manifest.permission.READ_MEDIA_IMAGES, Manifest.permission.READ_MEDIA_AUDIO}
                : new String[] {Manifest.permission.READ_EXTERNAL_STORAGE};
        SharedPreferences s = getSharedPreferences("aplikasi", MODE_PRIVATE);
        if (!jenis.equals("*/*") && checkSelfPermission(p[0]) != PackageManager.PERMISSION_GRANTED && !s.getBoolean("izin-ditanya", false)) {
            // Dengan izin ini video dibaca langsung dari galeri; tanpa izin, file disalin dulu.
            s.edit().putBoolean("izin-ditanya", true).apply();
            requestPermissions(p, IZIN);
        } else {
            pilih();
        }
    }

    private void pilih() {
        Intent i = new Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType("*/*");
        i.putExtra(Intent.EXTRA_ALLOW_MULTIPLE, banyak);
        if (jenis.equals("media")) {
            i.putExtra(Intent.EXTRA_MIME_TYPES, new String[] {"video/*", "image/*", "audio/*"});
        } else if (jenis.equals("foto")) {
            i.setType("image/*");
        }
        try {
            startActivityForResult(i, PILIH);
        } catch (Exception e) {
            kabar("gagal", "HP ini tidak punya aplikasi untuk memilih file");
        }
    }

    @Override
    public void onRequestPermissionsResult(int kode, String[] p, int[] r) {
        if (kode == IZIN) {
            pilih();
        } else if (kode == MIK) {
            kabar("mikrofon", r.length > 0 && r[0] == PackageManager.PERMISSION_GRANTED ? "1" : "0");
        }
    }

    @Override
    protected void onActivityResult(int kode, int r, Intent i) {
        if (kode == PASANG && menunggu != null) {
            File f = menunggu;
            menunggu = null;
            if (getPackageManager().canRequestPackageInstalls()) {
                new Thread(() -> {
                    try {
                        pasang(f);
                    } catch (Exception e) {
                        kabar("gagal", "Pembaruan tidak bisa dipasang: " + e.getMessage());
                    }
                }).start();
            } else {
                kabar("gagal", "Pembaruan belum dipasang karena CutKu belum diizinkan memasang aplikasi.");
            }
        }
        if (kode != PILIH) {
            return;
        }
        List<Uri> v = new ArrayList<>();
        if (r == RESULT_OK && i != null) {
            if (i.getClipData() != null) {
                for (int k = 0; k < i.getClipData().getItemCount(); k++) {
                    v.add(i.getClipData().getItemAt(k).getUri());
                }
            } else if (i.getData() != null) {
                v.add(i.getData());
            }
        }
        new Thread(() -> {
            StringBuilder s = new StringBuilder();
            for (Uri u : v) {
                try {
                    s.append(ambil(u)).append('\n');
                } catch (Exception e) {
                    kabar("gagal", "File tidak bisa dibuka: " + e.getMessage());
                }
            }
            kabar("terpilih", s.toString());
        }).start();
    }

    /** Lokasi file yang bisa dibaca FFmpeg: aslinya bila boleh, kalau tidak salinannya. */
    private String ambil(Uri u) throws Exception {
        String asli = lokasi(u);
        if (asli != null && !asli.contains("\n")) {
            try (FileInputStream f = new FileInputStream(asli)) {
                if (f.read() >= 0) {
                    return asli;
                }
            } catch (Exception e) {
                // Tidak diizinkan: disalin di bawah.
            }
        }
        String nama = "media";
        long besar = -1;
        try (Cursor c = getContentResolver().query(u, new String[] {OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE}, null, null, null)) {
            if (c != null && c.moveToFirst()) {
                nama = c.isNull(0) ? nama : c.getString(0);
                besar = c.isNull(1) ? -1 : c.getLong(1);
            }
        }
        nama = nama.replaceAll("[\\\\/:*?\"<>|\\p{Cntrl}]", "-");
        if (nama.startsWith(".")) {
            nama = "_" + nama;
        }
        File d = new File(getFilesDir(), "media");
        d.mkdirs();
        File f = new File(d, nama);
        for (int n = 2; f.exists() && f.length() != besar; n++) {
            f = new File(d, n + "-" + nama);
        }
        if (!f.exists()) {
            if (besar > 200_000_000L) {
                runOnUiThread(() -> Toast.makeText(this, "Menyalin file besar, tunggu sebentar…", Toast.LENGTH_LONG).show());
            }
            File t = new File(d, "salin-" + System.nanoTime() + ".tmp");
            try (InputStream in = getContentResolver().openInputStream(u); OutputStream o = new FileOutputStream(t)) {
                salin(in, o);
            } catch (Exception e) {
                t.delete();
                throw e;
            }
            t.renameTo(f);
        }
        return f.getPath();
    }

    private String lokasi(Uri u) {
        try {
            if (!DocumentsContract.isDocumentUri(this, u)) {
                return kolomData(u);
            }
            String[] id = DocumentsContract.getDocumentId(u).split(":", 2);
            switch (String.valueOf(u.getAuthority())) {
                case "com.android.externalstorage.documents":
                    return (id[0].equals("primary") ? "/storage/emulated/0/" : "/storage/" + id[0] + "/") + id[1];
                case "com.android.providers.media.documents":
                    Uri d = id[0].equals("image") ? MediaStore.Images.Media.EXTERNAL_CONTENT_URI
                            : id[0].equals("video") ? MediaStore.Video.Media.EXTERNAL_CONTENT_URI : MediaStore.Audio.Media.EXTERNAL_CONTENT_URI;
                    return kolomData(ContentUris.withAppendedId(d, Long.parseLong(id[1])));
                case "com.android.providers.downloads.documents":
                    if (id[0].equals("raw")) {
                        return id[1];
                    }
                    return id[0].equals("msf") ? kolomData(ContentUris.withAppendedId(MediaStore.Files.getContentUri("external"), Long.parseLong(id[1]))) : null;
                default:
                    return null;
            }
        } catch (Exception e) {
            return null;
        }
    }

    @SuppressWarnings("deprecation")
    private String kolomData(Uri u) {
        try (Cursor c = getContentResolver().query(u, new String[] {MediaStore.MediaColumns.DATA}, null, null, null)) {
            return c != null && c.moveToFirst() ? c.getString(0) : null;
        }
    }

    private static void salin(InputStream in, OutputStream o) throws Exception {
        byte[] b = new byte[1 << 20];
        for (int n; (n = in.read(b)) > 0;) {
            o.write(b, 0, n);
        }
    }

    // ---------- Simpan ke galeri ----------

    private String simpan(File f) throws Exception {
        String nama = f.getName(), ext = nama.substring(nama.lastIndexOf('.') + 1).toLowerCase(Locale.ROOT);
        Uri di = MediaStore.Downloads.EXTERNAL_CONTENT_URI;
        String folder = "Download/CutKu", mime = "application/octet-stream";
        if (ext.equals("mp4")) {
            di = MediaStore.Video.Media.EXTERNAL_CONTENT_URI;
            folder = "Movies/CutKu";
            mime = "video/mp4";
        } else if (ext.equals("png")) {
            di = MediaStore.Images.Media.EXTERNAL_CONTENT_URI;
            folder = "Pictures/CutKu";
            mime = "image/png";
        } else if (ext.equals("mov") || ext.equals("mkv") || ext.equals("webm")) {
            mime = ext.equals("mov") ? "video/quicktime" : ext.equals("mkv") ? "video/x-matroska" : "video/webm";
        } else if (ext.equals("gif")) {
            mime = "image/gif";
        } else if (ext.equals("mp3") || ext.equals("m4a") || ext.equals("wav") || ext.equals("flac")) {
            mime = ext.equals("mp3") ? "audio/mpeg" : ext.equals("m4a") ? "audio/mp4" : ext.equals("wav") ? "audio/x-wav" : "audio/flac";
        } else if (ext.equals("txt")) {
            mime = "text/plain";
        }
        ContentResolver r = getContentResolver();
        ContentValues v = new ContentValues();
        v.put(MediaStore.MediaColumns.DISPLAY_NAME, nama);
        v.put(MediaStore.MediaColumns.MIME_TYPE, mime);
        v.put(MediaStore.MediaColumns.RELATIVE_PATH, folder);
        v.put(MediaStore.MediaColumns.IS_PENDING, 1);
        Uri u = r.insert(di, v);
        if (u == null) {
            return "!Galeri menolak file ini";
        }
        try (InputStream in = new FileInputStream(f); OutputStream o = r.openOutputStream(u)) {
            salin(in, o);
        } catch (Exception e) {
            r.delete(u, null, null);
            throw e;
        }
        v.clear();
        v.put(MediaStore.MediaColumns.IS_PENDING, 0);
        r.update(u, v, null, null);
        try (Cursor c = r.query(u, new String[] {MediaStore.MediaColumns.DISPLAY_NAME}, null, null, null)) {
            if (c != null && c.moveToFirst()) {
                nama = c.getString(0);
            }
        }
        synchronized (hasil) {
            hasil.put(folder + "/" + nama, u);
        }
        return folder + "/" + nama;
    }

    private String tampilkan(String tempat, boolean bagikan, String paket) {
        Uri u;
        synchronized (hasil) {
            u = hasil.get(tempat);
        }
        if (u == null) {
            return "!Buka lewat galeri: " + tempat;
        }
        Intent i;
        if (bagikan) {
            i = new Intent(Intent.ACTION_SEND).setType(getContentResolver().getType(u)).putExtra(Intent.EXTRA_STREAM, u);
        } else {
            i = new Intent(Intent.ACTION_VIEW).setDataAndType(u, getContentResolver().getType(u));
        }
        i.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
        for (String n : paket.split(",")) {
            if (n.isEmpty()) {
                continue;
            }
            try {
                startActivity(new Intent(i).setPackage(n));
                return "";
            } catch (android.content.ActivityNotFoundException e) {
                // Aplikasinya tidak terpasang: coba yang berikutnya, lalu daftar pilihan.
            }
        }
        startActivity(Intent.createChooser(i, null));
        return "";
    }

    // ---------- Layar ----------

    private void sibuk(boolean ya) {
        Intent i = new Intent(this, Kerja.class);
        if (ya) {
            getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
            try {
                startForegroundService(i);
            } catch (Exception e) {
                // Tanpa layanan ini ekspor tetap berjalan selama CutKu terbuka.
            }
        } else {
            getWindow().clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
            stopService(i);
        }
    }

    private void penuh(boolean ya, boolean datar) {
        setRequestedOrientation(datar ? ActivityInfo.SCREEN_ORIENTATION_SENSOR_LANDSCAPE : ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED);
        WindowInsetsController c = Build.VERSION.SDK_INT >= 30 ? getWindow().getDecorView().getWindowInsetsController() : null;
        if (c != null) {
            c.setSystemBarsBehavior(WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE);
            if (ya) {
                c.hide(WindowInsets.Type.systemBars());
            } else {
                c.show(WindowInsets.Type.systemBars());
            }
        }
    }

    private void tema(boolean terang) {
        View d = getWindow().getDecorView();
        if (Build.VERSION.SDK_INT >= 30) {
            int m = WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS | WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS;
            if (d.getWindowInsetsController() != null) {
                d.getWindowInsetsController().setSystemBarsAppearance(terang ? m : 0, m);
            }
        } else {
            int m = View.SYSTEM_UI_FLAG_LIGHT_STATUS_BAR | View.SYSTEM_UI_FLAG_LIGHT_NAVIGATION_BAR;
            d.setSystemUiVisibility(terang ? d.getSystemUiVisibility() | m : d.getSystemUiVisibility() & ~m);
        }
    }

    // ---------- Papan ketik ----------

    /** Penerima ketikan tak terlihat: perubahan teksnya dikirim ke Rust sebagai "hapus N" lalu "ketik". */
    static class Papan extends View {
        private String lalu = "";

        Papan(Context c) {
            super(c);
            bisa(false);
        }

        /** Hanya bisa menerima fokus saat mengetik, supaya papan ketik tidak muncul sendiri. */
        private void bisa(boolean ya) {
            setFocusable(ya);
            setFocusableInTouchMode(ya);
        }

        void tampil(boolean ya) {
            InputMethodManager m = getContext().getSystemService(InputMethodManager.class);
            if (ya) {
                bisa(true);
                requestFocus();
                // Kursor mungkin pindah, jadi mulai dari catatan kosong.
                lalu = "";
                m.restartInput(this);
                m.showSoftInput(this, 0);
            } else {
                m.hideSoftInputFromWindow(getWindowToken(), 0);
                bisa(false);
            }
        }

        @Override
        public boolean onCheckIsTextEditor() {
            return true;
        }

        @Override
        public InputConnection onCreateInputConnection(EditorInfo e) {
            e.inputType = InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_FLAG_MULTI_LINE | InputType.TYPE_TEXT_FLAG_CAP_SENTENCES;
            e.imeOptions = EditorInfo.IME_FLAG_NO_FULLSCREEN | EditorInfo.IME_FLAG_NO_EXTRACT_UI | EditorInfo.IME_FLAG_NO_ENTER_ACTION;
            e.initialSelStart = 0;
            e.initialSelEnd = 0;
            lalu = "";
            return new BaseInputConnection(this, true) {
                private boolean kirim(boolean r) {
                    String s = getEditable().toString();
                    int n = 0;
                    while (n < s.length() && n < lalu.length() && s.charAt(n) == lalu.charAt(n)) {
                        n++;
                    }
                    if (n > 0 && Character.isHighSurrogate(s.charAt(n - 1))) {
                        n--;
                    }
                    int hapus = lalu.codePointCount(n, lalu.length());
                    if (hapus > 0) {
                        kabar("hapus", "" + hapus);
                    }
                    String baru = s.substring(n);
                    int i = 0;
                    for (int j; (j = baru.indexOf('\n', i)) >= 0; i = j + 1) {
                        if (j > i) {
                            kabar("ketik", baru.substring(i, j));
                        }
                        kabar("masuk", "");
                    }
                    if (i < baru.length()) {
                        kabar("ketik", baru.substring(i));
                    }
                    lalu = s;
                    return r;
                }

                @Override
                public boolean commitText(CharSequence t, int k) {
                    return kirim(super.commitText(t, k));
                }

                @Override
                public boolean setComposingText(CharSequence t, int k) {
                    return kirim(super.setComposingText(t, k));
                }

                @Override
                public boolean deleteSurroundingText(int a, int b) {
                    int ada = Math.max(Selection.getSelectionStart(getEditable()), 0);
                    if (a > ada) {
                        kabar("hapus", "" + (a - ada));
                    }
                    return kirim(super.deleteSurroundingText(a, b));
                }

                @Override
                public boolean sendKeyEvent(KeyEvent k) {
                    if (k.getAction() != KeyEvent.ACTION_DOWN) {
                        return true;
                    }
                    Editable e = getEditable();
                    if (k.getKeyCode() == KeyEvent.KEYCODE_DEL) {
                        if (e.length() == 0) {
                            kabar("hapus", "1");
                            return true;
                        }
                        e.delete(e.toString().offsetByCodePoints(e.length(), -1), e.length());
                        return kirim(true);
                    }
                    if (k.getKeyCode() == KeyEvent.KEYCODE_ENTER) {
                        return commitText("\n", 1);
                    }
                    int c = k.getUnicodeChar();
                    return c == 0 || commitText(new String(Character.toChars(c)), 1);
                }
            };
        }
    }

    // ---------- API key ----------

    private SharedPreferences rahasia() {
        return getSharedPreferences("rahasia", MODE_PRIVATE);
    }

    private static SecretKey kunci() throws Exception {
        KeyStore s = KeyStore.getInstance("AndroidKeyStore");
        s.load(null);
        if (!s.containsAlias("cutku")) {
            KeyGenerator g = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore");
            g.init(new KeyGenParameterSpec.Builder("cutku", KeyProperties.PURPOSE_ENCRYPT | KeyProperties.PURPOSE_DECRYPT)
                    .setBlockModes(KeyProperties.BLOCK_MODE_GCM).setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE).build());
            g.generateKey();
        }
        return (SecretKey) s.getKey("cutku", null);
    }

    private String kunciSimpan(String nama, String isi) throws Exception {
        Cipher c = Cipher.getInstance("AES/GCM/NoPadding");
        c.init(Cipher.ENCRYPT_MODE, kunci());
        byte[] d = c.doFinal(isi.getBytes(StandardCharsets.UTF_8));
        rahasia().edit().putString(nama, Base64.encodeToString(c.getIV(), Base64.NO_WRAP) + "." + Base64.encodeToString(d, Base64.NO_WRAP)).commit();
        return "";
    }

    private String kunciBaca(String nama) throws Exception {
        String s = rahasia().getString(nama, "");
        if (s.isEmpty()) {
            return "";
        }
        String[] p = s.split("\\.");
        Cipher c = Cipher.getInstance("AES/GCM/NoPadding");
        c.init(Cipher.DECRYPT_MODE, kunci(), new GCMParameterSpec(128, Base64.decode(p[0], 0)));
        return new String(c.doFinal(Base64.decode(p[1], 0)), StandardCharsets.UTF_8);
    }

    // ---------- Suara pembaca ----------

    private TextToSpeech tts;

    private synchronized TextToSpeech tts() throws Exception {
        if (tts == null) {
            CountDownLatch l = new CountDownLatch(1);
            int[] st = {TextToSpeech.ERROR};
            TextToSpeech t = new TextToSpeech(getApplicationContext(), s -> {
                st[0] = s;
                l.countDown();
            });
            if (!l.await(6, TimeUnit.SECONDS) || st[0] != TextToSpeech.SUCCESS) {
                t.shutdown();
                throw new Exception("HP ini tidak punya suara pembaca");
            }
            tts = t;
        }
        return tts;
    }

    private String daftarSuara() throws Exception {
        StringBuilder s = new StringBuilder();
        String sini = Locale.getDefault().getLanguage();
        for (Voice v : tts().getVoices()) {
            String b = v.getLocale().getLanguage();
            boolean pas = b.equals("id") || b.equals("in") || b.equals("en") || b.equals("jv") || b.equals("su") || b.equals("ms") || b.equals(sini);
            if (pas && !v.isNetworkConnectionRequired() && !v.getFeatures().contains(TextToSpeech.Engine.KEY_FEATURE_NOT_INSTALLED)) {
                s.append(v.getName()).append('\t').append(v.getLocale().toLanguageTag()).append('\n');
            }
        }
        return s.toString();
    }

    private String ucap(String[] a, String teks) throws Exception {
        TextToSpeech t = tts();
        for (Voice v : t.getVoices()) {
            if (v.getName().equals(a[1])) {
                t.setVoice(v);
            }
        }
        t.setSpeechRate(Float.parseFloat(a[2]));
        CountDownLatch l = new CountDownLatch(1);
        boolean[] ok = {false};
        t.setOnUtteranceProgressListener(new UtteranceProgressListener() {
            @Override
            public void onStart(String id) {}

            @Override
            public void onDone(String id) {
                ok[0] = true;
                l.countDown();
            }

            @Override
            public void onError(String id) {
                l.countDown();
            }
        });
        t.synthesizeToFile(teks, null, new File(a[0]), "ucap");
        return l.await(120, TimeUnit.SECONDS) && ok[0] ? "" : "!Suara HP tidak bisa dipakai";
    }

    // ---------- Pasang pembaruan ----------

    private String pasang(File f) throws Exception {
        if (!getPackageManager().canRequestPackageInstalls()) {
            // Pemasangan dilanjutkan begitu pengguna kembali dari layar izin.
            menunggu = f;
            startActivityForResult(new Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, Uri.parse("package:" + getPackageName())), PASANG);
            return "";
        }
        PackageInstaller p = getPackageManager().getPackageInstaller();
        PackageInstaller.SessionParams s = new PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL);
        // Hanya boleh menggantikan CutKu sendiri; Android juga menolak tanda tangan yang berbeda.
        s.setAppPackageName(getPackageName());
        s.setSize(f.length());
        // Setelah CutKu pernah memasang dirinya sendiri, Android tidak perlu bertanya lagi.
        if (Build.VERSION.SDK_INT >= 31) s.setRequireUserAction(PackageInstaller.SessionParams.USER_ACTION_NOT_REQUIRED);
        int id = p.createSession(s);
        try (PackageInstaller.Session x = p.openSession(id)) {
            try (InputStream in = new FileInputStream(f); OutputStream o = x.openWrite("cutku.apk", 0, f.length())) {
                salin(in, o);
                x.fsync(o);
            }
            int m = Build.VERSION.SDK_INT >= 31 ? PendingIntent.FLAG_MUTABLE : 0;
            x.commit(PendingIntent.getBroadcast(this, id, new Intent(this, Pasang.class), m | PendingIntent.FLAG_UPDATE_CURRENT).getIntentSender());
        }
        return "";
    }
}
