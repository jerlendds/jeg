package dev.jeg.mobile;

import java.util.List;
import org.json.JSONArray;

/** Operations shared by direct TLS and the existing SSH connection. */
abstract class Remote implements AutoCloseable {
    abstract JSONArray sessions() throws Exception;
    final void send(String id, String text) throws Exception {
        send(id, text.getBytes(java.nio.charset.StandardCharsets.UTF_8));
    }
    abstract void send(String id, byte[] bytes) throws Exception;
    abstract void resize(String id, int rows, int cols) throws Exception;
    abstract List<String> list(String directory) throws Exception;
    abstract Document open(String path) throws Exception;
    @Override public abstract void close();

    static final class Document {
        final String text, revision;
        Document(String text, String revision) { this.text = text; this.revision = revision; }
    }
}
