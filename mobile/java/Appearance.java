package dev.jeg.mobile;

import android.app.Activity;
import android.app.AlertDialog;
import android.content.Intent;
import android.content.res.Configuration;
import android.database.Cursor;
import android.net.Uri;
import android.os.FileObserver;
import android.os.Handler;
import android.os.Looper;
import android.provider.OpenableColumns;
import android.view.View;
import android.view.Window;
import android.view.WindowInsetsController;
import android.widget.EditText;
import android.widget.Toast;
import java.io.*;
import java.nio.file.*;
import java.util.*;
import java.util.concurrent.*;
import java.util.function.Consumer;
import dev.jeg.mobile.ThemeFiles.Palette;
import dev.jeg.mobile.ThemeFiles.State;

/** One owner per activity. File observers also reach the separate preview process. */
final class Appearance implements AutoCloseable {
    static final int IMPORT=72;
    private final Activity host;
    private final ThemeFiles files;
    private final Handler ui=new Handler(Looper.getMainLooper());
    private final ExecutorService worker=Executors.newSingleThreadExecutor();
    private final Consumer<Palette> changed;
    private final FileObserver rootObserver;
    private FileObserver themesObserver;
    private ThemePicker picker;
    private boolean closed;
    private String warning="";
    private final Runnable refresh=this::reload;
    Palette active;
    List<Palette> choices;
    String mode, light, dark;

    Appearance(Activity host,Consumer<Palette> changed) {
        this.host=host;
        this.changed=changed;
        Path home=host.getFilesDir().toPath();
        files=new ThemeFiles(home);
        publish(new State(files));
        rootObserver=observer(home,true);
        watchThemes();
        reload();
    }

    private boolean night() {
        return (host.getResources().getConfiguration().uiMode & Configuration.UI_MODE_NIGHT_MASK)
                == Configuration.UI_MODE_NIGHT_YES;
    }

    private FileObserver observer(Path dir,boolean root) {
        FileObserver observer=new FileObserver(dir.toString(),
                FileObserver.CLOSE_WRITE|FileObserver.MOVED_TO|FileObserver.MOVED_FROM|
                FileObserver.CREATE|FileObserver.DELETE|FileObserver.DELETE_SELF|FileObserver.MOVE_SELF) {
            @Override public void onEvent(int event,String path) {
                if(root && !"appearance.json".equals(path) && !"themes".equals(path)) return;
                if(!root && path!=null && (!path.endsWith(".json") || path.startsWith("."))) return;
                ui.post(()->{
                    if(closed) return;
                    if(root && "themes".equals(path)) watchThemes();
                    ui.removeCallbacks(refresh);
                    ui.postDelayed(refresh,120);
                });
            }
        };
        observer.startWatching();
        return observer;
    }

    private void watchThemes() {
        if(themesObserver!=null) themesObserver.stopWatching();
        if(Files.isDirectory(files.directory)) themesObserver=observer(files.directory,false);
    }

    private State state;
    private void publish(State next) {
        if(closed) return;
        state=next;
        mode=next.mode; dark=next.dark; light=next.light;
        choices=new ArrayList<>(next.choices.values());
        if(!next.warning.isEmpty() && !warning.equals(next.warning)) toast(next.warning);
        warning=next.warning;
        Palette selected=next.current(night());
        boolean repaint=active==null || !selected.json.equals(active.json);
        active=selected;
        if(repaint) {
            systemBars(host.getWindow(),active);
            changed.accept(active);
        }
        if(picker!=null) picker.refresh();
    }

    static void systemBars(Window window,Palette p) {
        // Workbench publishes its initial palette before setContentView().
        View decor=window.getDecorView();
        window.setStatusBarColor(p.get("chrome"));
        window.setNavigationBarColor(p.get("background"));
        if(android.os.Build.VERSION.SDK_INT>=30) {
            WindowInsetsController controller=decor.getWindowInsetsController();
            if(controller!=null) {
                int mask=WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS |
                        WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS;
                controller.setSystemBarsAppearance(p.dark()?0:mask,mask);
                return;
            }
        }
        int light=View.SYSTEM_UI_FLAG_LIGHT_STATUS_BAR | View.SYSTEM_UI_FLAG_LIGHT_NAVIGATION_BAR;
        decor.setSystemUiVisibility((decor.getSystemUiVisibility() & ~light) | (p.dark()?0:light));
    }

    static void styleInput(EditText input,Palette p) {
        input.setHighlightColor(p.get("selection"));
        if(android.os.Build.VERSION.SDK_INT>=29) {
            android.graphics.drawable.Drawable cursor=input.getTextCursorDrawable();
            if(cursor!=null) {
                cursor.mutate().setTint(p.cursor);
                input.setTextCursorDrawable(cursor);
            }
        }
    }

    void configurationChanged() { publish(state); }

    private void toast(String text) { Toast.makeText(host,text,Toast.LENGTH_LONG).show(); }

