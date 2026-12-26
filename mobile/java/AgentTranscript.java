package dev.jeg.mobile;

import java.util.*;
import org.json.*;

/** Merge persisted turns and replayable live items by id. */
final class AgentTranscript {
    record Entry(String title,String body,String path) {}
    final LinkedHashMap<String,Entry> rows=new LinkedHashMap<>();
    String turn;
    String cwd;
    boolean changed;
    private final Set<String> complete=new HashSet<>();

    AgentTranscript(String cwd) { this.cwd=cwd; }

    static String string(JSONObject obj,String key) {
        return obj==null || obj.isNull(key)?"":obj.optString(key);
    }

    private void put(String key,String title,String body,String path) {
        if(body.length()>64000) body="…"+body.substring(body.length()-64000);
        Entry entry=new Entry(title,body,path);
        if(!entry.equals(rows.put(key,entry))) changed=true;
    }

    private void item(JSONObject item,boolean done) throws JSONException {
        String id=item.getString("id");
        if(complete.contains(id)) return;
        if(done) complete.add(id);
        String type=item.getString("type");
        switch(type) {
            case "userMessage" -> {
                StringBuilder text=new StringBuilder();
                JSONArray content=item.getJSONArray("content");
                for(int i=0;i<content.length();i++) {
                    JSONObject part=content.getJSONObject(i);
                    String kind=part.optString("type");
                    if(kind.equals("image") || kind.equals("localImage")) text.append("[Image]\n");
                    else text.append(part.optString("text","["+kind+"]"));
                }
                put(id,"You",text.toString(),null);
            }
            case "agentMessage" -> put(id,"Codex",string(item,"text"),null);
            case "commandExecution" -> put(id,"Command · "+item.optString("status"),
                    item.optString("command")+"\n"+string(item,"aggregatedOutput"),null);
            case "fileChange" -> {
                JSONArray changes=item.getJSONArray("changes");
                for(int i=0;i<changes.length();i++) {
                    JSONObject change=changes.getJSONObject(i);
                    String path=change.getString("path");
                    put(id+i,"File · "+path,change.optString("diff"),path);
                }
            }
            case "plan" -> put(id,"Plan",string(item,"text"),null);
            case "reasoning" -> { /* Private reasoning is never displayed. */ }
            default -> put(id,type,item.optString("tool",item.optString("status",done?"Completed":"Working…")),null);
        }
    }

    void history(JSONArray data) throws JSONException {
        LinkedHashMap<String,Entry> newer=new LinkedHashMap<>(rows);
        rows.clear();
        for(int i=data.length()-1;i>=0;i--) {
            JSONObject t=data.getJSONObject(i);
            boolean active="inProgress".equals(t.optString("status"));
            if(active) turn=t.getString("id");
            JSONArray items=t.getJSONArray("items");
            for(int j=0;j<items.length();j++) item(items.getJSONObject(j),!active);
            if(t.optJSONObject("error")!=null) put(t.getString("id"),"Error",t.getJSONObject("error").optString("message"),null);
        }
        rows.putAll(newer);
        changed=true;
    }

    void event(JSONObject event) throws JSONException {
        JSONObject p=event.getJSONObject("params");
        String method=event.getString("method");
        switch(method) {
            case "turn/started" -> turn=p.getJSONObject("turn").getString("id");
            case "turn/completed" -> {
                JSONObject t=p.getJSONObject("turn");
                if(t.getString("id").equals(turn)) turn=null;
                if(t.optJSONObject("error")!=null) put(t.getString("id"),"Error",t.getJSONObject("error").optString("message"),null);
            }
            case "turn/diff/updated" -> put("diff:"+p.optString("turnId"),"Turn diff",p.optString("diff"),null);
            case "item/started","item/completed" -> item(p.getJSONObject("item"),method.endsWith("completed"));
            case "item/agentMessage/delta","item/commandExecution/outputDelta" -> {
                String id=p.getString("itemId");
                if(complete.contains(id)) return;
                Entry old=rows.get(id);
                put(id,old==null?(method.contains("agentMessage")?"Codex":"Command"):old.title,
                    (old==null?"":old.body)+p.getString("delta"),null);
            }
            case "error" -> put("error:"+p.optString("turnId"),"Error",p.getJSONObject("error").optString("message"),null);
        }
    }
}
