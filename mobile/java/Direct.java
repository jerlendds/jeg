package dev.jeg.mobile;

import java.io.*;
import java.net.*;
import java.nio.charset.StandardCharsets;
import java.security.*;
import java.security.cert.CertificateException;
import java.security.cert.X509Certificate;
import java.util.*;
import java.util.concurrent.ThreadLocalRandom;
import javax.net.ssl.*;
import org.json.*;

/** Version 1 of the direct jegd protocol. No Android dependencies, exercised on the JVM too. */
final class Direct extends Remote {
    static final int MAX_FRAME = 4 * 1024 * 1024;
    static final class Failure extends IOException {
        final String code;
        Failure(String code, String message) { super(message); this.code = code; }
    }

    static final class Target {
        final String host, fingerprint;
        final int port;
        Target(String host, int port, String fingerprint) throws IOException {
            if (!host.matches("[A-Za-z0-9.:-]{1,253}") || port < 1 || port > 65535 ||
                    !fingerprint.matches("[A-Za-z0-9_-]{43}"))
                throw new Failure("pair","Invalid endpoint or certificate. Use a fresh code from Jeg on your computer.");
            this.host=host;
            this.port=port;
            this.fingerprint=fingerprint;
        }
        String address() { return (host.contains(":") ? "["+host+"]" : host)+":"+port; }
    }

    static final class Ticket {
        final Target target;
        private final String code;
        Ticket(String input) throws IOException {
            String[] parts = input.trim().split("\\|",-1);
            if (parts.length!=5 || !parts[0].equals("JEG1") || !parts[2].matches("[0-9]{1,5}")
                    || !parts[4].matches("[A-Za-z0-9_-]{32}"))
                throw new Failure("pair","Expected the complete JEG1 pairing code from your computer.");
            target=new Target(parts[1],Integer.parseInt(parts[2]),parts[3]);
            code=parts[4];
        }
    }

    static final class Grant {
        final Target target;
        final String device;
        private final String token;
        Grant(Target target,String device,String token) {
            this.target=target; this.device=device; this.token=token;
        }
        Grant(JSONObject stored) throws Exception {
            this(new Target(stored.getString("host"),stored.getInt("port"),stored.getString("pin")),
                    stored.getString("device"), stored.getString("token"));
        }
        JSONObject forEncryption() throws JSONException {
            return new JSONObject().put("host",target.host).put("port",target.port)
                    .put("pin",target.fingerprint).put("device",device).put("token",token);
        }
    }

    static Grant pair(Ticket ticket, String name) throws Exception {
        try (Channel ch = new Channel(ticket.target)) {
            ch.write(command("pair").put("version",1).put("code",ticket.code).put("name",name));
            JSONObject reply=ch.read();
            return new Grant(ticket.target,reply.getString("device"),reply.getString("token"));
        }
    }

    // The out-of-band pairing code pins this exact self-signed leaf. The
    // credential is never sent until the TLS handshake has verified the pin.
    private static final class Pin implements X509TrustManager {
        final byte[] expected;
        Pin(Target target) { expected=Base64.getUrlDecoder().decode(target.fingerprint); }
        public void checkClientTrusted(X509Certificate[] chain,String type) throws CertificateException {
            throw new CertificateException("No client certificates");
        }
        public void checkServerTrusted(X509Certificate[] chain,String type) throws CertificateException {
            if (chain==null || chain.length!=1) throw new CertificateException("Expected one jegd certificate");
            chain[0].checkValidity();
            try {
                byte[] digest=MessageDigest.getInstance("SHA-256").digest(chain[0].getEncoded());
                if(!MessageDigest.isEqual(expected,digest)) throw new CertificateException("jegd certificate changed");
            } catch(NoSuchAlgorithmException e) { throw new CertificateException(e); }
        }
        public X509Certificate[] getAcceptedIssuers() { return new X509Certificate[0]; }
    }

    private static final class Channel implements Closeable {
        private final SSLSocket socket;
        private final DataInputStream in;
        private final DataOutputStream out;

        Channel(Target target) throws Exception {
            SSLContext context=SSLContext.getInstance("TLS");
            context.init(null,new TrustManager[]{new Pin(target)},null);
            socket=(SSLSocket)context.getSocketFactory().createSocket();
            try {
                socket.setSoTimeout(10000);
                socket.setTcpNoDelay(true);
                socket.connect(new InetSocketAddress(target.host,target.port),6500);
                List<String> protocols=new ArrayList<>(Arrays.asList(socket.getSupportedProtocols()));
                protocols.retainAll(Arrays.asList("TLSv1.3","TLSv1.2"));
                socket.setEnabledProtocols(protocols.toArray(new String[0]));
                socket.startHandshake();
                in=new DataInputStream(new BufferedInputStream(socket.getInputStream()));
                out=new DataOutputStream(new BufferedOutputStream(socket.getOutputStream()));
            } catch (Exception e) {
                close();
                for (Throwable cause=e;cause!=null;cause=cause.getCause()) {
                    if (cause instanceof CertificateException || cause instanceof SSLPeerUnverifiedException)
                        throw new Failure("identity","TLS identity check failed for "+target.address()+
                                ". Check the address and phone clock. If the host was rebuilt, pair again from the trusted computer.");
                }
                throw e;
            }
        }

