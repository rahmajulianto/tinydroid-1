package id.tinydroid.host;

import android.app.Activity;
import android.content.ActivityNotFoundException;
import android.content.Intent;
import android.net.ConnectivityManager;
import android.net.LinkProperties;
import android.net.Network;
import android.net.Uri;
import android.os.Bundle;
import android.system.Os;
import android.util.DisplayMetrics;
import android.view.WindowManager;
import android.webkit.ValueCallback;
import android.webkit.WebChromeClient;
import android.webkit.WebResourceRequest;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import android.widget.TextView;
import java.io.BufferedReader;
import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStreamReader;
import java.io.OutputStream;
import java.net.Inet4Address;
import java.net.InetAddress;
import java.net.ServerSocket;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.security.SecureRandom;
import java.util.ArrayDeque;
import java.util.Locale;
import java.util.TimeZone;
import java.util.zip.ZipEntry;
import java.util.zip.ZipInputStream;

/** Starts the host program (lib/ABI/libtinydroid.so, an executable) with --serve, and shows its page. */
public class Main extends Activity {
    private static final int PICK = 1;
    private WebView web;
    private TextView text;
    private ValueCallback<Uri[]> picked;
    private volatile Process host;
    private volatile boolean over;
    private ConnectivityManager net;
    private final ConnectivityManager.NetworkCallback names = new ConnectivityManager.NetworkCallback() {
        @Override public void onLinkPropertiesChanged(Network n, LinkProperties l) { names(l); }
    };

    @Override protected void onCreate(Bundle b) {
        super.onCreate(b);
        getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        text = new TextView(this);
        text.setTextColor(0xffffffff);
        text.setPadding(48, 96, 48, 48);
        text.setTextIsSelectable(true);
        text.setText(R.string.prepare);
        setContentView(text);
        net = getSystemService(ConnectivityManager.class);
        names(net.getLinkProperties(net.getActiveNetwork()));
        net.registerDefaultNetworkCallback(names);
        DisplayMetrics m = getResources().getDisplayMetrics();
        new Thread(() -> {
            try { run(m); } catch (Exception e) { say(e.toString()); }
        }).start();
    }

    /** The name servers of the network, in the words of resolv.conf: the host reads the file for each question. */
    private void names(LinkProperties l) {
        StringBuilder s = new StringBuilder();
        if (l != null) for (InetAddress a : l.getDnsServers()) if (a instanceof Inet4Address) s.append("nameserver ").append(a.getHostAddress()).append('\n');
        try { Files.write(new File(getFilesDir(), "resolv.conf").toPath(), s.toString().getBytes(StandardCharsets.UTF_8)); } catch (IOException e) { say(e.toString()); }
    }

    private void run(DisplayMetrics m) throws Exception {
        File image = image(), data = new File(getFilesDir(), "storage");
        data.mkdirs();
        seed();
        int port;
        try (ServerSocket s = new ServerSocket(0)) { port = s.getLocalPort(); }
        byte[] r = new byte[16];
        new SecureRandom().nextBytes(r);
        StringBuilder key = new StringBuilder();
        for (byte x : r) key.append(String.format(Locale.ROOT, "%02x", x));
        // as tall as what serve.html leaves of the screen: 76 dp are buttons and the line below them
        int w = Math.min(m.widthPixels, m.heightPixels), h = Math.max(m.widthPixels, m.heightPixels) - Math.round(76 * m.density);
        // Keep the same dp layout while reducing software raster and WebView upload cost.
        int width = Math.min(w, 480) & ~1;
        // ponytail: 200 MB, as nothing is packed on Android yet (page.rs, prepare) and the usual 50 would have apps give things back all the time; less when it is
        ProcessBuilder p = new ProcessBuilder(getApplicationInfo().nativeLibraryDir + "/libtinydroid.so", "--serve", "" + port, "--net", "--no-adb", "--no-stats", "--budget", "200",
            "--sys", image.getPath(), "--data", data.getPath(), "--size", width + "x" + (h * width / w & ~1), "--dpi", "" + Math.round(160 * m.density * width / w), "--locale", Locale.getDefault().toLanguageTag());
        p.environment().put("TINYDROID_KEY", key.toString());
        p.environment().put("TINYDROID_DNS", getFilesDir() + "/resolv.conf");
        p.environment().put("TZ", TimeZone.getDefault().getID());
        p.environment().put("HOME", getFilesDir().getPath());
        p.environment().put("TMPDIR", getCacheDir().getPath());
        p.directory(getFilesDir()).redirectErrorStream(true);
        Process q = p.start();
        host = q;
        if (over) { q.destroy(); return; }
        String url = "http://localhost:" + port + "/";
        boolean ready = false;
        // Guest output may contain account data. Never forward it to logcat or the exit screen in Nik.
        ArrayDeque<String> last = getPackageName().equals("id.tinydroid.host.nik") ? null : new ArrayDeque<>();
        try (BufferedReader in = new BufferedReader(new InputStreamReader(q.getInputStream(), StandardCharsets.UTF_8))) {
            for (String l; (l = in.readLine()) != null; ) {
                if (!ready && l.equals(url)) {
                    ready = true;
                    runOnUiThread(() -> show(url + "?" + key));
                }
                if (last == null) continue;
                android.util.Log.i("tinydroid", l);
                last.push(l);
                if (last.size() > 40) last.removeLast();
            }
        } catch (IOException e) { /* destroy() closes the pipe */ }
        say(getString(R.string.ended, q.waitFor()) + (last == null ? "" : "\n\n" + String.join("\n", last)));
    }

