package dev.jeg.mobile;

import android.app.AlertDialog;
import java.io.File;
import java.nio.file.*;
import java.nio.charset.StandardCharsets;
import java.util.*;
import java.util.concurrent.*;
import org.json.JSONObject;

/** Only the foreground workbench polls. The preview receives a frozen copy on launch. */
final class MobileMods {
    private final Workbench host;
    private final ExecutorService io=Executors.newSingleThreadExecutor();
    private Remote current;
    private String status="Waiting for jegd";
    private boolean pending;
    private AlertDialog picker;
    private android.widget.ArrayAdapter<String> entries;

    private List<String> shortcuts=Collections.emptyList();
    private final Runnable refresh=this::refresh;

    MobileMods(Workbench host) { this.host=host; }

    void start(Remote remote) {
        if(current!=remote) stop();
        else host.ui.removeCallbacks(refresh);
        if(remote!=null) {
            current=remote;
            status="Checking for updates";
            refresh();
        }
    }

    void stop() {
        current=null;
        status="Waiting for jegd";
        shortcuts=Collections.emptyList();
        host.ui.removeCallbacks(refresh);
        if(picker!=null) picker.dismiss();
    }

    void close() { stop(); io.shutdownNow(); }

    private Path cache(Remote remote) throws Exception {
        return new File(host.getFilesDir(),"screens-"+remote.screenScope()+".json").toPath();
    }

    private static JSONObject read(Path path) throws Exception {
        return new JSONObject(new String(Files.readAllBytes(path),StandardCharsets.UTF_8));
    }

    private Remote owner;
    private ModProject project;

    ModProject project(Remote remote) {
        return owner==remote?project:null;
    }

    private void publish(Remote remote,JSONObject snapshot) {
        if(host.daemon!=remote) return;
        owner=remote;
        project=new ModProject(snapshot);
        if(host.currentEditor!=null) host.currentEditor.modsChanged();
    }

    private void refresh() {
        Remote remote=current;
        if(remote==null || host.daemon!=remote || pending) return;
        pending=true;
        io.execute(()->{
            String result;
            JSONObject snapshot=null;
            try {
                Path path=cache(remote);
                String revision="";
                try {
                    JSONObject cached=read(path);
                    snapshot=cached.getJSONObject("screens");
                    revision=cached.getString("revision");
                    List<String> cachedNames=names(snapshot);
                    host.ui.post(()->{
                        if(current==remote && owner!=remote) publish(remote,cached);
                        if(current==remote && !shortcuts.equals(cachedNames)) {
                            shortcuts=cachedNames;
                            changed();
                        }
                    });
                } catch(Exception ignored) {}
                JSONObject reply=remote.mobileMods(revision);
                if(reply.has("screens")) {
                    reply.getJSONObject("screens");
                    Path tmp=Files.createTempFile(path.getParent(),"screens",".tmp");
                    try {
                        Files.write(tmp,reply.toString().getBytes(StandardCharsets.UTF_8));
                        Files.move(tmp,path,StandardCopyOption.ATOMIC_MOVE);
                        snapshot=reply.getJSONObject("screens");
                        host.ui.post(()->publish(remote,reply));
                    } finally { Files.deleteIfExists(tmp); }
                } else if(!reply.getString("revision").equals(revision)) {
                    throw new java.io.IOException("Incomplete snapshot");
                }
                if(snapshot!=null) host.ui.post(()->{
                    if(host.daemon==remote) host.getSharedPreferences("mods",0).edit()
                            .putString("last",path.getFileName().toString()).apply();
                });
                result="Up to date";
            } catch(Exception e) { result="Screen sync failed. "+e.getMessage(); }
            List<String> names=names(snapshot);
            String message=result;
            host.ui.post(()->{
                pending=false;
                if(current==remote) {
                    shortcuts=names;
                    status=message;
                    changed();
                    host.ui.postDelayed(refresh,remote instanceof Direct && message.equals("Up to date")?5000:30000);
                } else refresh();
            });
        });
    }

