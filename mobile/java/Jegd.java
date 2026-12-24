package dev.jeg.mobile;

import com.jcraft.jsch.*;
import org.json.*;
import java.io.*;
import java.nio.ByteBuffer;
import java.nio.charset.StandardCharsets;
import java.security.MessageDigest;
import java.util.*;

final class Jegd extends Remote {
    private final Session session;
    private final String socket;

    final String fingerprint;

    static String endpoint(String host, int port) {
        return "[" + host.trim().toLowerCase(Locale.ROOT) + "]:" + port;
    }

    static final class Changed extends IOException {
        final String endpoint, saved, received;
        Changed(String endpoint, String saved, String received) {
            super("Host key changed for " + endpoint);
            this.endpoint = endpoint;
            this.saved = saved;
            this.received = received;
        }
    }

    private static final class Pin implements HostKeyRepository {
        final String expected;
        String received;
        Pin(String expected) { this.expected = expected; }
        public int check(String host, byte[] key) {
            try {
                String hash = Base64.getEncoder().withoutPadding().encodeToString(
                        MessageDigest.getInstance("SHA-256").digest(key));
                String candidate = "SHA256:" + hash;
                String trusted = expected == null ? received : expected;
                received = candidate;
                return trusted == null || trusted.equals(candidate) ? OK : CHANGED;
            } catch (Exception e) { return CHANGED; }
        }
        public String getKnownHostsRepositoryID() { return "Jeg LAN settings"; }
        public HostKey[] getHostKey() { return new HostKey[0]; }
        public HostKey[] getHostKey(String host, String type) { return getHostKey(); }
        public void add(HostKey key, UserInfo info) {}
        public void remove(String host, String type) {}
        public void remove(String host, String type, byte[] key) {}
    }

    Jegd(String host, int port, String user, String pin, String socket, String password, byte[] key) throws Exception {
        if (host.isEmpty() || user.isEmpty() || port < 1 || port > 65535 ||
                (!socket.isEmpty() && !socket.startsWith("/")))
            throw new IOException("Check host, port, user and absolute socket path");
        this.socket = socket;
        JSch client = new JSch();
        Pin verifier = new Pin(pin);
        client.setHostKeyRepository(verifier);
        if (key != null) client.addIdentity("Jeg", key, null, password.isEmpty() ? null : password.getBytes(StandardCharsets.UTF_8));
        session = client.getSession(user, host, port);
        session.setConfig("StrictHostKeyChecking", "yes");
        session.setConfig("PreferredAuthentications", key == null ? "password" : "publickey");
        session.setConfig("server_host_key", "ecdsa-sha2-nistp256");
        session.setConfig("kex", "ecdh-sha2-nistp256");
        if (key == null) session.setPassword(password);
        try {
            session.connect(10000);
            fingerprint = verifier.received;
            if (fingerprint == null) throw new IOException("Could not verify SSH identity");
            session.setTimeout(15000);
            session.setServerAliveInterval(10000);
        } catch (Exception e) {
            close();
            if (pin != null && verifier.received != null && !pin.equals(verifier.received))
                throw new Changed(endpoint(host,port), pin, verifier.received);
            throw e;
        }
    }

    public void close() { session.disconnect(); }

    static JSONObject exchange(InputStream input, OutputStream output, Object request) throws Exception {
        byte[] body = new JSONArray().put(1).put(request).toString().getBytes(StandardCharsets.UTF_8);
        DataOutputStream out = new DataOutputStream(output);
        out.writeInt(body.length);
        out.write(body);
        out.flush();
        DataInputStream in = new DataInputStream(input);
        int size = in.readInt();
        if (size < 1 || size > 4194304) throw new IOException("Invalid jegd frame length");
        byte[] data = new byte[size];
        in.readFully(data);
        JSONArray reply = new JSONArray(new String(data, StandardCharsets.UTF_8));
        if (reply.getInt(0) != 1) throw new IOException("Incompatible jegd protocol");
        JSONObject result = reply.getJSONObject(1);
        if (result.has("Err")) throw new IOException(result.getString("Err"));
        return result.getJSONObject("Ok");
    }

    // A fixed command keeps both the socket path and all protocol data out of shell syntax.
    // This also works with unprivileged sshd, which denies streamlocal forwarding.
    private static final String RELAY = """
            python3 -u -c '
            import socket, sys, struct, json, os, pwd
            i = sys.stdin.buffer
            path = i.read(struct.unpack(">I", i.read(4))[0])
            account = pwd.getpwuid(os.geteuid())
            home = os.environ.get("HOME") or account.pw_dir
            core = os.environ.get("JEG_CORE_HOME") or os.path.join(home, ".local/state/jeg/core-v1")
            override = bool(path)
            if not override:
                path = os.fsencode(os.path.join(core, "core.sock"))
            while True:
                h = i.read(4)
                if not h: break
                request = i.read(struct.unpack(">I", h)[0])
                with socket.socket(socket.AF_UNIX) as s:
                    s.settimeout(8)
                    try:
                        s.connect(path)
                    except OSError as e:
                        msg = "SSH: " + account.pw_name + "@" + socket.gethostname() + chr(10)
                        msg += "Check that this is the computer running Jeg. "
                        if override:
                            msg += "Clear the socket override for automatic discovery. "
                        msg += "On that computer, run ja ready and ja ls." + chr(10)
                        msg += "jegd socket " + ascii(os.fsdecode(path)) + " — " + str(e)
                        if isinstance(e, FileNotFoundError):
                            part = path
                            while part != os.path.dirname(part) and not os.path.exists(os.path.dirname(part)):
                                part = os.path.dirname(part)
                            msg += chr(10) + "First unavailable path: " + ascii(os.fsdecode(part))
                        if override:
                            msg += chr(10) + "Host default: " + ascii(os.path.join(core,"core.sock"))
                        data = json.dumps([1, {"Err":msg}]).encode()
                        sys.stdout.buffer.write(struct.pack(">I", len(data)) + data)
                        continue
                    s.sendall(h + request)
                    with s.makefile("rb") as r:
                        h = r.read(4)
                        n = struct.unpack(">I", h)[0]
                        if n > 4194304: break
                        sys.stdout.buffer.write(h + r.read(n))
            '
            """;
    private ChannelExec relay;
    private InputStream input;
    private DataOutputStream output;

