package dev.jeg.mobile;
import java.nio.file.*;


class Live {
    private static void dropTransport(Jegd connection) throws Exception {
        var field = Jegd.class.getDeclaredField("session");
        field.setAccessible(true);
        ((com.jcraft.jsch.Session)field.get(connection)).disconnect();
    }

    public static void main(String[] args) throws Exception {
        Exception denied = new com.jcraft.jsch.JSchException("Could not connect",
                new java.net.SocketException("socket failed: EPERM (Operation not permitted)"));
        assert !Jegd.retryable(denied);
        assert Jegd.retryable(new com.jcraft.jsch.JSchException("Connect",new java.net.ConnectException()));
        assert !Jegd.retryable(new com.jcraft.jsch.JSchException("Auth fail"));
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
            assert !Jegd.retryable(expected);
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
            dropTransport(d);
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
            assert response.indexOf("31 67")==response.lastIndexOf("31 67");
            dropTransport(d);
            assert d.list(args[0]).contains("sample.js");
            assert d.list(home.getParent().toString()).contains(home.getFileName()+"/");
            assert d.open(args[0]+"/sample.js").text.equals("hello");
            assert d.places().shortcuts().contains(d.homeDirectory());
            Path cwd=Files.createDirectory(home.resolve("a folder with ' quotes"));
            var shell=d.openShell(cwd.toString());
            String created=shell.getString("address");
            assert !created.equals(id) && shell.getBoolean("keep");
            assert shell.getString("cwd").equals(cwd.toString());
            dropTransport(d);
            assert d.read(created,-1).getJSONObject("info").getString("address").equals(created);
            assert d.sessions().length()==2;
            d.send(created,"exit\r");
            long deadline=System.nanoTime()+4_000_000_000L;
            while(d.sessions().length()>1 && System.nanoTime()<deadline) Thread.sleep(50);
            var live=d.sessions();
            assert live.length()==1 && live.getJSONObject(0).getString("address").equals(id) : live;
            try {
                d.openShell("relative");
                throw new AssertionError("Accepted relative path");
            } catch(java.io.IOException expected) {
                assert expected.getMessage().contains("absolute");
            }
            assert d.screenScope().matches("[A-Za-z0-9_-]{43}");
            Path folder=Files.createDirectory(home.resolve("screens"));
            Path task=folder.resolve("Tasks.js");
            Files.writeString(task,"hello");
            Files.createSymbolicLink(folder.resolve("link.js"),task);
            Files.writeString(folder.resolve("bad name.js"),"skip");
            var method=Jegd.class.getDeclaredMethod("files",String.class);
            method.setAccessible(true);
            var channel=(com.jcraft.jsch.ChannelSftp)method.invoke(d,"/");
            try {
                var snapshot=d.screens(channel,folder.toString(),"");
                assert snapshot.getJSONObject("screens").length()==1;
                assert snapshot.getJSONObject("screens").getString("Tasks").equals("hello");
                String revision=snapshot.getString("revision");
                assert !d.screens(channel,folder.toString(),revision).has("screens");
                Files.writeString(task,"world");
                assert d.screens(channel,folder.toString(),revision).has("screens");
                Files.write(task,new byte[65537]);
                try {
                    d.screens(channel,folder.toString(),revision);
                    throw new AssertionError("Oversized screen accepted");
                } catch(java.io.IOException expected) {
                    assert expected.getMessage().contains("size limit");
                }
                Path main=Files.createDirectories(folder.resolve("Tasks")).resolve("main.js");
                Files.writeString(main,"package");
                Files.delete(task);
                assert d.screens(channel,folder.toString(),revision).getJSONObject("screens").getString("Tasks").equals("package");
                Path view=Files.writeString(main.resolveSibling("View.js"),"preview");
                var mod=d.screens(channel,folder.toString(),revision);
                assert mod.getJSONObject("paths").getString("Tasks").equals("Tasks/View.js");
                assert mod.getJSONObject("screens").getString("Tasks").equals("preview");
                Files.delete(view);
                Files.delete(main);
                assert d.screens(channel,folder.toString(),revision).getJSONObject("screens").length()==0;
            } finally { channel.disconnect(); }
            d.close();
            try {
                d.sessions();
                throw new AssertionError("Reconnected after explicit close");
            } catch (java.io.IOException expected) {
                assert expected.getMessage().contains("closed");
            }
            System.out.println("Live SSH, jegd and SFTP passed");
        }
    }
}
