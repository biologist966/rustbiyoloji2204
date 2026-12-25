package com.biologist966.cebimdekibiyolojirust;

import android.app.AlertDialog;
import android.app.KeyguardManager;
import android.app.NativeActivity;
import android.content.ActivityNotFoundException;
import android.content.BroadcastReceiver;
import android.content.ClipData;
import android.content.ClipboardManager;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.content.res.Configuration;
import android.graphics.Insets;
import android.media.AudioAttributes;
import android.media.AudioManager;
import android.media.MediaPlayer;
import android.media.SoundPool;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.os.PowerManager;
import android.os.Process;
import android.os.VibrationEffect;
import android.os.Vibrator;
import android.text.InputFilter;
import android.text.InputType;
import android.view.View;
import android.view.WindowInsets;
import android.view.WindowInsetsController;
import android.view.WindowManager;
import android.view.inputmethod.EditorInfo;
import android.widget.EditText;
import android.widget.FrameLayout;
import android.widget.Toast;
import android.window.OnBackInvokedDispatcher;

import java.io.File;

/**
 * Oyunun kendisi Rust'tadır (libcebimdeki.so). Bu sınıf yalnızca telefona özgü işleri yapar:
 * çentik payı, geri hareketi, ses, titreşim, yazma penceresi. Rust tarafı: src/telefon.rs.
 */
public class AnaEtkinlik extends NativeActivity {
    static {
        System.loadLibrary("cebimdeki");
    }

    private static final int EFEKT_SAYISI = 7;

    private static native void ekranBilgisi(int sol, int ust, int sag, int alt, float yazi);

    private static native void geri();

    private static native void durum(boolean onde);

    private static native void yaziGeldi(int kimlik, String metin);

    // Aşağıdaki alanlara yalnızca ana iş parçacığında dokunulur
    private SoundPool efektler;
    private final int[] efektNo = new int[EFEKT_SAYISI];
    private MediaPlayer muzik;
    private boolean onde;
    /** Pencere öne geçince odak aldı mı: kilit ekranının arkasında açılan uygulama almaz. */
    private boolean odaklandi;
    private boolean muzikAcik;
    private boolean odakVar;
    private float seviye;

    private final AudioManager.OnAudioFocusChangeListener odakDinle = degisim -> {
        odakVar = degisim == AudioManager.AUDIOFOCUS_GAIN || degisim == AudioManager.AUDIOFOCUS_LOSS_TRANSIENT_CAN_DUCK;
        muzikGuncelle();
    };

    /** Bazı telefonlar uygulamayı kilit ekranının arkasında da "önde" sayar; ekran ve kilit ayrıca dinlenir. */
    private final BroadcastReceiver ekranDinle = new BroadcastReceiver() {
        @Override
        public void onReceive(Context c, Intent i) {
            muzikGuncelle();
        }
    };

    @Override
    protected void onCreate(Bundle kayit) {
        super.onCreate(kayit);
        IntentFilter ekran = new IntentFilter(Intent.ACTION_SCREEN_OFF);
        ekran.addAction(Intent.ACTION_SCREEN_ON);
        ekran.addAction(Intent.ACTION_USER_PRESENT);
        registerReceiver(ekranDinle, ekran);
        setVolumeControlStream(AudioManager.STREAM_MUSIC);
        View kok = getWindow().getDecorView();
        if (Build.VERSION.SDK_INT >= 30) {
            getWindow().setDecorFitsSystemWindows(false);
            // Temadaki ayar NativeActivity'de yeni Android'e ulaşmıyor: açık zeminde koyu simge istenir
            WindowInsetsController cubuklar = getWindow().getInsetsController();
            if (cubuklar != null) {
                int koyu = WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS
                        | WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS;
                cubuklar.setSystemBarsAppearance(koyu, koyu);
            }
        } else {
            kok.setSystemUiVisibility(kok.getSystemUiVisibility() | View.SYSTEM_UI_FLAG_LAYOUT_STABLE
                    | View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN | View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION);
        }
        kok.setOnApplyWindowInsetsListener((v, pay) -> {
            payBildir(pay);
            return v.onApplyWindowInsets(pay);
        });
        if (Build.VERSION.SDK_INT >= 33) {
            getOnBackInvokedDispatcher().registerOnBackInvokedCallback(
                    OnBackInvokedDispatcher.PRIORITY_DEFAULT, AnaEtkinlik::geri);
        }
    }

    @SuppressWarnings("deprecation")
    private void payBildir(WindowInsets pay) {
        float yazi = getResources().getConfiguration().fontScale;
        if (Build.VERSION.SDK_INT >= 30) {
            Insets i = pay.getInsets(WindowInsets.Type.systemBars() | WindowInsets.Type.displayCutout());
            ekranBilgisi(i.left, i.top, i.right, i.bottom, yazi);
        } else {
            ekranBilgisi(pay.getSystemWindowInsetLeft(), pay.getSystemWindowInsetTop(),
                    pay.getSystemWindowInsetRight(), pay.getSystemWindowInsetBottom(), yazi);
        }
    }