    private JSONObject call(Object request) throws Exception {
        try {
            if (relay == null || relay.isClosed()) {
                relay = (ChannelExec) session.openChannel("exec");
                relay.setCommand(RELAY);
                input = relay.getInputStream();
                output = new DataOutputStream(relay.getOutputStream());
                relay.connect(8000);
                byte[] path = socket.getBytes(StandardCharsets.UTF_8);
                output.writeInt(path.length);
                output.write(path);
            }
            return exchange(input, output, request);
        } catch (IOException e) {
            if (relay != null) relay.disconnect();
            relay = null;
            if (e instanceof EOFException)
                throw new IOException("SSH connected but the relay stopped. Check that python3 is installed and SSH commands are allowed.", e);
            throw e;
        }
    }

    JSONArray sessions() throws Exception { return call("List").getJSONArray("List"); }

    JSONObject read(String id, long cursor) throws Exception {
        JSONObject req = cursor < 0 ? new JSONObject().put("Attach", id) :
                new JSONObject().put("Read", new JSONArray().put(id).put(cursor));
        return call(req).getJSONObject("Frame");
    }

    void resize(String id, int rows, int cols) throws Exception {
        call(new JSONObject().put("Resize", new JSONArray().put(id).put(rows).put(cols)));
    }

    @Override void send(String id, byte[] bytes) throws Exception {
        if (bytes.length > 16384) throw new IOException("Input exceeds 16 KiB");
        JSONArray data = new JSONArray();
        for (byte b : bytes) data.put(b & 255);
        call(new JSONObject().put("Send", new JSONArray().put(id).put(data)));
    }

    private ChannelSftp files(String path) throws Exception {
        if (!path.startsWith("/")) throw new IOException("Enter an absolute host path");
        ChannelSftp sftp = (ChannelSftp) session.openChannel("sftp");
        try {
            sftp.connect(8000);
            return sftp;
        } catch (Exception e) { sftp.disconnect(); throw e; }
    }

    private String literal(String path) {
        return path.replace("\\", "\\\\").replace("*", "\\*").replace("?", "\\?");
    }

    @Override String uploadImage(byte[] bytes,String extension) throws Exception {
        ChannelSftp sftp=files("/tmp");
        String folder="/tmp/jeg-image-"+UUID.randomUUID();
        String path=folder+"/image."+extension;
        try {
            sftp.mkdir(folder);
            try {
                sftp.chmod(0700,folder);
                sftp.put(new ByteArrayInputStream(bytes),path);
                return path;
            } catch(Exception error) {
                try { sftp.rm(path); } catch(SftpException ignored) {}
                try { sftp.rmdir(folder); } catch(SftpException ignored) {}
                throw error;
            }
        } finally { sftp.disconnect(); }
    }

    String homeDirectory() throws Exception {
        ChannelSftp sftp=files("/");
        try { return sftp.getHome(); }
        finally { sftp.disconnect(); }
    }

    @Override List<String> list(String path) throws Exception {
        ChannelSftp sftp = files(path);
        try {
            List<String> names = new ArrayList<>();
            for (ChannelSftp.LsEntry entry : sftp.ls(literal(path))) {
                String name = entry.getFilename();
                if (name.equals(".") || name.equals("..") || name.contains("/") || entry.getAttrs().isLink()) continue;
                if (entry.getAttrs().isDir()) names.add(name + "/");
                else if (entry.getAttrs().isReg()) names.add(name);
            }
            Collections.sort(names, String.CASE_INSENSITIVE_ORDER);
            return names;
        } finally { sftp.disconnect(); }
    }

    @Override Document open(String path) throws Exception {
        ChannelSftp sftp = files(path);
        try (InputStream in = sftp.get(literal(path))) {
            ByteArrayOutputStream data = new ByteArrayOutputStream();
            byte[] buf = new byte[8192];
            int n;
            while ((n = in.read(buf)) != -1) {
                if (data.size() + n > 524288) throw new IOException("Review limit is 512 KiB");
                data.write(buf, 0, n);
            }
            String text = StandardCharsets.UTF_8.newDecoder().decode(ByteBuffer.wrap(data.toByteArray())).toString();
            if (text.indexOf(0) >= 0) throw new IOException("Binary file");
            return new Document(text,null);
        } finally { sftp.disconnect(); }
    }
}