        void write(JSONObject object) throws IOException {
            byte[] payload=object.toString().getBytes(StandardCharsets.UTF_8);
            if (payload.length>MAX_FRAME) throw new Failure("limit","Request exceeds the 4 MiB limit.");
            out.writeInt(payload.length); out.write(payload); out.flush();
        }

        JSONObject read() throws Exception {
            int n=in.readInt();
            if (n<1 || n>MAX_FRAME) throw new Failure("protocol","Invalid jegd frame size.");
            byte[] payload=new byte[n]; in.readFully(payload);
            JSONObject object=new JSONObject(new String(payload,StandardCharsets.UTF_8));
            if (object.has("error")) throw new Failure(object.getString("error"),object.getString("message"));
            return object.getJSONObject("ok");
        }

        void login(Grant grant) throws Exception {
            write(command("login").put("version",1).put("device",grant.device).put("token",grant.token));
            if (read().optInt("version",-1)!=1)
                throw new Failure("version","Restart jegd listen with the matching Linux build.");
        }

        public void close() {
            try { socket.close(); } catch (IOException ignored) {}
        }
    }

    private static JSONObject command(String op) throws JSONException { return new JSONObject().put("op",op); }

    final Grant grant;
    private volatile boolean closed;
    private Channel commands;
    private long lastUse;

    Direct(Grant grant) { this.grant=grant; }

    private synchronized JSONObject request(JSONObject req, boolean retryRead) throws Exception {
        for (int attempt=0;;attempt++) {
            if (closed) throw new Failure("closed","Disconnected.");
            boolean submitted=false;
            try {
                // Retire idle TLS connections before the server's read timeout.
                if (commands!=null && System.currentTimeMillis()-lastUse>120000L) {
                    commands.close();
                    commands=null;
                }
                if (commands==null) {
                    commands=new Channel(grant.target);
                    commands.login(grant);
                }
                submitted=true;
                commands.write(req);
                JSONObject reply=commands.read();
                lastUse=System.currentTimeMillis();
                return reply;
            } catch (Exception e) {
                if (commands!=null) commands.close();
                commands=null;
                if (e instanceof Failure || !(e instanceof IOException)) throw e;
                // Never replay a possibly completed input or save.
                if (!retryRead && submitted)
                    throw new Failure("uncertain","Connection lost. The action may have completed. Check the host before repeating it.");
                if (attempt>=1) throw e;
            }
        }
    }

    @Override JSONArray sessionList() throws Exception {
        return request(command("sessions"),true).getJSONArray("sessions");
    }
    @Override JSONObject openShell(String path) throws Exception {
        return request(command("open_shell").put("path",path),false);
    }
    @Override void send(String id,byte[] bytes) throws Exception {
        if (bytes.length>16384) throw new Failure("limit","Input exceeds 16 KiB.");
        request(command("send").put("id",id).put("data",Base64.getEncoder().encodeToString(bytes)),false);
    }
    @Override void resize(String id,int rows,int cols) throws Exception {
        request(command("resize").put("id",id).put("rows",rows).put("cols",cols),true);
    }

    private static List<String> strings(JSONArray data) throws JSONException {
        List<String> values=new ArrayList<>();
        for(int i=0;i<data.length();i++) values.add(data.getString(i));
        return values;
    }
    JSONObject agent(String kind,Object... fields) throws Exception {
        JSONObject action=new JSONObject().put("kind",kind);
        for(int i=0;i<fields.length;i+=2) action.put((String)fields[i],fields[i+1]);
        boolean read=kind.equals("events") || kind.equals("list") || kind.equals("history");
        return request(command("agent").put("action",action),read);
    }

    JSONArray editorPanes() throws Exception {
        return request(command("editor_panes"),true).getJSONArray("panes");
    }

    @Override String screenScope() { return grant.target.fingerprint; }

    static String contentHash(String source) throws GeneralSecurityException {
        byte[] digest=MessageDigest.getInstance("SHA-256").digest(source.getBytes(StandardCharsets.UTF_8));
        return Base64.getUrlEncoder().withoutPadding().encodeToString(digest);
    }

    JSONObject runScript(String screen,String source,String script,String input) throws Exception {
        return request(command("mobile_script").put("screen",screen).put("revision",contentHash(source))
                .put("script",script).put("input",new JSONTokener(input).nextValue()),false);
    }

