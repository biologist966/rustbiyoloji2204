package com.biologist966.cebimdekibiyolojirust;

import android.app.Activity;
import android.content.Intent;
import android.os.Bundle;
import android.os.Process;

/**
 * Oyunu temiz bir süreçte yeniden açar. Ayrı süreçte çalışır: önce eski süreci kapatır, sonra oyunu başlatır.
 */
public final class YenidenAc extends Activity {
    static final String SUREC = "surec";

    @Override
    protected void onCreate(Bundle kayitli) {
        super.onCreate(kayitli);
        int eski = getIntent().getIntExtra(SUREC, 0);
        if (eski > 0 && eski != Process.myPid()) {
            Process.killProcess(eski);
        }
        startActivity(new Intent(this, AnaEtkinlik.class)
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_CLEAR_TASK));
        finish();
        Runtime.getRuntime().exit(0);
    }
}
