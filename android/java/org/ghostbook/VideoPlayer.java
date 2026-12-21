package org.ghostbook;

import android.app.Activity;
import android.app.Dialog;
import android.graphics.Color;
import android.net.Uri;
import android.view.ViewGroup;
import android.view.Window;
import android.webkit.WebChromeClient;
import android.webkit.WebResourceRequest;
import android.webkit.WebSettings;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import android.widget.Button;
import android.widget.LinearLayout;
import android.widget.MediaController;
import android.widget.TextView;
import android.widget.VideoView;
import android.widget.FrameLayout;

/** A player dialog hosted by Ghostbook's NativeActivity, always created on the UI thread. */
public final class VideoPlayer {
    private VideoPlayer() {}

    private static FrameLayout inlineContainer;
    private static WebView inlineWeb;
    private static VideoView inlineVideo;

    private static void clearInline(Activity activity) {
        if (inlineVideo != null) { inlineVideo.stopPlayback(); inlineVideo = null; }
        if (inlineContainer != null) {
            ViewGroup parent = (ViewGroup) inlineContainer.getParent();
            if (parent != null) parent.removeView(inlineContainer);
            inlineContainer.removeAllViews();
            inlineContainer = null;
        }
        if (inlineWeb != null) { inlineWeb.stopLoading(); inlineWeb.destroy(); inlineWeb = null; }
    }

    public static void closeInline(Activity activity) { activity.runOnUiThread(() -> clearInline(activity)); }

    public static void moveInline(Activity activity, int x, int y, int width, int height, boolean visible) {
        activity.runOnUiThread(() -> {
            if (inlineContainer == null) return;
            inlineContainer.setVisibility(visible ? android.view.View.VISIBLE : android.view.View.INVISIBLE);
            if (!visible) return;
            FrameLayout.LayoutParams params = new FrameLayout.LayoutParams(Math.max(1,width),Math.max(1,height));
            params.leftMargin=x; params.topMargin=y;
            inlineContainer.setLayoutParams(params);
        });
    }

    public static void openInline(Activity activity, String videoUrl, boolean direct, int x, int y, int width, int height) {
        activity.runOnUiThread(() -> {
            if (activity.isFinishing()) return;
            clearInline(activity);
            FrameLayout content = activity.findViewById(android.R.id.content);
            FrameLayout container = new FrameLayout(activity);
            inlineContainer=container;
            container.setBackgroundColor(Color.BLACK);
            FrameLayout.LayoutParams params=new FrameLayout.LayoutParams(Math.max(1,width),Math.max(1,height));
            params.leftMargin=x; params.topMargin=y;
            content.addView(container,params);
            if (direct) {
                VideoView video=new VideoView(activity); inlineVideo=video;
                MediaController controller=new MediaController(activity); controller.setAnchorView(video); video.setMediaController(controller);
                container.addView(video,new FrameLayout.LayoutParams(-1,-1));
                video.setVideoURI(Uri.parse(videoUrl)); video.start();
            } else {
                WebView web=new WebView(activity); inlineWeb=web;
                WebSettings settings=web.getSettings(); settings.setJavaScriptEnabled(true); settings.setDomStorageEnabled(true);
                settings.setAllowFileAccess(false); settings.setAllowContentAccess(false); settings.setMediaPlaybackRequiresUserGesture(false);
                web.setWebChromeClient(new WebChromeClient());
                web.setWebViewClient(new WebViewClient() {
                    @Override public boolean shouldOverrideUrlLoading(WebView view, WebResourceRequest request) {
                        String h=request.getUrl().getHost();
                        return h == null || !(h.equals("facebook.com") || h.endsWith(".facebook.com") || h.equals("fbcdn.net") || h.endsWith(".fbcdn.net"));
                    }
                });
                container.addView(web,new FrameLayout.LayoutParams(-1,-1));
                String embed=new Uri.Builder().scheme("https").authority("www.facebook.com").path("/plugins/video.php")
                        .appendQueryParameter("href",videoUrl).appendQueryParameter("show_text","false").appendQueryParameter("autoplay","true").build().toString();
                web.loadUrl(embed);
            }
            Button close=new Button(activity); close.setText("X"); close.setContentDescription("Close video");
            FrameLayout.LayoutParams closeParams=new FrameLayout.LayoutParams(64,64,android.view.Gravity.TOP | android.view.Gravity.RIGHT);
            container.addView(close,closeParams); close.setOnClickListener(v -> clearInline(activity));
        });
    }

    public static void open(Activity activity, String videoUrl, boolean direct) {
        activity.runOnUiThread(() -> {
            if (activity.isFinishing()) return;
            Dialog dialog = new Dialog(activity);
            dialog.requestWindowFeature(Window.FEATURE_NO_TITLE);
            LinearLayout layout = new LinearLayout(activity);
            layout.setOrientation(LinearLayout.VERTICAL);
            layout.setBackgroundColor(Color.rgb(22, 22, 25));
            TextView info = new TextView(activity);
            info.setTextColor(Color.WHITE);
            info.setPadding(16, 12, 16, 12);
            info.setText("Facebook video");
            layout.addView(info);
            if (direct) {
                VideoView video = new VideoView(activity);
                MediaController controller = new MediaController(activity);
                controller.setAnchorView(video);
                video.setMediaController(controller);
                video.setVideoURI(Uri.parse(videoUrl));
                video.setOnErrorListener((mp, what, extra) -> {
                    info.setText("Facebook did not provide a playable video stream.");
                    return true;
                });
                layout.addView(video, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1));
                dialog.setOnDismissListener(ignored -> video.stopPlayback());
                video.start();
            } else {
                WebView web = new WebView(activity);
                WebSettings settings = web.getSettings();
                settings.setJavaScriptEnabled(true);
                settings.setDomStorageEnabled(true);
                settings.setAllowFileAccess(false);
                settings.setAllowContentAccess(false);
                settings.setMediaPlaybackRequiresUserGesture(true);
                web.setWebChromeClient(new WebChromeClient());
                web.setWebViewClient(new WebViewClient() {
                    @Override public boolean shouldOverrideUrlLoading(WebView view, WebResourceRequest request) {
                        Uri uri = request.getUrl();
                        String h = uri.getHost();
                        return h == null || !(h.equals("facebook.com") || h.endsWith(".facebook.com") || h.equals("fbcdn.net") || h.endsWith(".fbcdn.net"));
                    }
                });
                String embed = new Uri.Builder().scheme("https").authority("www.facebook.com")
                        .path("/plugins/video.php").appendQueryParameter("href", videoUrl)
                        .appendQueryParameter("show_text", "false").build().toString();
                layout.addView(web, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1));
                dialog.setOnDismissListener(ignored -> { web.stopLoading(); web.loadUrl("about:blank"); web.destroy(); });
                web.loadUrl(embed);
            }
            Button close = new Button(activity);
            close.setText("Close");
            close.setOnClickListener(v -> dialog.dismiss());
            layout.addView(close);
            dialog.setContentView(layout);
            dialog.show();
            if (dialog.getWindow() != null) dialog.getWindow().setLayout(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT);
        });
    }
}
