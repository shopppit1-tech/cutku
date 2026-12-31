package id.my.cutku;

import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageInstaller;

/** Kabar dari pemasang aplikasi Android. */
public class Pasang extends BroadcastReceiver {
    @Override
    @SuppressWarnings("deprecation")
    public void onReceive(Context c, Intent i) {
        int s = i.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE);
        if (s == PackageInstaller.STATUS_PENDING_USER_ACTION) {
            Intent tanya = i.getParcelableExtra(Intent.EXTRA_INTENT);
            if (tanya != null) {
                Utama u = Utama.kini;
                (u == null ? c : u).startActivity(u == null ? tanya.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK) : tanya);
            }
        } else if (s == PackageInstaller.STATUS_FAILURE_ABORTED) {
            Utama.kabar("gagal", "Pemasangan pembaruan dibatalkan");
        } else if (s != PackageInstaller.STATUS_SUCCESS) {
            Utama.kabar("gagal", "Pembaruan tidak bisa dipasang: " + i.getStringExtra(PackageInstaller.EXTRA_STATUS_MESSAGE));
        }
    }
}
