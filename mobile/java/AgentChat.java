package dev.jeg.mobile;

import android.graphics.Typeface;
import android.view.*;
import android.widget.*;
import java.io.File;
import java.util.*;
import org.json.*;

/** A page owns its polling cursor. Codex and PTYs stay on the computer. */
final class AgentChat {
    private final Workbench host;
    private final Remote remote;
    private final Direct direct;
    private final String root;
    private String thread,epoch,older;
    private long after;
    private int page;
    private AgentTranscript transcript;
    private ListView messages;
    private final ArrayList<AgentTranscript.Entry> rows=new ArrayList<>();
    private final Messages adapter=new Messages();
    private Button send,stop,approval,history;
    private EditText input;
    private JSONArray pending;
    private boolean submitting;
    private static final String[] PROVIDERS={"codex","claude","opencode","gemini","shell"};

    AgentChat(Workbench host,Remote remote,String root) {
        this.host=host;
        this.remote=remote;
        this.root=root;
        direct=remote instanceof Direct d?d:null;
    }

    void list() {
        LinearLayout body=host.open(Workbench.Screen.CHAT,"Agent chat",host::home);
        host.headerButton("Refresh",this::list);
        ScrollView scroll=new ScrollView(host);
        LinearLayout content=host.column();
        content.setPadding(host.dp(12),host.dp(10),host.dp(12),host.dp(24));
        scroll.addView(content);
        host.fill(body,scroll);
        if(direct!=null) {
            content.addView(host.primary("New Codex conversation",()->folder(null)));
            content.addView(host.button("Start agent in terminal",()->host.dialog()
                    .setTitle("New terminal").setItems(new String[]{"Codex","Claude Code","OpenCode","Gemini CLI","Shell"},
                        (d,i)->folder(PROVIDERS[i])).show()));
        }
        content.addView(host.label("Live terminals · "+host.hostName,"accent"));
        LinearLayout terminals=host.column();
        content.addView(terminals);
        host.async("Cannot list terminals",()->{
            JSONArray sessions=remote.sessions();
            return ()->{
                for(int i=0;i<sessions.length();i++) {
                    JSONObject session=sessions.optJSONObject(i);
                    String id=session.optString("address"),cwd=session.optString("cwd");
                    String name=session.optString("process");
                    JSONObject agent=session.optJSONObject("agent");
                    if(agent!=null && agent.optJSONObject("report")!=null) {
                        JSONObject report=agent.optJSONObject("report");
                        name=report.optString("program")+" · "+report.optString("status");
                    }
                    terminals.addView(link(name+" · "+id+"\n"+cwd,()->host.agentTerminal(id,cwd)));
                    if(direct!=null && !session.isNull("thread"))
                        terminals.addView(link("Chat with this Codex thread",()->resume(session.optString("thread"))));
                }
                if(terminals.getChildCount()==0) terminals.addView(host.label("No active terminals","muted"));
            };
        });
        if(direct!=null) {
            content.addView(host.label("Codex conversations","accent"));
            conversations(content,null);
        } else content.addView(host.label("Pair over LAN to start providers or browse Codex history.","muted"));
    }

    private Button link(String text,Runnable action) {
        Button b=host.button(text,action);
        b.setGravity(Gravity.START|Gravity.CENTER_VERTICAL);
        b.setMaxLines(3);
        b.setEllipsize(android.text.TextUtils.TruncateAt.END);
        return b;
    }

    private void conversations(LinearLayout content,String cursor) {
        host.async("Cannot load Codex conversations",()->{
            JSONObject result=direct.agent("list","cursor",cursor);
            JSONArray data=result.getJSONArray("data"),loaded=result.getJSONArray("loaded");
            Set<String> live=new HashSet<>();
            for(int i=0;i<loaded.length();i++) live.add(loaded.getString(i));
            return ()->{
                for(int i=0;i<data.length();i++) {
                    JSONObject t=data.optJSONObject(i);
                    String id=t.optString("id");
                    String title=AgentTranscript.string(t,"name");
                    if(title.isEmpty()) title=t.optString("preview","");
                    if(title.isEmpty()) title=id;
                    String label=(live.contains(id)?"● ":"")+title.replace('\n',' ')+"\n"+t.optString("cwd");
                    content.addView(link(label,()->resume(id)));
                }
                if(data.length()==0 && cursor==null) content.addView(host.label("No saved conversations","muted"));
                if(!result.isNull("nextCursor")) {
                    Button more=host.button("More conversations",()->{});
                    more.setOnClickListener(v->{content.removeView(v);conversations(content,result.optString("nextCursor"));});
                    content.addView(more);
                }
            };
        });
    }