    @Override JSONObject mobileMods(String revision) throws Exception {
        return request(command("mobile_mods").put("revision",revision),true);
    }
    @Override Places places() throws Exception {
        JSONObject data=request(command("locations"),true);
        JSONArray recent=data.optJSONArray("recent");
        return new Places(recent==null?Collections.emptyList():strings(recent),strings(data.getJSONArray("paths")));
    }
    List<String> locations() throws Exception {
        return strings(request(command("locations"),true).getJSONArray("paths"));
    }
    @Override List<String> list(String path) throws Exception {
        return strings(request(command("files").put("path",path),true).getJSONArray("entries"));
    }
    @Override Document open(String path) throws Exception {
        JSONObject value=request(command("read_file").put("path",path),true);
        return new Document(value.getString("text"),value.getString("revision"));
    }
    @Override synchronized String uploadImage(byte[] bytes,String extension) throws Exception {
        if(closed) throw new Failure("closed","Disconnected.");
        // The picker can suspend the terminal. A healthy watch stream says
        // nothing about the old command socket. Authenticate before uploading
        // and keep the new socket for the following (non-replayable) PTY input.
        JSONObject upload=command("paste_image").put("data",Base64.getEncoder().encodeToString(bytes));
        Channel fresh=new Channel(grant.target);
        try {
            fresh.login(grant);
            fresh.write(upload);
            String path=fresh.read().getString("path");
            if(commands!=null) commands.close();
            commands=fresh;
            lastUse=System.currentTimeMillis();
            return path;
        } catch(EOFException e) {
            throw new IOException("Image upload interrupted. Check the connection and restart the updated jegd listener.",e);
        } finally {
            if(commands!=fresh) fresh.close();
        }
    }

    JSONObject language(String path,String revision,int offset,String feature) throws Exception {
        if(closed) throw new Failure("closed","Disconnected.");
        // A cold language server must not monopolize the shared terminal channel.
        try(Channel channel=new Channel(grant.target)) {
            channel.login(grant);
            channel.socket.setSoTimeout(35000);
            channel.write(command("language").put("path",path).put("revision",revision)
                    .put("offset",offset).put("feature",feature));
            return channel.read();
        } catch(EOFException e) {
            throw new IOException("Update desktop Jeg and restart the jegd mobile listener.",e);
        }
    }

    String save(String path,String revision,String text) throws Exception {
        return request(command("save_file").put("path",path).put("revision",revision).put("text",text),false)
                .getString("revision");
    }

    record Position(String epoch,long cursor) {}

    interface Listener {
        void frame(byte[] data, int history, String cwd, boolean reset, boolean first, boolean truncated, boolean ended, Position position) throws Exception;
        void retry(int seconds, IOException error);
        void failed(Exception error);
    }

    /** One bounded, resumable push stream. Give the UI each frame before advancing its cursor. */
    final class Subscription implements Runnable, AutoCloseable {
        private final String id;
        private final Listener listener;
        private volatile Channel stream;
        private volatile boolean stopped;
        private final Thread thread;
        private String epoch="";
        private long cursor;

        Subscription(String id,Listener listener) {
            this(id,listener,null);
        }
        Subscription(String id,Listener listener,Position resume) {
            this.id=id; this.listener=listener;
            if(resume!=null) {
                epoch=resume.epoch();
                cursor=resume.cursor();
            }
            thread=new Thread(this,"jegd-stream");
        }
        void start() { thread.start(); }
        private void receive() throws Exception {
            try (Channel ch=new Channel(grant.target)) {
                stream=ch;
                if (closed || stopped) return;
                ch.login(grant);
                ch.write(command("watch").put("id",id).put("epoch",epoch).put("after",cursor));
                boolean first=true;
                while (!stopped && !closed) {
                    JSONObject event=ch.read();
                    boolean ended=event.getBoolean("closed");
                    byte[] data=Base64.getDecoder().decode(event.getString("data"));
                    if (stopped || closed) return;
                    int history=event.getInt("history");
                    if (history<0 || history>data.length) throw new Failure("protocol","Invalid terminal history.");
                    Position next=new Position(first ? event.getString("epoch") : epoch,event.getLong("next"));
                    listener.frame(data,history,event.optString("cwd",""),event.getBoolean("reset"),
                            first,event.getBoolean("truncated"),ended,next);
                    first=false;
                    epoch=next.epoch();
                    cursor=next.cursor();
                    failures=0;
                    if (ended) return;
                }
            } finally { stream=null; }
        }
        private int failures;
        @Override public void run() {
            while (!stopped && !closed) {
                try {
                    receive();
                    return;
                } catch (Exception e) {
                    if (closed || stopped) return;
                    if (!(e instanceof IOException error) || e instanceof Failure) {
                        listener.failed(e);
                        return;
                    }
                    int seconds=1<<Math.min(failures++,4);
                    listener.retry(seconds,error);
                    try { Thread.sleep(1000L*seconds+ThreadLocalRandom.current().nextInt(250)); }
                    catch (InterruptedException cancelled) { return; }
                }
            }
        }
        @Override public void close() {
            stopped=true;
            thread.interrupt();
            Channel ch=stream;
            if(ch!=null) ch.close();
        }
    }

    @Override public synchronized void close() {
        closed=true;
        if(commands!=null) commands.close();
    }
}
