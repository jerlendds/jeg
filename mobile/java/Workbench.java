package dev.jeg.mobile;

import android.app.*;
import android.content.*;
import android.graphics.Typeface;
import android.os.*;
import android.text.InputType;
import android.view.*;
import android.widget.*;
import org.json.*;
import java.io.*;
import java.nio.file.*;
import java.util.*;
import java.util.concurrent.*;
import java.util.function.Consumer;
import dev.jeg.mobile.ThemeFiles.Palette;

public class Workbench extends Activity {
    private final List<Consumer<Palette>> styles=new ArrayList<>();
    Appearance appearance;
    private AvatarSettings avatars;
    final ExecutorService worker = Executors.newSingleThreadExecutor();
    final Handler ui = new Handler(Looper.getMainLooper());
    private SharedPreferences prefs;
    volatile Remote daemon;
    volatile int page;
    private Runnable back;
    private LinearLayout body;
    private TextView status;
    private String id, root;
    private byte[] key;
    private Button keyButton;
    boolean active;
    SourceEditor currentEditor;
    final MobileMods mods=new MobileMods(this);

    private Button connect, networkSettings;
    private TextView connectionStatus, terminalHeading, stackCount;
    private PopupWindow terminalMenu;
    private TerminalDrawer drawer;
    private int drawerRequest;
    private CommandPalette palette;
    private View keyboardTarget;
    Commands commands;
    private int remoteSessions;
    String hostName;

    @Override public void onCreate(Bundle state) {
        super.onCreate(state);
        appearance=new Appearance(this,this::restyle);
        prefs = getSharedPreferences("lan", MODE_PRIVATE);
        avatars=new AvatarSettings(this);
        migrateFingerprint();
        store=new DeviceStore(getSharedPreferences("direct",MODE_PRIVATE));
        connections=new Connections(this,store);
        home();
        connections.restore();
        if(state==null) receiveImage(getIntent());
        if(state==null && Intent.ACTION_MAIN.equals(getIntent().getAction())) LaunchPaw.show(this);
    }

    @Override public boolean dispatchTouchEvent(MotionEvent event) {
        if(avatars!=null) avatars.touch(event);
        return super.dispatchTouchEvent(event);
    }