    private void folder(String provider) {
        new FolderPicker(host,remote,root,false,cwd->{
            host.message("Starting "+(provider==null?"Codex":provider)+"…");
            host.async("Cannot start agent",()->{
                if(provider==null) {
                    JSONObject r=direct.agent("start","cwd",cwd);
                    return ()->open(r,null);
                }
                JSONObject r=direct.agent("terminal","provider",provider,"cwd",cwd);
                return ()->host.agentTerminal(r.optString("address"),cwd);
            });
        }).show();
    }

    void resume(String id) {
        host.message("Opening Codex…");
        host.async("Cannot resume Codex",()->{
            JSONObject r=direct.agent("resume","thread",id);
            JSONObject data=direct.agent("history","thread",id);
            return ()->open(r,data);
        });
    }

    private void open(JSONObject result,JSONObject data) {
        JSONObject t=result.optJSONObject("thread");
        thread=t.optString("id");
        epoch=result.optString("epoch");
        after=result.optLong("next");
        transcript=new AgentTranscript(t.optString("cwd"));
        submitting=false;
        rows.clear();
        LinearLayout body=host.open(Workbench.Screen.CHAT,"Codex",this::list);
        page=host.page;
        host.headerButton("Terminal",()->terminal(transcript.cwd,result.optBoolean("proxy")));
        host.headerButton("Files",()->new SourceEditor(host,direct,transcript.cwd,()->restore()));
        TextView dir=host.label(transcript.cwd,"muted");
        dir.setSingleLine();
        dir.setEllipsize(android.text.TextUtils.TruncateAt.START);
        body.addView(dir);
        history=host.button("Earlier messages",this::earlier);
        history.setVisibility(View.GONE);
        body.addView(history);
        messages=new ListView(host);
        messages.setDivider(null);
        messages.setAdapter(adapter);
        messages.setOnItemClickListener((parent,v,i,id)->detail(rows.get(i)));
        host.fill(body,messages);
        approval=host.primary("Review request",this::review);
        approval.setVisibility(View.GONE);
        body.addView(approval);
        LinearLayout bar=host.row();
        input=field(host,"Message Codex");
        host.fill(bar,input);
        stop=host.button("Stop",this::stop);
        bar.addView(stop);
        send=host.primary("Send",this::send);
        bar.addView(send);
        body.addView(bar);
        if(data!=null) load(data);
        update(true);
        poll(page);
    }

    private void restore() {
        if(transcript.rows.isEmpty()) list();
        else { list(); resume(thread); }
    }

    private void terminal(String cwd,boolean shared) {
        if(shared && !transcript.rows.isEmpty()) {
            String id=thread;
            host.dialog().setTitle("Open terminal").setItems(new String[]{"This Codex conversation","New project shell"},(d,i)->{
                if(i==1) host.openShell(remote,cwd);
                else host.async("Cannot attach Codex terminal",()->{
                    JSONObject r=direct.agent("attach","thread",id);
                    return ()->{
                        host.chooseSession(r.optString("address"),cwd);
                        host.commands.navigate("Agents: Return to Codex chat","thread conversation",()->resume(id));
                    };
                });
            }).show();
            return;
        }
        host.dialog().setTitle("Project terminal").setMessage("Open a separate shell in "+cwd+"? Codex continues on the PC.")
            .setNegativeButton("Cancel",null).setPositiveButton("Open",(d,i)->host.openShell(remote,cwd)).show();
    }

    private static EditText field(Workbench host,String hint) {
        EditText edit=host.field(hint,"");
        edit.setSingleLine(false);
        edit.setMaxLines(5);
        edit.setHorizontallyScrolling(false);
        return edit;
    }

    private void load(JSONObject data) {
        older=AgentTranscript.string(data,"nextCursor");
        history.setVisibility(older.isEmpty()?View.GONE:View.VISIBLE);
        try { transcript.history(data.getJSONArray("data")); }
        catch(JSONException e) { host.problem("Cannot read history",e); }
    }

    private void earlier() {
        String id=thread,cursor=older;
        int count=rows.size();
        host.async("Cannot read older turns",()->{
            JSONObject data=direct.agent("history","thread",id,"cursor",cursor);
            return ()->{load(data); update(false);messages.setSelection(Math.max(0,rows.size()-count));};
        });
    }

