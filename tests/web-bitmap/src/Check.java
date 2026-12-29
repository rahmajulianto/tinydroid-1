package id.tinydroid.bitmap;
import android.app.Activity;
import android.graphics.*;
import android.webkit.*;
import android.util.Log;
public class Check extends Activity {
    public void onCreate(android.os.Bundle state) {
        super.onCreate(state);
        if (new java.io.File("/data/data/id.tinydroid.other/app_webview/marker").exists()) throw new AssertionError("Foreign profile visible");
        WebView view = new WebView(this);
        setContentView(view);
        view.setWebViewClient(new WebViewClient() {
            public void onPageFinished(WebView v, String url) {
                v.postVisualStateCallback(1, new WebView.VisualStateCallback() {
                    public void onComplete(long id) {
                        v.postOnAnimation(() -> {
                            Bitmap b = Bitmap.createBitmap(v.getWidth(), v.getHeight(), Bitmap.Config.ARGB_8888);
                            v.draw(new Canvas(b));
                            if (b.getPixel(b.getWidth()/2, b.getHeight()/2) != 0xff18559f) throw new AssertionError("Wrong HTML color");
                            if (android.os.Build.VERSION.SDK_INT >= 29) {
                                Log.i("Pixels", view.getWebViewRenderProcess() == null ? "in-process" : "renderer handle present");
                            }
                            Log.i("Pixels", "HTML rendered");
                        });
                    }
                });
            }
        });
        view.loadData("<meta name='viewport' content='width=device-width'><body style='background:rgb(24,85,159);color:white'><h1>TinyDroid ARM64</h1></body>", "text/html", "UTF-8");
    }
}
