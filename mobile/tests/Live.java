package dev.jeg.mobile;
import java.nio.file.*;


class Live {
    public static void main(String[] args) throws Exception {
        Exception denied = new com.jcraft.jsch.JSchException("Could not connect",
                new java.net.SocketException("socket failed: EPERM (Operation not permitted)"));
        assert Problems.describe(denied).contains("GrapheneOS");
        assert !Problems.socketDenied(new java.net.SocketException("Connection refused"));
        assert !Problems.socketDenied(new java.io.IOException("jegd socket /tmp/core.sock: Permission denied"));
        Path home = Paths.get(args[0]);
        String pin = args[1], socket = args[0]+"/core.sock", id=args[2];
        int port = Integer.parseInt(args[3]);
        String user = System.getProperty("user.name");
        byte[] key = Files.readAllBytes(home.resolve("client"));
        assert Jegd.endpoint("Example",22).equals(Jegd.endpoint("example",22));
        assert !Jegd.endpoint("example",22).equals(Jegd.endpoint("example",2222));
        try (Jegd first = new Jegd("127.0.0.1",port,user,null,"","",key)) {
            assert first.fingerprint.equals(pin);
            assert first.sessions().getJSONObject(0).getString("address").equals(id);
            pin = first.fingerprint;
        }
        try (Jegd invalid = new Jegd("127.0.0.1",port,user,"SHA256:"+"A".repeat(43),socket,"",key)) {
            throw new AssertionError("Accepted invalid host key");
        } catch (Jegd.Changed expected) {
            assert expected.received.equals(pin);
            assert !expected.saved.equals(expected.received);
            assert Problems.describe(expected).contains("Host key changed");
            try (Jegd accepted = new Jegd("127.0.0.1",port,user,expected.received,socket,"",key)) {
                assert accepted.fingerprint.equals(pin);
                assert accepted.sessions().length()>0;
            }
        }
        try (Jegd missing = new Jegd("127.0.0.1",port,user,pin,socket+".missing","",key)) {
            missing.sessions();
            throw new AssertionError("Missing socket succeeded");
        } catch (java.io.IOException expected) {
            assert Problems.describe(expected).contains(socket+".missing") : expected;
            assert Problems.describe(expected).contains("ja ready");
            assert expected.getMessage().contains("First unavailable path:");
            assert expected.getMessage().contains("SSH: "+user+"@");
        }
        try (Jegd d = new Jegd("127.0.0.1",port,user,pin,socket,"",key)) {
            assert d.sessions().getJSONObject(0).getString("address").equals(id);
            long cursor = d.read(id,-1).getLong("next");
            d.resize(id,31,67);
            d.send(id,"live test\r");
            Thread.sleep(300);
            StringBuilder response = new StringBuilder();
            for (int attempt=0; attempt<10 && !response.toString().contains("31 67"); attempt++) {
                org.json.JSONObject frame=d.read(id,cursor);
                cursor=frame.getLong("next");
                org.json.JSONArray data=frame.getJSONArray("bytes");
                for(int i=0;i<data.length();i++) response.append((char)data.getInt(i));
                Thread.sleep(50);
            }
            assert response.toString().contains("31 67") : response;
            assert d.list(args[0]).contains("sample.js");
            assert d.list(home.getParent().toString()).contains(home.getFileName()+"/");
            assert d.open(args[0]+"/sample.js").text.equals("hello");
            System.out.println("Live SSH, jegd and SFTP passed");
        }
    }
}
