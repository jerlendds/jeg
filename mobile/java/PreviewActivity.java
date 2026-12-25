package dev.jeg.mobile;

import android.content.Intent;
import android.content.res.Configuration;
import android.os.Bundle;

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
            commands.add("Preview: Reload screen","run refresh gpui",PreviewActivity::reloadView);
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