    @Override
    public void onConfigurationChanged(Configuration yeni) {
        super.onConfigurationChanged(yeni);
        getWindow().getDecorView().requestApplyInsets();
    }

    @Override
    public void onBackPressed() {
        geri();
    }

    @Override
    protected void onResume() {
        super.onResume();
        onde = true;
        odaklandi = hasWindowFocus();
        durum(true);
        muzikGuncelle();
    }

    @Override
    public void onWindowFocusChanged(boolean odakta) {
        super.onWindowFocusChanged(odakta);
        // Odağın gitmesi (yazma penceresi, bildirim çubuğu) müziği kesmez; onu onPause keser
        if (odakta && !odaklandi) {
            odaklandi = true;
            muzikGuncelle();
        }
    }

    @Override
    protected void onPause() {
        onde = false;
        odaklandi = false;
        durum(false);
        muzikGuncelle();
        super.onPause();
    }

    @Override
    protected void onDestroy() {
        unregisterReceiver(ekranDinle);
        sesleriBirak();
        // Rust olay döngüsü süreç başına bir kez kurulabilir ve kapanmayı beklemez:
        // süreç bırakılırsa ekran donar. Ayar ve rekorlar değiştikleri an yazıldığı için kayıp olmaz.
        if (isChangingConfigurations()) {
            // Bildirimde sayılmayan bir ayar değişti, Android ekranı yeniden kuruyor: oyun kaybolmasın
            startActivity(new Intent(this, YenidenAc.class)
                    .putExtra(YenidenAc.SUREC, Process.myPid())
                    .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
        }
        Process.killProcess(Process.myPid());
        super.onDestroy();
    }

    private void sesleriBirak() {
        if (muzik != null) {
            muzik.release();
            muzik = null;
        }
        if (efektler != null) {
            efektler.release();
            efektler = null;
        }
        ((AudioManager) getSystemService(Context.AUDIO_SERVICE)).abandonAudioFocus(odakDinle);
    }

    /** Uygulama gerçekten önde, ekran açık ve telefon kilitsiz mi; değilse hiçbir ses çalmaz. */
    private boolean sesCikabilir() {
        PowerManager guc = (PowerManager) getSystemService(Context.POWER_SERVICE);
        KeyguardManager kilit = (KeyguardManager) getSystemService(Context.KEYGUARD_SERVICE);
        return onde && odaklandi && guc.isInteractive() && !kilit.isKeyguardLocked();
    }

    @SuppressWarnings("deprecation")
    private void muzikGuncelle() {
        if (muzik == null) return;
        AudioManager am = (AudioManager) getSystemService(Context.AUDIO_SERVICE);
        boolean istenen = muzikAcik && sesCikabilir();
        try {
            if (istenen && !odakVar && !muzik.isPlaying()) {
                odakVar = am.requestAudioFocus(odakDinle, AudioManager.STREAM_MUSIC, AudioManager.AUDIOFOCUS_GAIN)
                        == AudioManager.AUDIOFOCUS_REQUEST_GRANTED;
            } else if (!istenen && odakVar) {
                am.abandonAudioFocus(odakDinle);
                odakVar = false;
            }
            muzik.setVolume(seviye, seviye);
            boolean cal = istenen && odakVar;
            if (cal && !muzik.isPlaying()) muzik.start();
            if (!cal && muzik.isPlaying()) muzik.pause();
        } catch (IllegalStateException e) {
            // Oynatıcı bozuldu: susturulur, oyun müziksiz sürer
            muzik.release();
            muzik = null;
        }
    }

    // ---------- Rust'ın çağırdıkları ----------

    @SuppressWarnings("unused")
    public void seslerHazir(String klasor) {
        runOnUiThread(() -> {
            if (isDestroyed()) return;
            AudioAttributes tur = new AudioAttributes.Builder()
                    .setUsage(AudioAttributes.USAGE_GAME)
                    .setContentType(AudioAttributes.CONTENT_TYPE_SONIFICATION)
                    .build();
            efektler = new SoundPool.Builder().setMaxStreams(4).setAudioAttributes(tur).build();
            for (int i = 0; i < EFEKT_SAYISI; i++) {
                efektNo[i] = efektler.load(new File(klasor, i + ".wav").getPath(), 1);
            }
            MediaPlayer m = new MediaPlayer();
            try {
                m.setAudioAttributes(new AudioAttributes.Builder()
                        .setUsage(AudioAttributes.USAGE_GAME)
                        .setContentType(AudioAttributes.CONTENT_TYPE_MUSIC)
                        .build());
                m.setDataSource(new File(klasor, "muzik.wav").getPath());
                m.setLooping(true);
                m.setOnPreparedListener(hazir -> {
                    muzik = hazir;
                    muzikGuncelle();
                });
                m.prepareAsync();
            } catch (java.io.IOException | RuntimeException e) {
                m.release();
            }
        });
    }

    @SuppressWarnings("unused")
    public void muzik(boolean acik, float yeniSeviye) {
        runOnUiThread(() -> {
            muzikAcik = acik;
            seviye = yeniSeviye;
            muzikGuncelle();
        });
    }

    @SuppressWarnings("unused")
    public void efekt(int sira) {
        runOnUiThread(() -> {
            if (efektler != null && sesCikabilir()) efektler.play(efektNo[sira], 0.8f, 0.8f, 1, 0, 1f);
        });
    }

    @SuppressWarnings({"unused", "deprecation"})
    public void titret(int ms) {
        runOnUiThread(() -> {
            Vibrator v = (Vibrator) getSystemService(Context.VIBRATOR_SERVICE);
            if (v == null || !v.hasVibrator() || !onde) return;
            if (Build.VERSION.SDK_INT >= 26) {
                v.vibrate(VibrationEffect.createOneShot(ms, VibrationEffect.DEFAULT_AMPLITUDE));
            } else {
                v.vibrate(ms);
            }
        });
    }

    /** Yazma penceresi. {@code tur}, Rust'taki YaziTuru sırasıdır: satır, sayı, adres, uzun, gizli. */
    @SuppressWarnings("unused")
    public void yaziIste(int kimlik, String ad, String metin, int tur, int enCok) {
        runOnUiThread(() -> {
            if (isFinishing()) return;
            int[] girdi = {
                    InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_FLAG_CAP_SENTENCES,
                    InputType.TYPE_CLASS_NUMBER,
                    InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_URI,
                    InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_FLAG_CAP_SENTENCES | InputType.TYPE_TEXT_FLAG_MULTI_LINE,
                    InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_PASSWORD,
            };
            EditText kutu = new EditText(this);
            kutu.setInputType(girdi[tur]);
            kutu.setFilters(new InputFilter[]{new InputFilter.LengthFilter(enCok)});
            kutu.setImeOptions(EditorInfo.IME_ACTION_DONE | EditorInfo.IME_FLAG_NO_EXTRACT_UI);
            kutu.setText(metin);
            kutu.setSelection(kutu.length());
            FrameLayout cerceve = new FrameLayout(this);
            int bosluk = Math.round(20 * getResources().getDisplayMetrics().density);
            cerceve.setPadding(bosluk, bosluk / 2, bosluk, 0);
            cerceve.addView(kutu);
            AlertDialog pencere = new AlertDialog.Builder(this, android.R.style.Theme_DeviceDefault_Light_Dialog_Alert)
                    .setTitle(ad)
                    .setView(cerceve)
                    .setPositiveButton(R.string.tamam, (p, dugme) -> yaziGeldi(kimlik, kutu.getText().toString()))
                    .setNegativeButton(R.string.vazgec, null)
                    .create();
            // Klavyedeki "Bitti" de Tamam sayılır
            kutu.setOnEditorActionListener((v, eylem, tus) -> {
                if (eylem != EditorInfo.IME_ACTION_DONE) return false;
                yaziGeldi(kimlik, kutu.getText().toString());
                pencere.dismiss();
                return true;
            });
            if (pencere.getWindow() != null) {
                pencere.getWindow().setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_STATE_ALWAYS_VISIBLE);
            }
            pencere.show();
            kutu.requestFocus();
        });
    }

    @SuppressWarnings("unused")
    public void kopyala(String metin) {
        runOnUiThread(() -> {
            ClipboardManager pano = (ClipboardManager) getSystemService(CLIPBOARD_SERVICE);
            if (pano != null) pano.setPrimaryClip(ClipData.newPlainText(getString(R.string.app_name), metin));
        });
    }

    @SuppressWarnings("unused")
    public void baglantiAc(String adres) {
        runOnUiThread(() -> {
            try {
                startActivity(new Intent(Intent.ACTION_VIEW, Uri.parse(adres)));
            } catch (ActivityNotFoundException e) {
                Toast.makeText(this, R.string.tarayici_yok, Toast.LENGTH_LONG).show();
            }
        });
    }

    @SuppressWarnings("unused")
    public void ekranAcik(boolean acik) {
        runOnUiThread(() -> {
            if (acik) getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
            else getWindow().clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        });
    }

    @SuppressWarnings("unused")
    public void arkayaAl() {
        runOnUiThread(() -> moveTaskToBack(true));
    }

    @SuppressWarnings("unused")
    public void acilamadi() {
        runOnUiThread(() -> Toast.makeText(this, R.string.acilamadi, Toast.LENGTH_LONG).show());
    }
}
