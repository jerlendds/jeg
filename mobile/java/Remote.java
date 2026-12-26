package dev.jeg.mobile;

import java.util.List;
import org.json.JSONArray;

/** Operations shared by direct TLS and the existing SSH connection. */
abstract class Remote implements AutoCloseable {
    abstract String screenScope() throws Exception;
    abstract org.json.JSONObject mobileMods(String revision) throws Exception;
    record Places(List<String> recent,List<String> shortcuts) {}
    abstract Places places() throws Exception;
    abstract org.json.JSONObject openShell(String directory) throws Exception;
    abstract JSONArray sessionList() throws Exception;

    // SSH List includes retained history. Match jeg_core::Status::live on both transports.
    final JSONArray sessions() throws Exception {
        JSONArray rows=sessionList(),live=new JSONArray();
        for(int i=0;i<rows.length();i++) {
            var row=rows.optJSONObject(i);
            if(row==null) continue;
            String status=row.optString("status");
            if(status.equals("Running") || status.equals("Recovered")) live.put(row);
        }
        return live;
    }
    final void send(String id, String text) throws Exception {
        send(id, text.getBytes(java.nio.charset.StandardCharsets.UTF_8));
    }
    abstract void send(String id, byte[] bytes) throws Exception;
    abstract void resize(String id, int rows, int cols) throws Exception;
    abstract List<String> list(String directory) throws Exception;
    final String[] themeEntries(String directory,boolean extensions) throws Exception {
        java.util.ArrayList<String> names=new java.util.ArrayList<>();
        for(String entry:list(directory)) {
            if(!entry.endsWith(extensions?"/":".json")) continue;
            String name=extensions?entry.substring(0,entry.length()-1):entry;
            if(name.isEmpty() || name.startsWith(".") || name.contains("/") || name.contains("\\")
                    || name.chars().anyMatch(Character::isISOControl)) continue;
            names.add(name);
        }
        return names.toArray(new String[0]);
    }

    abstract String uploadImage(byte[] bytes,String extension) throws Exception;
    abstract Document open(String path) throws Exception;
    @Override public abstract void close();

    static final class Document {
        final String text, revision;
        Document(String text, String revision) { this.text = text; this.revision = revision; }
    }
}