    private interface Job { void run() throws Exception; }
    private void execute(Job job) {
        if(closed) return;
        worker.execute(()->{
            try { job.run(); }
            catch(Exception error) {
                ui.post(()->{ if(!closed) toast("Theme unchanged. "+Problems.describe(error)); });
            }
        });
    }

    private void sync() {
        State next=new State(files);
        ui.post(()->publish(next));
    }

    private void reload() { execute(()->{ files.reload(); sync(); }); }

    void choose(String mode,Palette palette) {
        execute(()->{ files.select(mode,palette); sync(); });
    }

    void commands(Commands commands) {
        commands.add("Appearance: Change theme","colors palette light dark system settings",this::show);
        if(supportsRemote()) commands.add("Appearance: Import desktop themes","remote theme extension",this::importRemote);
        commands.add("Appearance: Import JSON theme","colors file zed",this::browse);
    }

    boolean supportsRemote() { return host instanceof Workbench; }

    private boolean importing;

    void importRemote() {
        Workbench workbench=(Workbench)host;
        Remote connection=workbench.daemon;
        if(connection==null) { toast("Connect to your Linux desktop first."); return; }
        if(importing) return;
        workbench.async("Cannot find desktop home",()->{
            List<String> homes=RemoteThemes.homes(connection);
            return ()->{
                if(workbench.daemon!=connection) return;
                if(homes.size()==1) importFrom(connection,homes.get(0));
                else workbench.dialog().setTitle("Select your desktop home")
                    .setItems(homes.toArray(new String[0]),(dialog,index)->{
                        if(workbench.daemon==connection) importFrom(connection,homes.get(index));
                    }).setNegativeButton("Cancel",null).show();
            };
        });
    }

    private void importFrom(Remote connection,String home) {
        if(importing) return;
        importing=true;
        toast("Looking for Jeg and Zed themes…");
        execute(()->{
            try {
                String result=new RemoteThemes(connection,files).importFrom(home);
                ui.post(()->{ if(!closed) toast(result); });
            } finally {
                files.reload();
                sync();
                ui.post(()->importing=false);
            }
        });
    }

    void show() {
        if(closed || host.isFinishing() || picker!=null) return;
        picker=new ThemePicker(host,this);
        picker.setOnDismissListener(d->picker=null);
        picker.show();
    }

    void browse() {
        Intent action=new Intent(Intent.ACTION_OPEN_DOCUMENT)
                .addCategory(Intent.CATEGORY_OPENABLE).setType("*/*");
        try { host.startActivityForResult(action,IMPORT); }
        catch(android.content.ActivityNotFoundException error) { toast("No Android file picker available."); }
    }

    void imported(Intent data) {
        Uri uri=data==null?null:data.getData();
        if(uri==null || !"content".equals(uri.getScheme())) { toast("Select a JSON theme in Files."); return; }
        boolean preferDark=active.dark();
        execute(()->{
            String name=null;
            try(Cursor c=host.getContentResolver().query(uri,new String[]{OpenableColumns.DISPLAY_NAME},null,null,null)) {
                if(c!=null && c.moveToFirst()) name=c.getString(0);
            }
            if(name==null || name.isEmpty()) name="Imported.json";
            try(InputStream in=host.getContentResolver().openInputStream(uri)) {
                install(name,ThemeFiles.read(in),false,preferDark);
            }
        });
    }

    void importEditor(String name,byte[] bytes) {
        boolean preferDark=active.dark();
        execute(()->install(name,bytes,false,preferDark));
    }

    private void install(String name,byte[] bytes,boolean replace,boolean preferDark) throws IOException {
        Path path=files.target(name);
        List<Palette> valid=files.validate(path,bytes);
        if(!replace && Files.exists(path,LinkOption.NOFOLLOW_LINKS)) {
            ui.post(()->{
                if(!closed) new AlertDialog.Builder(host,dialogStyle())
                    .setTitle("Replace "+name+"?")
                    .setMessage("This will replace the saved theme on this phone.")
                    .setNegativeButton("Cancel",null)
                    .setPositiveButton("Replace",(d,w)->execute(()->install(name,bytes,true,preferDark))).show();
            });
            return;
        }
        ThemeFiles.write(path,bytes);
        files.reload();
        Palette first=valid.stream().filter(p->p.dark()==preferDark).findFirst().orElse(valid.get(0));
        files.select(first.appearance,first);
        sync();
        ui.post(()->{
            if(closed) return;
            toast(valid.size()==1 ? "Applied "+first.name : "Imported "+valid.size()+" themes. Applied "+first.name);
        });
    }

    int dialogStyle() {
        return active.dark() ? android.R.style.Theme_Material_Dialog_Alert
                : android.R.style.Theme_Material_Light_Dialog_Alert;
    }

    @Override public void close() {
        closed=true;
        if(picker!=null) picker.dismiss();
        rootObserver.stopWatching();
        if(themesObserver!=null) themesObserver.stopWatching();
        ui.removeCallbacksAndMessages(null);
        worker.shutdown();
    }
}