    private void poll(int token) {
        if(token!=host.page || remote!=host.daemon) return;
        if(!host.active) { host.ui.postDelayed(()->poll(token),700); return; }
        String id=thread,key=epoch;
        long cursor=after;
        host.worker.execute(()->{
            if(host.page!=token) return;
            try {
                JSONObject r=direct.agent("events","thread",id,"epoch",key,"after",cursor);
                host.ui.post(()->{
                    if(host.page!=token) return;
                    if(r.optBoolean("reset")) { resume(id);return; }
                    try {
                        JSONArray events=r.getJSONArray("events");
                        for(int i=0;i<events.length();i++) transcript.event(events.getJSONObject(i));
                        pending=r.getJSONArray("pending");
                        after=r.getLong("next");
                        approval.setVisibility(pending.length()>0?View.VISIBLE:View.GONE);
                        update(messages.getLastVisiblePosition()>=rows.size()-2);
                    } catch(JSONException e) { host.problem("Unexpected Codex event",e);return; }
                    host.ui.postDelayed(()->poll(token),transcript.turn==null?1100:180);
                });
            } catch(Exception e) {
                host.ui.post(()->{
                    if(host.page!=token) return;
                    host.message("Chat disconnected · retrying in 4s · "+Problems.describe(e));
                    host.ui.postDelayed(()->{if(host.page==token){host.message("");poll(token);}},4000);
                });
            }
        });
    }

    private void update(boolean bottom) {
        send.setText(transcript.turn==null?"Send":"Steer");
        stop.setVisibility(transcript.turn==null?View.GONE:View.VISIBLE);
        if(!transcript.changed) return;
        transcript.changed=false;
        rows.clear();
        rows.addAll(transcript.rows.values());
        adapter.notifyDataSetChanged();
        if(bottom && !rows.isEmpty()) messages.setSelection(rows.size()-1);
    }

    private void send() {
        String text=input.getText().toString(),turn=transcript.turn,id=thread;
        if(submitting || text.trim().isEmpty()) return;
        submitting=true;
        send.setEnabled(false);
        host.async("Cannot send",()->{
            try {
                JSONObject result=direct.agent("send","thread",id,"text",text,"turn",turn);
                return ()->{
                    submitting=false;
                    send.setEnabled(true);
                    if(text.contentEquals(input.getText())) input.setText("");
                    host.message("");
                    if(result.optJSONObject("turn")!=null) transcript.turn=result.optJSONObject("turn").optString("id");
                    update(true);
                };
            } catch(Exception e) {
                return ()->{submitting=false;send.setEnabled(true);host.problem("Cannot send",e);};
            }
        });
    }

    private void stop() {
        String id=thread,turn=transcript.turn;
        if(turn!=null) host.async("Cannot interrupt",()->{
            direct.agent("stop","thread",id,"turn",turn);
            return ()->host.message("Interrupt requested");
        });
    }

    private void review() {
        JSONObject request=pending.optJSONObject(0);
        if(request==null) return;
        JSONObject p=request.optJSONObject("params");
        String ticket=request.optString("ticket");
        String details=p.toString();
        String item=p.optString("itemId");
        for(var entry:transcript.rows.entrySet()) if(!item.isEmpty() && entry.getKey().startsWith(item))
            details+="\n\n"+entry.getValue().body();
        host.dialog().setTitle(request.optString("method").contains("fileChange")?"Allow file changes?":"Run command?")
            .setMessage(details).setPositiveButton("Allow once",(d,i)->decide(ticket,true))
            .setNegativeButton("Decline",(d,i)->decide(ticket,false)).setNeutralButton("Later",null).show();
    }

    private void decide(String ticket,boolean accept) {
        String id=thread;
        host.async("Cannot answer request",()->{
            direct.agent("decide","thread",id,"ticket",ticket,"accept",accept);
            return ()->approval.setVisibility(View.GONE);
        });
    }

    private void detail(AgentTranscript.Entry entry) {
        TextView text=new TextView(host);
        text.setText(entry.body());
        text.setTextIsSelectable(true);
        text.setTypeface(Typeface.MONOSPACE);
        text.setTextColor(host.appearance.active.get("foreground"));
        text.setPadding(host.dp(14),host.dp(8),host.dp(14),host.dp(8));
        ScrollView scroll=new ScrollView(host);
        scroll.addView(text);
        var dialog=host.dialog().setTitle(entry.title()).setView(scroll).setNegativeButton("Close",null);
        if(entry.path()!=null) dialog.setPositiveButton("Open file",(d,i)->{
            String path=entry.path().startsWith("/")?entry.path():new File(transcript.cwd,entry.path()).getPath();
            host.async("Cannot open "+path,()->{
                Remote.Document doc=remote.open(path);
                return ()->new SourceEditor(host,remote,transcript.cwd,this::restore,path,doc);
            });
        });
        dialog.show();
    }

