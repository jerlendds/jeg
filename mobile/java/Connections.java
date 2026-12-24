package dev.jeg.mobile;

import android.Manifest;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.os.Build;
import android.text.InputType;
import android.widget.*;
import java.io.IOException;
import java.util.List;
import java.util.concurrent.ThreadLocalRandom;
import org.json.JSONArray;

/** The direct pairing, saved computer and automatic reconnect flows. */
final class Connections {
    static final int SCAN=27;
    private final Workbench host;
    private final DeviceStore store;
    private EditText code, name;
    private int settingsPage;

    Connections(Workbench host,DeviceStore store) { this.host=host; this.store=store; }

    void show() {
        LinearLayout body=host.open(Workbench.Screen.CONNECTIONS,"Connections",host::terminal);
        settingsPage=host.page;
        host.commands.add("Connections: Scan QR code","camera pair computer",this::scan);
        host.appearanceButton();
        ScrollView scroll=new ScrollView(host);
        LinearLayout form=host.column();
        form.setPadding(host.dp(14),host.dp(10),host.dp(14),host.dp(24));
        scroll.addView(form);
        host.fill(body,scroll);
        if(host.daemon!=null) {
            form.addView(host.label("●  "+host.hostName,"accent"));
            form.addView(host.button("Disconnect",()->{host.disconnect();host.terminal();}));
        }
        List<String> addresses=store.addresses();
        if(!addresses.isEmpty()) {
            form.addView(host.label("PAIRED COMPUTERS","accent"));
            for(String address:addresses) {
                LinearLayout line=host.row();
                host.fill(line,host.button(address,()->connect(address,null)));
                line.addView(host.button("Forget",()->forget(address)));
                form.addView(line);
            }
        }
        form.addView(host.label("PAIR A COMPUTER","accent"));
        form.addView(host.label("In Jeg on Linux, press Ctrl+Shift+P and choose “jeg: pair mobile device”. Show the QR code and keep the dialog open.","foreground"));
        name=host.field("Device name",Build.MODEL);
        form.addView(name);
        form.addView(host.primary("Scan QR code",this::scan));
        code=host.field("Paste JEG1 pairing code","");
        code.setInputType(InputType.TYPE_CLASS_TEXT|InputType.TYPE_TEXT_VARIATION_PASSWORD);
        code.setSaveEnabled(false);
        form.addView(code);
        form.addView(host.button("Pair with code",()->confirm(code.getText().toString())));
        form.addView(host.label("Only scan your own code. It works once and expires after five minutes. You can also use jegd pair in a terminal.","muted"));
        form.addView(host.label("DISPLAY","accent"));
        Button appearance=host.button("Appearance",host.appearance::show);
        host.style(p->appearance.setText("Appearance   ·   "+p.name));
        form.addView(appearance);
        form.addView(host.label("OTHER CONNECTIONS","accent"));
        form.addView(host.button("SSH settings",host::sshSettings));
    }

    private void forget(String address) {
        host.dialog().setTitle("Forget "+address+"?")
                .setMessage("Remove this phone’s saved login. To revoke its access on the computer, open “jeg: pair mobile device” and choose Revoke.")
                .setNegativeButton("Cancel",null)
                .setPositiveButton("Forget",(d,w)->{
                    if(host.daemon instanceof Direct && address.equals(host.hostName)) host.disconnect();
                    store.forget(address);
                    show();
                }).show();
    }

    private void scan() {
        if (host.checkSelfPermission(Manifest.permission.CAMERA)!=PackageManager.PERMISSION_GRANTED) {
            host.requestPermissions(new String[]{Manifest.permission.CAMERA},SCAN);
        } else startCamera();
    }
    void startCamera() {
        if (host.page==settingsPage) host.startActivityForResult(new Intent(host,PairScanner.class),SCAN);
    }
    void confirm(String value) {
        if (host.page!=settingsPage || value==null) return;
        String label=name.getText().toString().trim();
        if(label.isEmpty() || label.length()>32) {name.setError("Use a name with 1–32 characters");return;}
        try {
            Direct.Ticket ticket=new Direct.Ticket(value);
            String address=ticket.target.host;
            boolean loopback=address.startsWith("127.") || address.equals("::1") || address.equalsIgnoreCase("localhost");
            host.dialog().setTitle("Pair with "+ticket.target.address()+"?")
                    .setMessage((loopback ? "This address points to the phone. In Jeg on Linux, stop mobile access, choose a Wi-Fi address and generate a new code.\n\n" : "")+
                            "This phone will be able to control live shells and edit files across your Linux account. Project folders are shortcuts.")
                    .setNegativeButton("Cancel",null)
                    .setPositiveButton("Pair",(dialog,w)->{
                        if(!networkAllowed()) return;
                        code.setText("");
                        pending("Pairing with "+ticket.target.address());
                        int token=host.page;
                        host.worker.execute(()->{
                            try {
                                Direct.Grant grant=Direct.pair(ticket,label);
                                store.save(grant);
                                host.ui.post(()->{
                                    if(host.page==token) connect(grant.target.address(),null);
                                });
                            } catch(Exception e) {
                                host.ui.post(()->{ if(host.page==token) {show();host.problem("Cannot pair",e);} });
                            }
                        });
                    }).show();
        } catch(Exception e) {host.problem("Invalid pairing code",e);}
    }

    private boolean networkAllowed() {
        if (host.hasInternetPermission()) return true;
        host.problem("Cannot connect",new SecurityException("Network permission denied"));
        return false;
    }

    void restore() {
        String address=store.lastHost();
        if(address!=null && networkAllowed()) attempt(host.page,address,store.lastSession(),0);
    }

    private void pending(String text) {
        host.open(Workbench.Screen.CONNECTING,"Connect",this::show);
        host.message(text+"…");
    }

    private void connect(String address,String session) {
        if (!networkAllowed()) return;
        pending("Connecting to "+address);
        attempt(host.page,address,session,0);
    }

    private void attempt(int token,String address,String session,int retries) {
        if (host.page!=token) return;
        host.message("Connecting to "+address+"…");
        host.worker.execute(()->{
            Direct next;
            try { next=new Direct(store.load(address)); }
            catch(Exception e) {
                host.ui.post(()->{ if(host.page==token) host.problem("Cannot unlock saved device. Pair again.",e); });
                return;
            }
            try {
                JSONArray rows=next.sessions();
                host.ui.post(()->{
                    if(host.page!=token) {new Thread(next::close).start();return;}
                    host.connected(next,rows,session);
                });
            } catch(Exception e) {
                next.close();
                host.ui.post(()->{
                    if(host.page!=token) return;
                    if(e instanceof IOException && !(e instanceof Direct.Failure) && !Problems.socketDenied(e)) {
                        int seconds=1<<Math.min(retries,4);
                        host.message("Cannot reach "+address+". Retrying in "+seconds+" s. Check the network and mobile access in Jeg.");
                        host.ui.postDelayed(()->attempt(token,address,session,retries+1),
                                seconds*1000L+ThreadLocalRandom.current().nextInt(250));
                    } else {
                        if (address.equals(store.lastHost())) store.disconnect();
                        host.problem("Cannot connect",e);
                    }
                });
            }
        });
    }
}
