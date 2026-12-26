package dev.jeg.mobile;

import android.content.Intent;
import android.content.res.Configuration;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.os.ResultReceiver;
import org.json.*;

/** Preview owns its own GPUI process and subscribes to the same files as the workbench. */
public final class PreviewActivity extends dev.gpui.mobile.GpuiInputActivity {
    private Appearance appearance;
    private CommandPalette palette;
    private static native void themeChanged(String json);
    private static native void reloadView();

    @Override protected void onCreate(Bundle state) {
        super.onCreate(state);
        appearance=new Appearance(this,p->{
            themeChanged(p.json);
            if(palette!=null) palette.restyle(p);
        });
    }

    private static native void scriptResult(String json);
    private final Handler scripts=new Handler(Looper.getMainLooper());
    private Runnable subscription;
    private boolean visible;
    private Runnable pending;

    // Called by the preview runtime. Workbench owns the connection and the
    // immutable screen identity. Never give preview code the device grant.
    public void runScript(String name,String options) {
        scripts.post(()->{
            if(isDestroyed() || isFinishing()) return;
            if(subscription!=null) scripts.removeCallbacks(subscription);
            subscription=null;
            if(name.isEmpty()) return;
            try {
                JSONObject args=new JSONObject(options);
                String input=args.getString("input");
                int interval=args.getInt("interval");
                ResultReceiver host=getIntent().getParcelableExtra("scripts");
                if(host==null) { report(name,"Connect over paired LAN to run scripts."); return; }
                subscription=new Runnable() {
                    @Override public void run() {
                        if(!visible || this!=subscription) return;
                        if(pending!=null) return;
                        pending=this;
                        Runnable current=this;
                        Bundle request=new Bundle();
                        request.putString("script",name);
                        request.putString("input",input);
                        request.putParcelable("reply",new ResultReceiver(scripts) {
                            @Override protected void onReceiveResult(int ignored,Bundle data) {
                                pending=null;
                                if(isDestroyed()) return;
                                if(subscription!=current) {
                                    if(visible && subscription!=null) subscription.run();
                                    return;
                                }
                                if(interval==0) subscription=null;
                                else if(visible) scripts.postDelayed(current,interval*1000L);
                                if(data.containsKey("error")) { report(name,data.getString("error")); return; }
                                try {
                                    int code=data.getInt("code",-1);
                                    scriptResult(new JSONObject().put("script",name).put("ok",code==0)
                                        .put("code",code).put("stdout",data.getString("stdout"))
                                        .put("stderr",data.getString("stderr")).toString());
                                } catch(JSONException e) { report(name,e.getMessage()); }
                            }
                        });
                        host.send(0,request);
                    }
                };
                if(visible) subscription.run();
            } catch(JSONException e) { report(name,"Invalid script request"); }
        });
    }

    private void report(String name,String error) {
        try {
            scriptResult(new JSONObject().put("script",name).put("ok",false).put("error",error).toString());
        } catch(JSONException ignored) {}
    }

    @Override protected void onStart() {
        super.onStart();
        visible=true;
        if(subscription!=null) subscription.run();
    }

    @Override protected void onStop() {
        visible=false;
        if(subscription!=null) scripts.removeCallbacks(subscription);
        super.onStop();
    }

    public void proposeMessage(String thread,String text) {
        runOnUiThread(()->{
            if(isFinishing() || isDestroyed() || text.length()>4096 || thread.length()>128) return;
            setResult(RESULT_FIRST_USER,new Intent().putExtra("thread",thread).putExtra("text",text));
            finish();
        });
    }

    public void showThemePicker() {
        runOnUiThread(()->{ if(appearance!=null) appearance.show(); });
    }

    // The NativeActivity receives touch events through GPUI's input queue.
    public void showCommandPalette() {
        runOnUiThread(()->{
            if(appearance==null || palette!=null || isFinishing() || isDestroyed()) return;
            Commands commands=new Commands();
            appearance.commands(commands);
            if(!getIntent().getBooleanExtra("mod",false)) commands.add("Editor: Edit view.js","source quickjs code",()->{ setResult(RESULT_OK); finish(); });
            commands.add("Preview: Reload screen","run refresh gpui",()->{ runScript("","{}"); reloadView(); });
            commands.add("Terminal: Return to shell","close preview back",this::finish);
            palette=new CommandPalette(this,commands,appearance.active);
            palette.setOnDismissListener(d->palette=null);
            palette.show();
        });
    }

    @Override public void onConfigurationChanged(Configuration next) {
        super.onConfigurationChanged(next);
        if(appearance!=null) appearance.configurationChanged();
    }

    @Override protected void onActivityResult(int request,int result,Intent data) {
        super.onActivityResult(request,result,data);
        if(request==Appearance.IMPORT && result==RESULT_OK) appearance.imported(data);
    }

    @Override protected void onDestroy() {
        if(palette!=null) palette.dismiss();
        if(appearance!=null) appearance.close();
        super.onDestroy();
    }
}