    private final class Messages extends BaseAdapter {
        public int getCount(){return rows.size();}
        public Object getItem(int i){return rows.get(i);}
        public long getItemId(int i){return i;}
        public View getView(int i,View recycled,ViewGroup parent) {
            LinearLayout line=(LinearLayout)recycled;
            if(line==null) {
                line=host.column();
                line.setPadding(host.dp(14),host.dp(10),host.dp(14),host.dp(12));
                TextView title=new TextView(host);
                title.setTypeface(Typeface.DEFAULT_BOLD);
                title.setTextSize(13);
                line.addView(title);
                TextView body=new TextView(host);
                body.setTextSize(15);
                body.setPadding(0,host.dp(5),0,0);
                line.addView(body);
            }
            var entry=rows.get(i);
            TextView title=(TextView)line.getChildAt(0),body=(TextView)line.getChildAt(1);
            title.setText(entry.title());
            title.setTextColor(host.appearance.active.get("accent"));
            body.setText(entry.body());
            body.setTextColor(host.appearance.active.get("foreground"));
            boolean user=entry.title().equals("You"),message=user || entry.title().equals("Codex");
            line.setBackgroundColor(host.appearance.active.get(user?"selected":"chrome"));
            body.setTypeface(message?Typeface.DEFAULT:Typeface.MONOSPACE);
            body.setMaxLines(message?100:5);
            body.setEllipsize(android.text.TextUtils.TruncateAt.END);
            return line;
        }
    }

    static void share(Workbench host,Direct direct,String key,String source) {
        host.async("Cannot list conversations",()->{
            JSONArray data=direct.agent("list").getJSONArray("data");
            JSONArray filtered=new JSONArray();
            String[] labels=new String[data.length()];
            boolean[] checked=new boolean[data.length()];
            for(int i=0;i<data.length();i++) {
                JSONObject t=data.getJSONObject(i);
                String title=AgentTranscript.string(t,"name");
                if(title.isEmpty()) title=t.optString("id");
                labels[i]=title+" · "+t.optString("cwd");
                filtered.put(new JSONObject().put("id",t.getString("id")).put("title",title)
                    .put("cwd",t.getString("cwd")).put("status",t.optJSONObject("status")==null?"unknown":t.getJSONObject("status").optString("type")));
            }
            return ()->host.dialog().setTitle("Share titles, folders, IDs and status")
                .setMultiChoiceItems(labels,checked,(d,i,value)->checked[i]=value)
                .setNegativeButton("Cancel",null).setPositiveButton("Open",(d,i)->{
                    JSONArray chosen=new JSONArray();
                    for(int j=0;j<checked.length;j++) if(checked[j]) chosen.put(filtered.opt(j));
                    if(host.daemon==direct) host.launchScreen(key,source,null,chosen);
                }).show();
        });
    }

    static void confirmMessage(Workbench host,Direct direct,JSONArray allowed,String id,String text) {
        if(id==null || text==null || text.length()>4096 || text.trim().isEmpty()) return;
        for(int i=0;i<allowed.length();i++) {
            JSONObject t=allowed.optJSONObject(i);
            if(!id.equals(t.optString("id"))) continue;
            host.dialog().setTitle("Send mod message to Codex?")
                .setMessage(t.optString("title")+"\n"+t.optString("cwd")+"\n"+id+"\n\n"+text)
                .setNegativeButton("Cancel",null).setPositiveButton("Send",(d,j)->{
                    if(host.daemon!=direct) return;
                    host.async("Cannot send to Codex",()->{
                        direct.agent("resume","thread",id);
                        direct.agent("send","thread",id,"text",text);
                        return ()->host.toast("Sent to Codex");
                    });
                }).show();
            return;
        }
    }

    static void composer(Workbench host,LinearLayout body,Remote remote,String id) {
        LinearLayout bar=host.row();
        EditText field=field(host,"Send to PTY · "+id);
        host.fill(bar,field);
        bar.addView(host.primary("Send",()->{
            String text=field.getText().toString();
            if(text.trim().isEmpty()) return;
            if(text.chars().anyMatch(c->Character.isISOControl(c) && c!='\n')) {
                host.toast("Use the terminal for control keys.");return;
            }
            host.dialog().setTitle("Send to terminal "+id+"?").setMessage("This presses Enter and can execute shell commands.\n\n"+text)
                .setNegativeButton("Cancel",null).setPositiveButton("Send",(d,i)->host.async("Cannot send to terminal",()->{
                    remote.send(id,text.contains("\n")?"\033[200~"+text+"\033[201~\r":text+"\r");
                    return ()->{if(text.contentEquals(field.getText())) field.setText("");};
                })).show();
        }));
        bar.addView(host.button("Keys",host::terminal));
        body.addView(bar);
    }
}
