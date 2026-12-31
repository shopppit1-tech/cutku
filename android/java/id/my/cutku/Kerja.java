package id.my.cutku;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Service;
import android.content.Intent;
import android.content.pm.ServiceInfo;
import android.os.IBinder;

/** Menjaga ekspor dan cloud tetap berjalan saat pengguna membuka aplikasi lain. */
public class Kerja extends Service {
    @Override
    public int onStartCommand(Intent i, int f, int id) {
        getSystemService(NotificationManager.class).createNotificationChannel(new NotificationChannel("ekspor", "Ekspor dan cloud", NotificationManager.IMPORTANCE_LOW));
        PendingIntent buka = PendingIntent.getActivity(this, 0, new Intent(this, Utama.class), PendingIntent.FLAG_IMMUTABLE);
        Notification n = new Notification.Builder(this, "ekspor").setSmallIcon(android.R.drawable.stat_sys_upload).setContentTitle("CutKu sedang bekerja").setContentIntent(buka).setOngoing(true).build();
        startForeground(1, n, ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC);
        return START_NOT_STICKY;
    }

    @Override
    public IBinder onBind(Intent i) {
        return null;
    }
}