    @Override protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        receiveImage(intent);
    }

    // Sharing only stages a URI. The user selects a terminal and confirms
    // the destination before any provider is opened or bytes are uploaded.
    private android.net.Uri sharedImage;
    private void receiveImage(Intent intent) {
        if(!Intent.ACTION_SEND.equals(intent.getAction()) || intent.getType()==null ||
                !intent.getType().startsWith("image/")) return;
        sharedImage=null;
        android.os.Parcelable stream=intent.getParcelableExtra(Intent.EXTRA_STREAM);
        android.net.Uri uri=stream instanceof android.net.Uri value?value:null;
        ClipData clip=intent.getClipData();
        if(uri==null && clip!=null && clip.getItemCount()>0) uri=clip.getItemAt(0).getUri();
        if(uri==null || !"content".equals(uri.getScheme()) ||
                (intent.getFlags() & Intent.FLAG_GRANT_READ_URI_PERMISSION)==0) {
            toast("Image not shared with read access. Save it and use Choose image.");
            return;
        }
        sharedImage=uri;
        toast("Image ready. Open the target terminal and tap Paste.");
    }

    boolean offerSharedImage(TerminalPane pane) {
        if(sharedImage==null || pane!=livePane) return false;
        android.net.Uri uri=sharedImage;
        String destination=pane.local()?"the phone shell":hostName+" · "+pane.target;
        dialog().setTitle("Paste shared image into "+destination+"?")
            .setPositiveButton("Paste",(dialog,which)->{
                if(sharedImage!=uri || livePane!=pane) return;
                sharedImage=null;
                pane.imagePicked(uri);
            }).setNegativeButton("Discard",(dialog,which)->{
                if(sharedImage==uri) sharedImage=null;
            }).show();
        return true;
    }

    // Keep the existing view hierarchy, editor buffers and PTYs on changes.
    void style(Consumer<Palette> apply) {
        styles.add(apply);
        apply.accept(appearance.active);
    }

    private void restyle(Palette p) {
        if(palette!=null) palette.restyle(p);
        TerminalPane.scheme(p);
        if(localPane!=null) localPane.recolor(p);
        if(livePane!=null && livePane!=localPane) livePane.recolor(p);
        for(Consumer<Palette> apply:styles) apply.accept(p);
    }

    @Override public void onConfigurationChanged(android.content.res.Configuration config) {
        super.onConfigurationChanged(config);
        if(appearance!=null) appearance.configurationChanged();
    }

    void appearanceButton() {
        header.addView(icon(R.drawable.palette,"Appearance",appearance::show));
    }

    AlertDialog.Builder dialog() { return new AlertDialog.Builder(this,appearance.dialogStyle()); }

    private DeviceStore store;
    private Connections connections;
    private TerminalPane livePane, localPane;
    LinearLayout header;
    private Direct.Subscription subscription;
    // UI-thread only. Retain decoded scrollback, never a log on disk.
    private final LinkedHashMap<String,TerminalPane> recentPanes=new LinkedHashMap<>(4,0.75f,true);

    private TerminalPane directPane(Direct connection,String address) {
        TerminalPane pane=recentPanes.get(address);
        if(pane==null || pane.connection!=connection) {
            pane=new TerminalPane(this,prefs,connection,address);
            recentPanes.put(address,pane);
            if(recentPanes.size()>3) recentPanes.remove(recentPanes.keySet().iterator().next());
        } else pane.recolor(appearance.active);
        return pane;
    }

    private void reloadTerminal() {
        recentPanes.remove(id);
        terminal();
    }

    void disconnect() {
        recentPanes.clear();
        stopStream();
        store.disconnect();
        Remote old=daemon;
        mods.stop(); daemon=null; id=null; root=null; activeEndpoint=null; hostName=null; remoteSessions=0;
        if(old!=null) worker.execute(old::close);
    }

    void connected(Direct next, JSONArray rows, String restore) {
        disconnect();
        daemon=next;
        if(active) mods.start(next);
        hostName=next.grant.target.address();
        store.remember(hostName,null);
        remoteSessions=rows.length();
        for(int i=0;i<rows.length();i++) {
            JSONObject info=rows.optJSONObject(i);
            if(info!=null && info.optString("address").equals(restore)) {
                if(launcher!=null) {
                    id=restore;
                    root=info.optString("cwd","/");
                    store.remember(hostName,id);
                    home();
                } else chooseSession(restore,info.optString("cwd","/"));
                return;
            }
        }
        if(launcher!=null) home(); else sessions();
    }

    void chooseSession(String address,String cwd) {
        id=address; root=cwd;
        if(daemon instanceof Direct) store.remember(hostName,id);
        terminal();
    }

    private Launcher launcher;

    Runnable returnPage() {
        return launcher!=null?this::home:this::terminal;
    }

    void home() {
        open(Screen.HOME,"Jeg",null);
        header.setPadding(dp(14),dp(6),dp(6),dp(6));
        avatars.attach(header);
        launcher=new Launcher(this,body,mods,id!=null);
        if(active) launcher.refresh();
    }

    void modsChanged() {
        if(launcher!=null) launcher.shortcuts();
    }

    void settings() { connections.show(); }

    void headerButton(String title, Runnable click) { header.addView(button(title,click)); }

    void codeEditor() {
        Remote source=daemon;
        Runnable previous=returnPage();
        new SourceEditor(this,source,source==null?null:root,previous);
    }

    void browse() {
        if(daemon==null) { settings(); return; }
        new Browser(this,daemon,root).start();
    }

    private void stopStream() {
        Direct.Subscription old=subscription;
        if(old!=null && livePane!=null) livePane.setAttached(false);
        subscription=null;
        if(old!=null) new Thread(old::close,"jegd-close").start();
    }

    private void watch(TerminalPane pane) {
        if(!active || pane.token!=page || subscription!=null || !(pane.connection instanceof Direct direct)) return;
        class Sink implements Direct.Listener {
            Direct.Subscription own;
            boolean current() { return page==pane.token && own==subscription; }
            public void frame(byte[] bytes,int history,String cwd,boolean reset,boolean first,boolean truncated,boolean ended,Direct.Position next) throws Exception {
                // Bound queued UI work even when the host produces a lot of output.
                FutureTask<Void> apply=new FutureTask<>(()->{
                    if(!current()) return null;
                    if(first) {
                        message("");
                        pane.setAttached(!ended);
                        if(!ended) pane.syncGrid();
                    }
                    if(first || !cwd.isEmpty()) showDirectory(cwd);
                    if(first || bytes.length>0 || reset) pane.receive(bytes,history,reset);
                    if(truncated && pane.position!=null)
                        toast("Some output was missed while disconnected.");
                    pane.position=next;
                    if(first && !ended) pane.resumeImage();
                    if(ended) {
                        pane.cancelImage();
                        recentPanes.remove(pane.target);
                        pane.setAttached(false);
                        terminalEnded();
                        message("Terminal ended. Open Sessions to select another one.");
                        store.remember(hostName,null);
                    }
                    return null;
                });
                ui.post(apply);
                apply.get();
            }
            public void retry(int seconds,IOException failure) {
                ui.post(()->{
                    if(!current()) return;
                    pane.setAttached(false);
                    connectionStatus.setText("○  Reconnecting in "+seconds+" s");
                    tone(connectionStatus,"muted");
                    message("Connection lost. Reconnecting to "+hostName+"…");
                });
            }
            public void failed(Exception failure) {
                ui.post(()->{
                    if(!current()) return;
                    pane.setAttached(false);
                    pane.cancelImage();
                    problem("Terminal disconnected",failure);
                });
            }
        }
        Sink sink=new Sink();
        subscription=sink.own=direct.new Subscription(pane.target,sink,pane.position);
        subscription.start();
    }

    private void migrateFingerprint() {
        String pin = prefs.getString("ECDSA host fingerprint",null);
        String host = prefs.getString("Host","");
        String port = prefs.getString("SSH port","22");
        if (pin == null || host.isEmpty() || !port.matches("[0-9]{1,5}")) return;
        String endpoint = Jegd.endpoint(host,Integer.parseInt(port));
        SharedPreferences.Editor edit = prefs.edit().remove("ECDSA host fingerprint");
        if (!prefs.contains(endpoint)) edit.putString(endpoint,pin);
        edit.apply();
    }

    private String activeEndpoint;
    private Button savedHosts;

    private void savedHosts() {
        List<String> endpoints = new ArrayList<>();
        for (String name : prefs.getAll().keySet()) {
            if (name.startsWith("[") && name.contains("]:")) endpoints.add(name);
        }
        Collections.sort(endpoints);
        if (endpoints.isEmpty()) { toast("No saved SSH hosts"); return; }
        dialog().setTitle("Saved SSH hosts")
                .setItems(endpoints.toArray(new String[0]), (d,i)->forgetHost(endpoints.get(i)))
                .setNegativeButton("Close",null).show();
    }

    private void forgetHost(String endpoint) {
        String fingerprint = prefs.getString(endpoint,null);
        if (fingerprint == null) return;
        boolean activeHost = daemon!=null && endpoint.equals(activeEndpoint);
        dialog().setTitle("Forget "+endpoint+"?")
                .setMessage(fingerprint+"\n\n"+(activeHost ? "This will disconnect the active SSH session. " : "")+
                        "The next connection will trust the first key it receives for this host and port.")
                .setNegativeButton("Cancel",null)
                .setPositiveButton("Forget host",(d,w)->{
                    synchronized (prefs) {
                        if (!fingerprint.equals(prefs.getString(endpoint,null))) {
                            toast("Saved key changed. Review the host again."); return;
                        }
                        SharedPreferences.Editor edit=prefs.edit().remove(endpoint);
                        String port=prefs.getString("SSH port","22");
                        if (port.matches("[0-9]{1,5}") && endpoint.equals(
                                Jegd.endpoint(prefs.getString("Host",""),Integer.parseInt(port)))) {
                            edit.remove("Host").remove("SSH port").remove("Linux user").remove("jegd socket");
                        }
                        edit.apply();
                    }
                    if (activeHost) {
                        Remote old=daemon; mods.stop(); daemon=null; id=null; activeEndpoint=null;
                        worker.execute(old::close);
                    }
                    sshSettings();
                    message("Forgot "+endpoint);
                }).show();
    }

    private void changedIdentity(Jegd.Changed change, Runnable retry, Runnable cancel) {
        AlertDialog dialog=dialog()
                .setTitle("SSH host key changed")
                .setMessage(change.endpoint+" may have been rebuilt, or someone could be impersonating it."+
                        "\n\nSaved\n"+change.saved+"\n\nReceived\n"+change.received+
                        "\n\nContinuing could expose your password and session. Check the new fingerprint on the trusted host with ssh-keygen -lf /etc/ssh/ssh_host_ecdsa_key.pub."+
                        "\n\nAccepting retries now and replaces the saved key after successful sign-in.")
                .setOnCancelListener(d->cancel.run())
                .setNegativeButton("Cancel",(d,w)->cancel.run())
                .setPositiveButton("Accept risk and connect",(d,w)->retry.run())
                .show();
        dialog.getButton(AlertDialog.BUTTON_NEGATIVE).requestFocus();
    }

    void editor() {
        try {
            Path path = new File(getFilesDir(), "view.js").toPath();
            if (Files.exists(path) && Files.size(path)>65536) throw new IOException("View exceeds 64 KiB");
            byte[] data = Files.exists(path) ? Files.readAllBytes(path) : null;
            boolean empty = data!=null && data.length==0;
            // Preserve edited views on upgrade. An empty file can result from a
            // power loss. Show the starter in memory until the owner saves it.
            if (data == null || empty || bundledStarter(data)) {
                try (InputStream in = getAssets().open("view.js")) {
                    ByteArrayOutputStream content = new ByteArrayOutputStream();
                    byte[] buf = new byte[4096];
                    int n;
                    while ((n=in.read(buf))!=-1) content.write(buf,0,n);
                    data = content.toByteArray();
                }
                if (!empty) SourceEditor.writeLocal(path,data);
            }
            new SourceEditor(this,"view.js",new String(data,
                    java.nio.charset.StandardCharsets.UTF_8),path,returnPage());
            if (empty) message("view.js was empty. Save or Run to write this starter.");
        } catch (Exception e) { problem("Cannot open view.js", e); }
    }

    private static boolean bundledStarter(byte[] data) throws java.security.NoSuchAlgorithmException {
        String digest=Base64.getEncoder().encodeToString(
                java.security.MessageDigest.getInstance("SHA-256").digest(data));
        return digest.equals("OHLio2Q4Nx8zQARO4SZje41IRV9/wcSGYMdeLsjOkQA=") ||
                digest.equals("p3nb/bSz1IBrI1VuPmUUFkivKUM2zX27r84b2czWcR0="); // 0.10
    }

    void preview() { launchScreen(null,null,null); }

    private volatile ResultReceiver scriptBridge;
    private Direct sharedHost;
    private JSONArray sharedThreads;

    void launchScreen(String key,String source,JSONArray panes) {
        launchScreen(key,source,panes,null);
    }

    void launchScreen(String key,String source,JSONArray panes,JSONArray threads) {
        sharedThreads=threads;
        sharedHost=threads==null?null:(Direct)daemon;
        Path selected=new File(getFilesDir(),"selected-screen.json").toPath();
        try {
            if(key==null) Files.deleteIfExists(selected);
            else Files.write(selected,new JSONObject().put("key",key).put("source",source).put("panes",panes).put("agents",threads)
                    .toString().getBytes(java.nio.charset.StandardCharsets.UTF_8));
            Intent intent=new Intent(this,PreviewActivity.class).putExtra("mod",key!=null);
            scriptBridge=null;
            if(key!=null && daemon instanceof Direct direct && key.startsWith(direct.screenScope()+"-")) {
                String screen=key.substring(direct.screenScope().length()+1);
                scriptBridge=new ResultReceiver(ui) {
                    @Override protected void onReceiveResult(int code,Bundle request) {
                        ResultReceiver reply=request.getParcelable("reply");
                        if(reply==null) return;
                        Bundle result=new Bundle();
                        if(this!=scriptBridge || daemon!=direct || isDestroyed()) {
                            result.putString("error","Connection changed. Reopen this screen.");
                            reply.send(0,result);
                            return;
                        }
                        worker.execute(()->{
                            if(this!=scriptBridge || daemon!=direct) {
                                result.putString("error","Screen closed or disconnected.");
                                reply.send(0,result);
                                return;
                            }
                            try {
                                JSONObject response=direct.runScript(screen,source,request.getString("script"),request.getString("input"));
                                result.putString("stdout",response.getString("stdout"));
                                result.putString("stderr",response.getString("stderr"));
                                result.putInt("code",response.optInt("code",-1));
                            } catch(Exception e) { result.putString("error",Problems.describe(e)); }
                            reply.send(0,result);
                        });
                    }
                };
                intent.putExtra("scripts",scriptBridge);
            }
            startActivityForResult(intent,PREVIEW);
            if(key!=null) Launcher.record(this,"mod");
        } catch(Exception e) { problem("Cannot launch screen",e); }
    }

    private static final int PREVIEW=73, PICK_IMAGE=74;
    private int imagePage=-1;

    private Consumer<android.net.Uri> imageReceiver;

    void pickImage() {
        TerminalPane pane=livePane;
        pickImage(uri->{ if(pane!=null && livePane==pane) pane.imagePicked(uri); });
    }

    void pickImage(Consumer<android.net.Uri> receiver) {
        imageReceiver=receiver;
        imagePage=page;
        try {
            startActivityForResult(new Intent(Intent.ACTION_OPEN_DOCUMENT)
                    .addCategory(Intent.CATEGORY_OPENABLE).setType("image/*"),PICK_IMAGE);
        } catch(ActivityNotFoundException e) { imageReceiver=null; toast("No image picker available."); }
    }

    void showCommands() {
        if(palette!=null || isFinishing() || isDestroyed()) return;
        if(terminalMenu!=null) terminalMenu.dismiss();
        if(livePane!=null) livePane.hidePad();
        CommandPalette drawer=new CommandPalette(this,commands,appearance.active);
        palette=drawer;
        drawer.setOnDismissListener(d->{ if(palette==drawer) palette=null; });
        drawer.show();
    }

    @Override public boolean dispatchKeyEvent(KeyEvent event) {
        if(event.getKeyCode()==KeyEvent.KEYCODE_P && event.isCtrlPressed() && event.isShiftPressed()) {
            if(event.getAction()==KeyEvent.ACTION_DOWN && event.getRepeatCount()==0) showCommands();
            return true;
        }
        return super.dispatchKeyEvent(event);
    }

    // A palette command may ask for the keyboard before Android gives focus
    // back to the activity. Send the request once the target can receive it.
    void showKeyboard(View target) {
        target.requestFocus();
        if(!hasWindowFocus()) { keyboardTarget=target; return; }
        target.post(()->{
            if(target.isAttachedToWindow() && target.hasWindowFocus() && target.hasFocus())
                getSystemService(android.view.inputmethod.InputMethodManager.class).showSoftInput(target,0);
        });
    }

    @Override public void onWindowFocusChanged(boolean focused) {
        super.onWindowFocusChanged(focused);
        if(focused && keyboardTarget!=null) {
            View target=keyboardTarget;
            keyboardTarget=null;
            if(target.isAttachedToWindow()) showKeyboard(target);
        }
    }

    enum Screen { CHAT, HOME, TERMINAL, SESSIONS, CONNECTIONS, CONNECTING, SSH, FILES, VIEW, DOCUMENT }

    private Commands pageCommands(Screen screen) {
        Commands actions=new Commands();
        appearance.commands(actions);
        if(screen!=Screen.HOME) actions.navigate("Jeg: Launcher","home activity mobile mods",this::home);
        if(daemon!=null) actions.navigate("Agents: Chat","codex claude opencode gemini sessions",this::agents);
        if(screen==Screen.TERMINAL && daemon!=null && id!=null)
            actions.navigate("Agents: Chat with this terminal","pty",()->agentTerminal(id,root));
        actions.navigate("Mobile mods: Code editor","xed lsp files remote",mods::editor);
        actions.navigate("Mobile mods: Open screen","sync jegd js apps",mods::show);
        if(screen!=Screen.CONNECTIONS)
            actions.navigate("Connections: LAN settings","pair computer network jegd",this::settings);
        if(screen!=Screen.SSH)
            actions.navigate("Connections: SSH settings","host socket login",this::sshSettings);
        if(screen!=Screen.VIEW)
            actions.navigate("Editor: Edit view.js","quickjs gpui open code",this::editor);
        if(daemon!=null && screen!=Screen.FILES)
            actions.navigate("Files: Browse project","open folder directory",this::browse);
        if(daemon!=null && screen!=Screen.FILES)
            actions.navigate("Terminal: New shell","create open terminal folder jegd",this::chooseFolder);
        if(screen!=Screen.SESSIONS)
            actions.navigate("Terminal: Switch sessions","tabs list connect",this::switchSession);
        if(screen!=Screen.TERMINAL)
            actions.navigate("Terminal: Return to shell","back console",this::terminal);
        return actions;
    }

    @Override protected void onResume() {
        super.onResume(); active=true; mods.start(daemon);
        if(drawer!=null && drawer.panel.isShown()) refreshDrawer();
        if(launcher!=null) launcher.refresh();
        if(livePane!=null) watch(livePane);
    }
    @Override protected void onStop() { stopStream(); super.onStop(); }
    @Override protected void onPause() { active = false; mods.stop(); super.onPause(); }
    @Override public void onContextMenuClosed(Menu menu) {
        if(livePane!=null) livePane.view.onContextMenuClosed(menu);
        super.onContextMenuClosed(menu);
    }
    @Override public void onBackPressed() {
        if(drawer!=null && drawer.close()) return;
        if(livePane!=null && livePane.hidePad()) return;
        if(back==null) finish(); else back.run();
    }
    @Override public void onDestroy() {
        page++;
        if(palette!=null) palette.dismiss();
        if(terminalMenu!=null) terminalMenu.dismiss();
        if(livePane!=null) livePane.unmount();
        stopStream();
        if(localPane!=null) localPane.close();
        appearance.close();
        mods.close();
        worker.shutdownNow();
        Remote connection = daemon;
        if (connection != null) new Thread(connection::close).start();
        clearKey();
        avatars.close();
        super.onDestroy();
    }

    void toast(String s) { Toast.makeText(this, s, Toast.LENGTH_LONG).show(); }
    int dp(int n) { return Math.round(getResources().getDisplayMetrics().density * n); }
    LinearLayout row() { return new LinearLayout(this); }
    LinearLayout column() { LinearLayout l = row(); l.setOrientation(LinearLayout.VERTICAL); return l; }
    void fill(LinearLayout parent, View child) {
        parent.addView(child, new LinearLayout.LayoutParams(
                parent.getOrientation() == LinearLayout.VERTICAL ? -1 : 0,
                parent.getOrientation() == LinearLayout.VERTICAL ? 0 : -2, 1));
    }
    private void tone(TextView v,String role) {
        v.setTag(role);
        v.setTextColor(role.equals("error")?appearance.active.error:appearance.active.get(role));
    }
    TextView label(String text, String role) {
        TextView v = new TextView(this);
        v.setTag(role);
        style(p->tone(v,(String)v.getTag()));
        v.setText(text); v.setTextSize(15);
        v.setPadding(dp(8), dp(8), dp(8), dp(8));
        return v;
    }
    android.graphics.drawable.GradientDrawable surface(int color, int radius) {
        android.graphics.drawable.GradientDrawable bg = new android.graphics.drawable.GradientDrawable();
        bg.setColor(color); bg.setCornerRadius(dp(radius));
        return bg;
    }
    void touch(View v, int color, int accent) {
        v.setStateListAnimator(null);
        v.setBackground(new android.graphics.drawable.RippleDrawable(
                android.content.res.ColorStateList.valueOf(0x33000000 | (accent & 0xffffff)),surface(color,14),null));
        v.setMinimumHeight(dp(48));
    }
    ImageButton icon(int image, String description, Runnable action) {
        ImageButton b = new ImageButton(this);
        b.setImageResource(image); b.setContentDescription(description); b.setTooltipText(description);
        b.setMinimumWidth(dp(48)); b.setPadding(dp(12),dp(12),dp(12),dp(12));
        style(p->{
            b.setColorFilter(p.get(image==R.drawable.palette ? "accent":"foreground"));
            touch(b,p.get("chrome"),p.get("accent"));
        });
        b.setOnClickListener(v -> action.run());
        return b;
    }
    Button button(String name, Runnable action) {
        Button b = new Button(this);
        b.setTypeface(Typeface.create("sans-serif-medium",Typeface.NORMAL));
        b.setText(name); b.setAllCaps(false); b.setTextSize(14);
        b.setMinWidth(0); b.setMinimumWidth(dp(48));
        style(p->styleButton(b,p));
        b.setPadding(dp(13),0,dp(13),0);
        b.setOnClickListener(v -> action.run());
        return b;
    }
    void styleButton(Button b,Palette p) {
        boolean primary="primary".equals(b.getTag());
        b.setTextColor(p.get(primary?"solid_foreground":b.isActivated()?"accent":"foreground"));
        touch(b,p.get(primary?"solid":b.isActivated()?"selected":"raised"),p.get("accent"));
    }
    Button primary(String name, Runnable action) {
        Button b=button(name,action); b.setTag("primary"); styleButton(b,appearance.active);
        b.setTypeface(Typeface.DEFAULT_BOLD); return b;
    }
    EditText field(String hint, String val) {
        EditText f = new EditText(this);
        f.setSingleLine(); f.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS);
        style(p->{
            f.setTextColor(p.get("foreground")); f.setHintTextColor(p.get("muted"));
            Appearance.styleInput(f,p);
            android.graphics.drawable.GradientDrawable shape=surface(p.get("surface"),14);
            shape.setStroke(dp(1),p.get("input"));
            f.setBackground(shape); f.setPadding(dp(14),dp(12),dp(14),dp(12));
        });
        f.setTextSize(15);
        f.setMinimumHeight(dp(48)); f.setHint(hint); f.setText(val);
        return f;
    }
    View divider() { View v = new View(this); style(p->v.setBackgroundColor(p.get("border"))); return v; }
    LinearLayout open(Screen screen,String title,Runnable previous) {
        launcher=null;
        avatars.detach();
        keyboardTarget=null;
        if(palette!=null) { palette.dismiss(); palette=null; }
        stopStream();
        if(livePane!=null) livePane.unmount();
        livePane=null;
        if(terminalMenu!=null) terminalMenu.dismiss();
        currentEditor=null;
        page++; back=previous; connectionStatus=null; terminalHeading=null; stackCount=null; connect=null;
        styles.clear();
        body = new CommandPalette.Page(this,this::showCommands);
        commands=pageCommands(screen);
        LinearLayout bar = header = row();
        bar.setGravity(Gravity.CENTER_VERTICAL);
        style(p->{
            body.setBackgroundColor(screen==Screen.TERMINAL?p.terminalBackground:p.get("background"));
            bar.setBackgroundColor(p.get("chrome"));
        });
        body.addView(bar);
        if(previous!=null && screen!=Screen.VIEW && screen!=Screen.DOCUMENT && screen!=Screen.FILES) {
            bar.setPadding(dp(6),dp(6),dp(6),dp(6));
            bar.addView(icon(R.drawable.back,"Back",this::onBackPressed));
            if(screen==Screen.CHAT) avatars.attach(bar);
            TextView heading=label(title,"foreground");
            heading.setSingleLine();
            heading.setEllipsize(android.text.TextUtils.TruncateAt.MIDDLE);
            heading.setTextSize(19);
            heading.setLetterSpacing(-.025f);
            heading.setTypeface(Typeface.DEFAULT_BOLD);
            fill(bar,heading);
            body.addView(divider(),-1,dp(1));
        }
        status = label("", "muted"); status.setVisibility(View.GONE); body.addView(status);
        style(p->status.setBackgroundColor(p.get("chrome")));
        networkSettings = button("Open Android app settings", () -> {
            Intent details = new Intent(android.provider.Settings.ACTION_APPLICATION_DETAILS_SETTINGS,
                    android.net.Uri.fromParts("package",getPackageName(),null));
            startActivity(details);
        });
        networkSettings.setVisibility(View.GONE);
        body.addView(networkSettings);
        drawer=null;
        if(screen==Screen.TERMINAL) {
            drawer=new TerminalDrawer(this,body,this::refreshDrawer,this::settings,
                    daemon!=null ? ()->{drawer.close(); chooseFolder();} : null);
        }
        // The editor installs its project drawer around this page.
        if(screen!=Screen.DOCUMENT) setContentView(drawer==null?body:drawer);
        return body;
    }
    boolean hasInternetPermission() {
        return checkSelfPermission(android.Manifest.permission.INTERNET)
                == android.content.pm.PackageManager.PERMISSION_GRANTED;
    }

    void message(String msg) {
        networkSettings.setVisibility(View.GONE);
        tone(status,"muted");
        status.setText(msg); status.setVisibility(msg.isEmpty() ? View.GONE : View.VISIBLE);
    }
    void problem(String operation,Exception e) {
        boolean needsPairing=e instanceof Direct.Failure failure &&
                (failure.code.equals("revoked") || failure.code.equals("identity"));
        if(needsPairing && !operation.equals("Cannot connect") && !operation.equals("Cannot pair")) {
            recentPanes.clear();
            if(daemon instanceof Direct && hostName.equals(store.lastHost())) store.disconnect();
        }
        boolean denied = Problems.socketDenied(e) || (operation.equals("Cannot connect") && !hasInternetPermission());
        String detail = denied && !hasInternetPermission()
                ? "Network permission is off. In Android app settings, open Permissions → Network and allow access for this profile. Then reopen Jeg and reconnect."
                : Problems.describe(e);
        message(operation+"\n"+detail);
        if (denied) networkSettings.setVisibility(View.VISIBLE);
        tone(status,"error");
        status.setTextIsSelectable(true);
        if (connect!=null) connect.setEnabled(true);
        if (connectionStatus!=null && id!=null && operation.startsWith("Terminal")) {
            connectionStatus.setText(needsPairing ? "○  Tap to pair again" : "○  Interrupted   ·   Tap to retry");
            connectionStatus.setOnClickListener(v->{if(needsPairing) settings(); else terminal();});
            tone(connectionStatus,"error");
            if(livePane!=null) livePane.setAttached(false);
        }
    }

    interface Task { Runnable work() throws Exception; }
    void async(String operation, Task task) {
        async(task,e->problem(operation,e));
    }
    private void async(Task task, Consumer<Exception> failed) {
        int token = page;
        worker.execute(() -> {
            try {
                Runnable done = task.work();
                ui.post(() -> { if (token == page) done.run(); });
            } catch (Exception e) {
                ui.post(() -> { if (token == page) failed.accept(e); });
            }
        });
    }
    private void clearKey() { if (key != null) Arrays.fill(key, (byte)0); key = null; }
    @Override protected void onActivityResult(int req, int result, Intent data) {
        super.onActivityResult(req, result, data);
        if(req==PICK_IMAGE) {
            Consumer<android.net.Uri> receiver=imageReceiver;
            imageReceiver=null;
            if(result==RESULT_OK && data!=null && imagePage==page && receiver!=null
                    && data.getData()!=null && "content".equals(data.getData().getScheme()))
                receiver.accept(data.getData());
            imagePage=-1;
            return;
        }
        if(req==PREVIEW) {
            scriptBridge=null;
            Direct source=sharedHost;
            JSONArray allowed=sharedThreads;
            sharedHost=null;
            sharedThreads=null;
            if(result==RESULT_FIRST_USER && source!=null && source==daemon && allowed!=null && data!=null)
                AgentChat.confirmMessage(this,source,allowed,data.getStringExtra("thread"),data.getStringExtra("text"));
            if(result==RESULT_OK) editor();
            return;
        }
        if(req==Appearance.IMPORT) {
            if(result==RESULT_OK) appearance.imported(data);
            return;
        }
        if(req==Connections.SCAN) {
            if(result==RESULT_OK && data!=null) connections.confirm(data.getStringExtra("pair"));
            return;
        }
        if (req != 1 || result != RESULT_OK || data == null) return;
        try (InputStream in = getContentResolver().openInputStream(data.getData())) {
            byte[] buf = new byte[32769];
            int n = 0, count;
            while (n < buf.length && (count = in.read(buf, n, buf.length - n)) > 0) n += count;
            if (n == buf.length) throw new IOException("Key exceeds 32 KiB");
            key = Arrays.copyOf(buf, n); Arrays.fill(buf, (byte)0);
            keyButton.setText("Remove SSH key");
        } catch (Exception e) { problem("Cannot load SSH key",e); }
    }
    @Override public void onRequestPermissionsResult(int req,String[] permissions,int[] grants) {
        super.onRequestPermissionsResult(req,permissions,grants);
        if(req==Connections.SCAN) {
            if(grants.length>0 && grants[0]==android.content.pm.PackageManager.PERMISSION_GRANTED)
                connections.startCamera();
            else message("Camera permission was declined. Paste the pairing code instead.");
        }
    }

    void sshSettings() {
        open(Screen.SSH,"SSH settings", this::settings);
        commands.add("Connections: Saved SSH hosts","forget fingerprint keys",this::savedHosts);
        clearKey();
        if (daemon != null) {
            body.addView(button("Disconnect from "+hostName,()->{
                disconnect(); home();
            }));
        }
        ScrollView scroll = new ScrollView(this);
        LinearLayout form = column(); form.setPadding(dp(18),dp(10),dp(18),dp(20));
        savedHosts=button("Saved hosts",this::savedHosts);
        form.addView(savedHosts);
        form.addView(label("01   /   SSH HOST","accent"));
        scroll.addView(form); fill(body,scroll);
        String[] names = {"Host", "SSH port", "Linux user", "jegd socket"};
        String[] hints = {"192.168.1.20","22","user","Automatic · use SSH host default"};
        EditText[] fields = new EditText[names.length];
        for (int i=0; i<names.length; i++) {
            form.addView(label(names[i], "muted"));
            String value = prefs.getString(names[i], i==1 ? "22" : "");
            // Older releases persisted the guessed default as if it were an override.
            if (i==3 && !prefs.getBoolean("remoteSocketDefault",false) &&
                    value.equals("/home/"+prefs.getString("Linux user","")+"/.local/state/jeg/core-v1/core.sock"))
                value="";
            fields[i] = field(hints[i], value);
            form.addView(fields[i]);
        }
        fields[1].setInputType(InputType.TYPE_CLASS_NUMBER);
        form.addView(label("02   /   SIGN IN","accent"));
        keyButton = button("Choose SSH private key", () -> {
            if (key != null) { clearKey(); keyButton.setText("Choose SSH private key"); }
            else startActivityForResult(new Intent(Intent.ACTION_OPEN_DOCUMENT).setType("*/*").addCategory(Intent.CATEGORY_OPENABLE), 1);
        });
        form.addView(keyButton);
        EditText secret = field("Password or key passphrase", "");
        secret.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_PASSWORD);
        secret.setSaveEnabled(false); form.addView(secret);
        connect = primary("Connect to jegd", () -> {
            String[] v = new String[names.length];
            SharedPreferences.Editor save = prefs.edit();
            for (int i=0; i<v.length; i++) {
                v[i] = fields[i].getText().toString().trim();
                save.putString(names[i],v[i]);
            }
            String[] errors = {"Enter a LAN IP or host name", "Use a port from 1 to 65535",
                    "Enter the Linux account name",
                    "Use the absolute path to core.sock"};
            boolean[] invalid = {v[0].isEmpty(), !v[1].matches("[0-9]{1,5}") ||
                    Integer.parseInt(v[1])<1 || Integer.parseInt(v[1])>65535, v[2].isEmpty(),
                    !v[3].isEmpty() && !v[3].startsWith("/")};
            for(int i=0;i<invalid.length;i++) if(invalid[i]) {
                fields[i].requestFocus(); fields[i].setError(errors[i]); return;
            }
            save.putBoolean("remoteSocketDefault",true).apply();
            // GrapheneOS makes INTERNET a per-profile permission. Check it before
            // consuming credentials so a denied attempt does not discard the key.
            if (!hasInternetPermission()) {
                problem("Cannot connect",new SecurityException("Network permission denied"));
                return;
            }
            SignIn attempt=new SignIn(v,secret.getText().toString(),key);
            secret.setText(""); key=null; keyButton.setText("Choose SSH private key");
            String saved=prefs.getString(attempt.endpoint,null);
            attempt.start(saved,saved);
        });
        form.addView(label("The password and private key are used for this connection only.","muted"));
        form.addView(connect);
    }

    // Keep credentials in memory only while signing in or waiting for a decision.
    private final class SignIn {
        final String[] values;
        final int port;
        final String endpoint;
        final int token=page;
        final String password;
        final byte[] identity;

        SignIn(String[] values,String password,byte[] identity) {
            this.values=values; this.password=password; this.identity=identity;
            port=Integer.parseInt(values[1]);
            endpoint=Jegd.endpoint(values[0],port);
        }

        void clear() { if(identity!=null) Arrays.fill(identity,(byte)0); }

        void start(String saved,String expected) {
            connect.setEnabled(false);
            savedHosts.setEnabled(false);
            message("Connecting to "+values[2]+"@"+values[0]+":"+port+"…");
            worker.execute(()->{
                try {
                    Jegd next = new Jegd(values[0],port,values[2],expected,values[3],
                            password,identity==null ? null : identity.clone());
                    clear();
                    synchronized (prefs) {
                        if (page!=token || !Objects.equals(saved,prefs.getString(endpoint,null))) {
                            next.close();
                            throw new IOException("Saved identity changed. Connect again.");
                        }
                        if (!next.fingerprint.equals(saved) &&
                                !prefs.edit().putString(endpoint,next.fingerprint).commit()) {
                            next.close();
                            throw new IOException("Could not save SSH identity. Check available storage.");
                        }
                    }
                    ui.post(()->{
                        if (page!=token) { new Thread(next::close).start(); return; }
                        Remote old=daemon;
                        store.disconnect();
                        recentPanes.clear();
                        daemon=next; hostName=values[0]; activeEndpoint=endpoint; id=null; root=null;
                        if(active) mods.start(next);
                        if(old!=null) worker.execute(old::close);
                        sessions();
                    });
                } catch (Exception e) {
                    ui.post(()->{
                        if (page!=token || isFinishing()) { clear(); return; }
                        savedHosts.setEnabled(true);
                        problem("Cannot connect",e);
                        if (e instanceof Jegd.Changed change && Objects.equals(saved,expected)) {
                            changedIdentity(change,()->start(saved,change.received),this::clear);
                        } else {
                            clear();
                            if (e instanceof Jegd.Changed)
                                message("The key changed again during sign-in. Connection stopped. Verify the server before retrying.");
                        }
                    });
                }
            });
        }
    }

    void choices(List<String> labels, java.util.function.IntConsumer select) {
        ListView list = new ListView(this);
        ArrayAdapter<String> adapter=new ArrayAdapter<String>(this, android.R.layout.simple_list_item_1, labels) {
            @Override public View getView(int index,View recycled,ViewGroup parent) {
                TextView row=(TextView)super.getView(index,recycled,parent);
                row.setTextColor(appearance.active.get("foreground"));
                return row;
            }
        };
        list.setAdapter(adapter);
        style(p->{ list.setDivider(new android.graphics.drawable.ColorDrawable(p.get("border")));
            list.setDividerHeight(dp(1)); adapter.notifyDataSetChanged(); });
        list.setOnItemClickListener((parent, v, i, item) -> select.accept(i));
        fill(body,list);
    }

    private void switchSession() {
        if(drawer!=null) drawer.show();
        else if(daemon!=null) sessions();
        else { terminal(); drawer.show(); }
    }

    private static List<TerminalRow> shells(Remote source) throws Exception {
        JSONArray rows=source.sessions();
        List<TerminalRow> result=new ArrayList<>();
        for(int i=0;i<rows.length();i++) {
            JSONObject row=rows.getJSONObject(i);
            result.add(TerminalRow.from(row));
        }
        return result;
    }

    private void selectShell(TerminalRow shell) {
        String address=shell==null?null:shell.address();
        if(drawer!=null && Objects.equals(id,address) && !livePane.finished()) {
            drawer.close();
            return;
        }
        chooseSession(address,shell==null?null:shell.cwd());
    }

    private void drawShells(TerminalDrawer panel,TerminalRow local,List<TerminalRow> rows,String message) {
        panel.reset();
        int working=0;
        for(TerminalRow shell:rows) if(shell.working()) working++;
        if(working>0) {
            panel.agents(working);
            for(TerminalRow shell:rows) if(shell.working())
                panel.add(shell.title(),shell.folder(),shell.address().equals(id),false,()->selectShell(shell));
            panel.endAgents();
        }
        panel.caption("This device");
        panel.add(local.title(),local.folder(),id==null,true,()->selectShell(null));
        if(daemon==null) return;
        if(working<rows.size() || !message.isEmpty()) panel.caption(hostName);
        for(TerminalRow shell:rows) if(!shell.working())
            panel.add(shell.title(),shell.folder(),shell.address().equals(id),false,()->selectShell(shell));
        if(!message.isEmpty()) panel.caption(message);
    }

    private void refreshDrawer() {
        TerminalDrawer panel=drawer;
        Remote source=daemon;
        TerminalRow local=TerminalRow.local(0,Build.MODEL);
        drawShells(panel,local,Collections.emptyList(),"Loading terminals…");
        pollDrawer(panel,source,++drawerRequest,null,null);
    }

    private void pollDrawer(TerminalDrawer panel,Remote source,int request,
                            TerminalRow previousLocal,List<TerminalRow> previous) {
        int pid=localPane==null?0:localPane.localPid();
        worker.execute(()->{
            TerminalRow local=TerminalRow.local(pid,Build.MODEL);
            try {
                List<TerminalRow> rows=source==null?Collections.emptyList():shells(source);
                ui.post(()->{
                    if(panel!=drawer || request!=drawerRequest || source!=daemon || isDestroyed()) return;
                    if(!rows.equals(previous) || !local.equals(previousLocal)) {
                        remoteSessions=rows.size();
                        updateCount();
                        drawShells(panel,local,rows,rows.isEmpty()?"No running terminals":"");
                    }
                    ui.postDelayed(()->{
                        if(active && panel==drawer && panel.panel.isShown() && request==drawerRequest
                                && source==daemon && !isDestroyed())
                            pollDrawer(panel,source,request,local,rows);
                    },3000);
                });
            } catch(Exception error) {
                ui.post(()->{
                    if(panel==drawer && request==drawerRequest && source==daemon && !isDestroyed())
                        drawShells(panel,local,Collections.emptyList(),Problems.describe(error));
                });
            }
        });
    }

    void sessions() {
        open(Screen.SESSIONS,"Terminals  /  "+hostName, this::home);
        commands.navigate("Terminal: Refresh sessions","reload list",this::sessions);
        header.addView(primary("+ Terminal",this::chooseFolder));
        LinearLayout actions=row();
        actions.setPadding(dp(10),dp(8),dp(10),dp(8));
        fill(actions,button("Files",this::browse));
        fill(actions,button("Settings",this::settings));
        fill(actions,button("Refresh",this::sessions));
        body.addView(actions);
        message("Loading live terminals…");
        Remote source=daemon;
        async("Cannot list sessions", () -> {
            List<TerminalRow> rows=shells(source);
            return () -> {
                message(rows.isEmpty() ? "Tap + Terminal to start a shell, or open Files to pick a folder." : "");
                remoteSessions=rows.size();
                rows.add(null);
                ListView list=new ListView(this);
                list.setPadding(dp(12),dp(4),dp(12),dp(12));
                list.setDivider(null);
                list.setDividerHeight(dp(6));
                ArrayAdapter<TerminalRow> adapter=new ArrayAdapter<TerminalRow>(this,0,rows) {
                    @Override public View getView(int index,View recycled,ViewGroup parent) {
                        TerminalRow shell=getItem(index);
                        return TerminalDrawer.entry(Workbench.this,shell==null?"Android shell":shell.title(),
                                shell==null?"This device":shell.cwd(),
                                Objects.equals(id,shell==null?null:shell.address()),shell==null,()->selectShell(shell));
                    }
                };
                list.setAdapter(adapter);
                style(p->adapter.notifyDataSetChanged());
                fill(body,list);
            };
        });
    }

    void chooseFolder() {
        Remote source=daemon;
        if(source!=null) new FolderPicker(this,source,root,true,path->openShell(source,path)).show();
    }

    private boolean starting;
    void openShell(Remote source, String directory) {
        if(starting || source!=daemon) return;
        starting=true;
        message("Starting shell in "+directory+"…");
        int token=page;
        worker.execute(()->{
            try {
                JSONObject info=source.openShell(directory);
                String address=info.getString("address"), cwd=info.getString("cwd");
                ui.post(()->{
                    starting=false;
                    if(source==daemon) {
                        remoteSessions++;
                        if(token==page) chooseSession(address,cwd);
                    }
                });
            } catch(Exception error) {
                ui.post(()->{
                    starting=false;
                    if(token==page) problem("Cannot open terminal",error);
                });
            }
        });
    }

    private void showDirectory(String cwd) {
        if(!cwd.isEmpty()) root=cwd;
        String project=new File(root).getName();
        connectionStatus.setText((project.isEmpty()?"/":project)+"  ·  "+hostName);
        connectionStatus.setContentDescription(id+"  ·  "+hostName+"  ·  "+root);
        connectionStatus.setTooltipText(root);
        tone(connectionStatus,"muted");
    }

    void terminalTitle(String title) {
        if(terminalHeading==null) return;
        // Keep the trusted host and project in a separate subtitle. Only the
        // heading may be set by OSC title sequences from a shell or TUI.
        String value=title==null?"":title.replaceAll("[\\p{Cc}\\p{Cf}]"," ").trim();
        if(value.isEmpty()) value=id==null?"Android shell":id;
        terminalHeading.setText(value);
    }

    private void terminalEnded() {
        remoteSessions=Math.max(0,remoteSessions-1);
        updateCount();
        connectionStatus.setText("Closed  ·  Choose a session");
        connectionStatus.setOnClickListener(v->switchSession());
    }

    void localEnded(int status) {
        connectionStatus.setText("Android shell exited ("+status+")");
        message("Tap the terminal to start a new Android shell.");
    }

    private void updateCount() {
        int count=1+remoteSessions;
        stackCount.setText(String.valueOf(count));
        stackCount.setContentDescription("Sessions, "+count);
    }

    private void terminalHeader(boolean remote,TerminalPane pane) {
        header.setPadding(dp(2),dp(4),dp(2),dp(4));
        LinearLayout center=column();
        center.setGravity(Gravity.CENTER_VERTICAL);
        terminalHeading=label("","foreground");
        terminalHeading.setTextSize(17);
        terminalHeading.setTypeface(Typeface.DEFAULT_BOLD);
        terminalHeading.setPaddingRelative(dp(14),0,dp(3),dp(3));
        terminalHeading.setGravity(Gravity.START);
        terminalHeading.setSingleLine();
        terminalHeading.setEllipsize(android.text.TextUtils.TruncateAt.END);
        terminalTitle(null);
        center.addView(terminalHeading,-1,-2);
        connectionStatus=label(remote?"Attaching  ·  "+hostName:"Local  ·  "+Build.MODEL,"muted");
        connectionStatus.setPaddingRelative(dp(14),0,dp(2),0);
        connectionStatus.setGravity(Gravity.START);
        connectionStatus.setSingleLine();
        connectionStatus.setTextSize(12);
        connectionStatus.setEllipsize(android.text.TextUtils.TruncateAt.MIDDLE);
        center.addView(connectionStatus,-1,-2);
        center.setOnClickListener(v->pane.showSize());
        center.setTooltipText("Terminal dimensions");
        fill(header,center);

        FrameLayout sessions=new FrameLayout(this);
        stackCount=label("","accent");
        stackCount.setTextSize(12);
        stackCount.setTypeface(Typeface.DEFAULT_BOLD);
        stackCount.setGravity(Gravity.CENTER);
        stackCount.setPadding(dp(9),dp(6),dp(10),dp(6));
        stackCount.setCompoundDrawablePadding(dp(4));
        stackCount.setCompoundDrawablesRelativeWithIntrinsicBounds(R.drawable.stack,0,0,0);
        style(p->{
            stackCount.setBackground(surface(p.get("selected"),20));
            stackCount.setCompoundDrawableTintList(android.content.res.ColorStateList.valueOf(p.get("accent")));
        });
        updateCount();
        sessions.setMinimumWidth(dp(48)); sessions.setMinimumHeight(dp(48));
        sessions.addView(stackCount,new FrameLayout.LayoutParams(-2,-2,Gravity.CENTER));
        sessions.setOnClickListener(v->switchSession());
        sessions.setTooltipText("Sessions");
        header.addView(sessions);
        header.addView(icon(R.drawable.commands,"Command palette",this::showCommands));
        ImageButton more=icon(R.drawable.more,"Terminal menu",()->{});
        more.setOnClickListener(v->showTerminalMenu(v,pane));
        header.addView(more);
    }

    private void showTerminalMenu(View anchor,TerminalPane pane) {
        pane.hidePad();
        Palette p=appearance.active;
        LinearLayout menu=column();
        menu.setPadding(dp(5),dp(7),dp(5),dp(7));
        ScrollView scroll=new ScrollView(this);
        scroll.addView(menu);
        PopupWindow popup=new PopupWindow(scroll,Math.min(dp(276),body.getWidth()-dp(16)),-2,true);
        terminalMenu=popup;
        popup.setOnDismissListener(()->terminalMenu=null);
        popup.setBackgroundDrawable(surface(p.get("popover"),16));
        popup.setOutsideTouchable(true);
        popup.setElevation(dp(9));
        popup.setInputMethodMode(PopupWindow.INPUT_METHOD_NOT_NEEDED);
        class Option {
            void add(int image,String title,Runnable action) {
                TextView line=new TextView(Workbench.this);
                line.setText(title); line.setTextColor(p.get("foreground")); line.setTextSize(15);
                line.setGravity(Gravity.CENTER_VERTICAL);
                line.setCompoundDrawablesRelativeWithIntrinsicBounds(image,0,0,0);
                line.setCompoundDrawableTintList(android.content.res.ColorStateList.valueOf(p.get("muted")));
                line.setCompoundDrawablePadding(dp(15));
                line.setPadding(dp(14),0,dp(10),0);
                touch(line,android.graphics.Color.TRANSPARENT,p.get("accent"));
                line.setOnClickListener(v->{popup.dismiss();action.run();});
                menu.addView(line,-1,-2);
            }
        }
        Option item=new Option();
        item.add(R.drawable.mobile_code,"Launcher",this::home);
        item.add(R.drawable.commands,"Command palette",this::showCommands);
        item.add(R.drawable.palette,"Appearance",appearance::show);
        item.add(R.drawable.editor,"Edit view.js",this::editor);
        item.add(R.drawable.folder,"Browse files",this::browse);
        item.add(R.drawable.settings,"LAN settings",this::settings);
        if(!pane.local()) item.add(R.drawable.retry,"Reload terminal",this::reloadTerminal);
        item.add(R.drawable.terminal,"Reset text size",pane::resetFont);
        TextView grid=new TextView(this);
        grid.setText(pane.dimensions());
        grid.setPadding(dp(14),dp(6),0,dp(6));
        grid.setTextSize(12); grid.setTextColor(p.get("muted"));
        menu.addView(grid);
        popup.showAsDropDown(anchor,-dp(5),0,Gravity.END);
    }

    void agents() {
        if(daemon!=null) new AgentChat(this,daemon,root).list();
    }

    void openChatFile(ChatFile file) {
        AgentChat.openFile(this,daemon,root,()->terminal(true),file);
    }

    void agentTerminal(String address,String cwd) {
        id=address;
        root=cwd;
        if(daemon instanceof Direct) store.remember(hostName,id);
        terminal(true);
    }

    void terminal() { terminal(false); }
    private void terminal(boolean compose) {
        open(Screen.TERMINAL,"Terminal",null);
        back=this::home;
        Launcher.record(this,"shell");
        boolean remote=id!=null && daemon!=null;
        if(!remote && (localPane==null || localPane.finished()))
            localPane=new TerminalPane(this,prefs,null,null);
        TerminalPane pane=!remote ? localPane : daemon instanceof Direct direct
                ? directPane(direct,id) : new TerminalPane(this,prefs,daemon,id);
        livePane=pane;
        if(compose && remote) avatars.attach(header);
        terminalHeader(remote,pane);
        pane.mount(body,compose && remote);
        if(compose && remote) {
            back=this::agents;
            AgentChat.composer(this,body,daemon,id);
        }
        commands.add("Terminal: Show dimensions","columns rows font size",pane::showSize);
        commands.add("Terminal: Reset text size","font zoom fit",pane::resetFont);
        commands.add("Terminal: Zoom in","font bigger increase text size",()->pane.onScale(1.15f));
        commands.add("Terminal: Zoom out","font smaller decrease text size",()->pane.onScale(1/1.15f));
        commands.add("Terminal: Show arrow keys","direction pad cursor",pane::showPad);
        commands.add("Terminal: Show keyboard","type input ime",pane::keyboard);
        if(remote) commands.navigate("Terminal: Reload terminal","refresh reconnect",this::reloadTerminal);
        if(remote) {
            if(daemon instanceof Direct) pane.view.post(()->watch(pane));
            else pane.view.post(()->poll(pane,-1,0,0));
        }
    }

    private void poll(TerminalPane pane,long cursor,long historyEnd,int retries) {
        if(pane.token!=page) return;
        if(!active) { ui.postDelayed(()->poll(pane,cursor,historyEnd,retries),500); return; }
        if(!(pane.connection instanceof Jegd connection)) return;
        async(() -> {
            long end=cursor<0 ? connection.read(pane.target,Long.MAX_VALUE).getLong("next") : historyEnd;
            JSONObject frame=connection.read(pane.target,cursor);
            long next=frame.getLong("next");
            JSONArray raw=frame.getJSONArray("bytes");
            byte[] bytes=new byte[raw.length()];
            for(int i=0;i<bytes.length;i++) bytes[i]=(byte)raw.getInt(i);
            boolean lost=frame.getBoolean("truncated");
            JSONObject info=frame.getJSONObject("info");
            String state=info.optString("status"), cwd=info.optString("cwd","");
            boolean running=state.equals("Running") || state.equals("Recovered");
            int history=(int)Math.min(bytes.length,Math.max(0,end-(next-bytes.length)));
            return () -> {
                boolean attaching=cursor<0 || retries>0 || !pane.isAttached();
                if(attaching) {
                    connectionStatus.setOnClickListener(null);
                    pane.setAttached(running);
                    if(running) pane.syncGrid();
                }
                if(attaching || !cwd.equals(root)) showDirectory(cwd);
                if(cursor<0 || lost || bytes.length>0) {
                    pane.receive(bytes,history,cursor<0 || lost);
                    if(lost) message("Older terminal output was truncated");
                }
                if(!running && bytes.length<16384) {
                    pane.setAttached(false);
                    terminalEnded();
                    message("Session ended. Open Sessions to select another terminal.");
                } else ui.postDelayed(()->poll(pane,next,end,0),bytes.length==0 ? 65 : 8);
            };
        },error->{
            if(retries>=4 || !Jegd.retryable(error)) {
                problem("Terminal disconnected",error);
                return;
            }
            pane.setAttached(false);
            connectionStatus.setText("Reconnecting to "+hostName+"…");
            tone(connectionStatus,"muted");
            ui.postDelayed(()->poll(pane,cursor,historyEnd,retries+1),500L<<retries);
        });
    }
}