    void editor() {
        if(host.daemon==null) {
            String last=host.getSharedPreferences("mods",0).getString("last",null);
            if(last==null) { host.toast("Connect a computer to sync Mobile Mods first."); return; }
            host.async("Cannot open cached mods",()->{
                JSONObject cached=read(new File(host.getFilesDir(),last).toPath());
                return ()->{
                    if(host.daemon!=null) return;
                    publish(null,cached);
                    host.codeEditor();
                };
            });
            return;
        }
        Launcher.record(host,"mod");
        host.codeEditor();
    }

    private void changed() {
        host.modsChanged();
        if(picker==null) return;
        picker.setTitle("Mobile mods · "+status);
        entries.setNotifyOnChange(false);
        entries.clear();
        entries.add("Code editor · Built in");
        entries.addAll(shortcuts);
        entries.notifyDataSetChanged();
    }

    void show() {
        if(picker!=null) return;
        entries=new android.widget.ArrayAdapter<>(host.dialog().getContext(),
                android.R.layout.simple_list_item_1);
        AlertDialog.Builder dialog=host.dialog().setTitle("Mobile mods")
                .setNegativeButton("Close",null)
                .setAdapter(entries,(d,i)->{
                    if(i==0) editor(); else open(entries.getItem(i));
                });
        if(host.daemon!=null) dialog.setPositiveButton("Sync now",null);
        picker=dialog.create();
        picker.setOnDismissListener(d->{ picker=null; entries=null; });
        changed();
        picker.show();
        if(host.daemon!=null) picker.getButton(AlertDialog.BUTTON_POSITIVE).setOnClickListener(v->{
            start(host.daemon);
            changed();
        });
    }

    String status() { return status; }

    List<String> shortcuts() {
        return shortcuts;
    }

    private static List<String> names(JSONObject screens) {
        List<String> names=new ArrayList<>();
        if(screens!=null) screens.keys().forEachRemaining(names::add);
        names.removeIf(name->!name.matches("[A-Za-z0-9_-]{1,64}"));
        Collections.sort(names);
        return names;
    }

    void preview(Remote remote,String name,String text) {
        if(remote==null || remote!=host.daemon || name==null) return;
        if(text.getBytes(StandardCharsets.UTF_8).length>65536) {
            host.toast("Mobile screens must fit in 64 KiB.");
            return;
        }
        try { confirm(remote,remote.screenScope(),new JSONObject().put(name,text),name); }
        catch(Exception e) { host.problem("Cannot preview screen",e); }
    }

    void open(String name) {
        Remote remote=host.daemon;
        try {
            JSONObject screens=read(cache(remote)).getJSONObject("screens");
            if(!screens.has(name)) { host.toast("Screen no longer available"); return; }
            confirm(remote,remote.screenScope(),screens,name);
        } catch(Exception e) { host.toast("Cannot read mobile mods: "+e.getMessage()); }
    }

    private void confirm(Remote remote,String scope,JSONObject screens,String name) {
        if(host.daemon!=remote || !screens.has(name)) return;
        if(!name.matches("[A-Za-z0-9_-]{1,64}")) return;
        String key=scope+"-"+name;
        String source=screens.optString(name);
        AlertDialog.Builder prompt=host.dialog().setTitle("Open "+name+"?")
            .setMessage("This screen can read and write its own phone files."
                    +(remote instanceof Direct?" It can run scripts approved for this version in mobile-mod-permissions.json. You can optionally share desktop panes or selected Codex conversations.":""))
            .setPositiveButton("Open",(dialog1,which)->{ if(host.daemon==remote) host.launchScreen(key,source,null); })
            .setNegativeButton("Cancel",null);
        if(remote instanceof Direct direct) prompt.setNeutralButton("Share…",(dialog1,which)->
            host.dialog().setTitle("Share with "+name).setItems(new String[]{"Desktop panes","Codex conversations"},(d,i)->{
                if(i==1) AgentChat.share(host,direct,key,source);
                else host.async("Cannot read desktop panes",()->{
                    org.json.JSONArray panes=direct.editorPanes();
                    return ()->{if(host.daemon==direct) host.launchScreen(key,source,panes);};
                });
            }).show());
        prompt.show();
    }
}