    private void say(String s) {
        runOnUiThread(() -> {
            if (over) return;
            if (web != null) { setContentView(text); web.destroy(); web = null; }
            text.setText(s);
        });
    }

    // First install only. The guest installer checks package conflicts and signatures.
    private void seed() throws IOException {
        File apps = new File(getFilesDir().getCanonicalFile(), "storage/data/app");
        for (String name : getAssets().list("guest")) {
            File done = new File(getFilesDir(), name + ".done");
            if (done.exists()) continue;
            if (!apps.getCanonicalFile().equals(apps)) throw new IOException("Invalid guest app directory");
            if (!apps.mkdirs() && !apps.isDirectory()) throw new IOException("Missing guest app directory");
            File dest = new File(apps, name);
            if (!dest.exists()) {
                File tmp = File.createTempFile("guest", ".part", getFilesDir());
                try (java.io.InputStream in = getAssets().open("guest/" + name); OutputStream out = new FileOutputStream(tmp)) {
                    byte[] buf = new byte[65536];
                    for (int n; (n = in.read(buf)) > 0;) out.write(buf, 0, n);
                } catch (IOException e) { tmp.delete(); throw e; }
                try { Files.move(tmp.toPath(), dest.toPath()); } finally { tmp.delete(); }
            }
            done.createNewFile();
        }
    }

    /** The system image, unpacked once for each version of this app. */
    private File image() throws Exception {
        File d = new File(getFilesDir(), "image"), done = new File(getFilesDir(), "image.done");
        String v = "" + getPackageManager().getPackageInfo(getPackageName(), 0).lastUpdateTime;
        if (done.exists() && new String(Files.readAllBytes(done.toPath()), StandardCharsets.UTF_8).equals(v)) return d;
        done.delete();
        delete(d);
        byte[] b = new byte[1 << 16];
        try (ZipInputStream z = new ZipInputStream(getAssets().open("image.zip"))) {
            for (ZipEntry e; (e = z.getNextEntry()) != null; ) {
                if (e.isDirectory()) continue;
                File f = new File(d, e.getName());
                f.getParentFile().mkdirs();
                try (OutputStream o = new FileOutputStream(f)) { for (int n; (n = z.read(b)) > 0; ) o.write(b, 0, n); }
            }
        }
        // "/path<TAB>target", as tools/dev/winimage.sh writes it: ZipInputStream knows no symbolic links
        for (String l : Files.readAllLines(new File(d, "links.txt").toPath())) {
            String[] x = l.split("\t");
            File f = new File(d, x[0]);
            f.getParentFile().mkdirs();
            Os.symlink(x[1], f.getPath());
        }
        Files.write(done.toPath(), v.getBytes(StandardCharsets.UTF_8));
        return d;
    }

    private static void delete(File f) {
        File[] l = Files.isSymbolicLink(f.toPath()) ? null : f.listFiles();
        if (l != null) for (File x : l) delete(x);
        f.delete();
    }

    private void show(String url) {
        if (over || !host.isAlive()) return;
        web = new WebView(this);
        web.setBackgroundColor(0xff0b2a6f);
        web.getSettings().setJavaScriptEnabled(true);
        web.getSettings().setJavaScriptCanOpenWindowsAutomatically(true);
        web.setWebViewClient(new WebViewClient() {
            // the page asks before it opens an address for an app; that one belongs in the browser
            @Override public boolean shouldOverrideUrlLoading(WebView v, WebResourceRequest r) {
                if (r.getUrl().toString().equals(url)) return false;
                try { startActivity(new Intent(Intent.ACTION_VIEW, r.getUrl()).addCategory(Intent.CATEGORY_BROWSABLE)); } catch (ActivityNotFoundException e) { /* no browser */ }
                return true;
            }
        });
        web.setWebChromeClient(new WebChromeClient() {
            @Override public boolean onShowFileChooser(WebView v, ValueCallback<Uri[]> c, FileChooserParams p) {
                if (picked != null) picked.onReceiveValue(null);
                picked = c;
                try { startActivityForResult(new Intent(Intent.ACTION_GET_CONTENT).addCategory(Intent.CATEGORY_OPENABLE).setType("*/*").putExtra(Intent.EXTRA_ALLOW_MULTIPLE, true), PICK); }
                catch (ActivityNotFoundException e) { picked = null; return false; }
                return true;
            }
        });
        setContentView(web);
        web.requestFocus();
        web.loadUrl(url);
    }

    @Override protected void onActivityResult(int q, int r, Intent i) {
        if (q != PICK || picked == null) return;
        Uri[] u = null;
        if (r == RESULT_OK && i != null) {
            if (i.getClipData() != null) { u = new Uri[i.getClipData().getItemCount()]; for (int n = 0; n < u.length; n++) u[n] = i.getClipData().getItemAt(n).getUri(); }
            else if (i.getData() != null) u = new Uri[] { i.getData() };
        }
        picked.onReceiveValue(u);
        picked = null;
    }

    /** Back is a key of the guest; whoever wants to leave goes home. */
    @Override public void onBackPressed() { if (web != null) web.evaluateJavascript("key(4)", null); else super.onBackPressed(); }

    @Override protected void onDestroy() {
        over = true;
        net.unregisterNetworkCallback(names);
        if (host != null) host.destroy();
        if (web != null) web.destroy();
        super.onDestroy();
    }
}
