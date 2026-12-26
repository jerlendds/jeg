package dev.jeg.mobile;

import com.google.zxing.*;
import com.google.zxing.common.HybridBinarizer;
import com.google.zxing.qrcode.QRCodeReader;
import java.io.*;
import java.nio.charset.StandardCharsets;
import java.nio.file.*;
import java.util.*;
import java.util.concurrent.*;
import java.util.concurrent.atomic.AtomicReference;

/** Isolated loopback test using the actual Android wire client and the Linux daemon. */
public class DirectLive {
    private static Path bin,home,project;
    private static Process local,network;

    private static Process start(String cmd,String... args) throws Exception {
        List<String> argv=new ArrayList<>();
        argv.add(bin.resolve(cmd).toString());
        argv.addAll(Arrays.asList(args));
        ProcessBuilder builder=new ProcessBuilder(argv).redirectError(ProcessBuilder.Redirect.INHERIT);
        builder.environment().put("HOME",project.toString());
        return builder.start();
    }
    private static String run(String cmd,String... args) throws Exception {
        Process p=start(cmd,args);
        if(!p.waitFor(6,TimeUnit.SECONDS)) {
            p.destroyForcibly(); throw new AssertionError("Timeout: "+cmd);
        }
        if(p.exitValue()!=0) throw new AssertionError(cmd+" failed");
        return new String(p.getInputStream().readAllBytes(),StandardCharsets.UTF_8).trim();
    }

    private static void awaitSocket(Process server,String socket) throws Exception {
        for(int n=0;n<200;n++) {
            if(!server.isAlive()) throw new AssertionError("Server stopped");
            if(Files.exists(home.resolve(socket))) return;
            Thread.sleep(25);
        }
        throw new AssertionError("No "+socket);
    }
    private static void listen(int port) throws Exception {
        Files.deleteIfExists(home.resolve("mobile.sock"));
        network=start("jegd","listen","--bind","127.0.0.1:"+port,"--project",project.toString());
        awaitSocket(network,"mobile.sock");
    }
    private static void stop(Process server) throws Exception {
        if(server!=null && server.isAlive()) {
            server.destroy();
            if(!server.waitFor(3,TimeUnit.SECONDS)) server.destroyForcibly().waitFor();
        }
    }

    private static String ticket() throws Exception {
        String output=run("jegd","pair");
        String[] lines=output.split("\n");
        String text=lines[lines.length-1];
        // Turn the terminal's black-on-white half-blocks back into an image
        // and decode with the same library as the phone.
        List<String> rows=new ArrayList<>();
        for(String line:lines) if(line.startsWith("\033[30;107m"))
            rows.add(line.replace("\033[30;107m","").replace("\033[0m",""));
        int scale=5, width=rows.get(0).length()*scale, height=rows.size()*2*scale;
        int[] pixels=new int[width*height];
        for(int y=0;y<height;y++) for(int x=0;x<width;x++) {
            char ch=rows.get(y/(scale*2)).charAt(x/scale);
            boolean black=ch=='█' || ch==(y/scale%2==0?'▀':'▄');
            pixels[y*width+x]=black?0:0xffffff;
        }
        BinaryBitmap bitmap=new BinaryBitmap(new HybridBinarizer(new RGBLuminanceSource(width,height,pixels)));
        assert text.equals(new QRCodeReader().decode(bitmap).getText()) : "QR payload mismatch";
        return text;
    }

    interface Op {void run() throws Exception;}
    private static void expect(String code,Op op) throws Exception {
        try {op.run(); throw new AssertionError("Expected "+code);}
        catch(Direct.Failure e) {if(!code.equals(e.code)) throw e;}
    }

    private static void newShell(Direct client,Path folder) throws Exception {
        String address=client.openShell(folder.toString()).getString("address");
        CountDownLatch attached=new CountDownLatch(1), moved=new CountDownLatch(1),
                color=new CountDownLatch(1), ended=new CountDownLatch(1);
        AtomicReference<Exception> failure=new AtomicReference<>();
        AtomicReference<Direct.Position> checkpoint=new AtomicReference<>();
        CountDownLatch continued=new CountDownLatch(1), beyondReplay=new CountDownLatch(1);
        Direct.Listener sink=new Direct.Listener() {
            private final StringBuilder live=new StringBuilder();
            public void frame(byte[] data,int history,String cwd,boolean reset,boolean first,boolean lost,boolean closed,Direct.Position position) {
                if(first && checkpoint.get()!=null) {
                    if(reset || lost || position.cursor()-data.length!=checkpoint.get().cursor())
                        failure.set(new IOException("Unexpected replay on resume"));
                    continued.countDown();
                }
                checkpoint.set(position);
                if(first && reset && folder.toString().equals(cwd)) attached.countDown();
                if(folder.getParent().toString().equals(cwd)) moved.countDown();
                live.append(new String(data,history,data.length-history,StandardCharsets.UTF_8));
                if(live.indexOf("xterm-256color/truecolor")>=0) color.countDown();
                if(live.indexOf("cache-ready")>=0) beyondReplay.countDown();
                if(closed) ended.countDown();
            }
            public void failed(Exception error) { failure.set(error); }
            public void retry(int seconds,IOException error) { failure.set(error); }
        };
        try (Direct.Subscription stream=client.new Subscription(address,sink)) {
            stream.start();
            assert attached.await(4,TimeUnit.SECONDS) : failure.get();
            client.send(address,"cd .. && echo \"$TERM/$COLORTERM\"\r");
            assert color.await(4,TimeUnit.SECONDS) : failure.get();
            assert moved.await(4,TimeUnit.SECONDS) : failure.get();
            // Exceed the 256 KiB host history while the phone is attached.
            client.send(address,"for i in 1 2 3 4 5; do head -c 65536 /dev/zero; sleep 0.1; done; echo cache-''ready\r");
            assert beyondReplay.await(6,TimeUnit.SECONDS) : failure.get();
            assert checkpoint.get().cursor()>256*1024;
        }
        try (Direct.Subscription stream=client.new Subscription(address,sink,checkpoint.get())) {
            stream.start();
            assert continued.await(4,TimeUnit.SECONDS) : failure.get();
            client.send(address,"exit\r");
            assert ended.await(4,TimeUnit.SECONDS) : failure.get();
            var live=client.sessions();
            for(int i=0;i<live.length();i++)
                assert !address.equals(live.getJSONObject(i).getString("address")) : live;
        }
        assert failure.get()==null : failure.get();
    }

    private static void approvals(Direct d) throws Exception {
        var r=d.agent("start","cwd",project.toString());
        String id=r.getJSONObject("thread").getString("id"),epoch=r.getString("epoch");
        d.agent("send","thread",id,"text","edit");
        var batch=d.agent("events","thread",id,"epoch",epoch,"after",0);
        String ticket=batch.getJSONArray("pending").getJSONObject(0).getString("ticket");
        expect("operation",()->d.agent("decide","thread","another","ticket",ticket,"accept",true));
        d.agent("decide","thread",id,"ticket",ticket,"accept",false);
        expect("operation",()->d.agent("decide","thread",id,"ticket",ticket,"accept",true));
        d.agent("send","thread",id,"text","steer","turn","busy");
        d.agent("stop","thread",id,"turn","busy");
        var result=d.agent("events","thread",id,"epoch",epoch,"after",0);
        assert result.getJSONArray("pending").length()==0;
        var model=new AgentTranscript(project.toString());
        var events=result.getJSONArray("events");
        for(int i=0;i<events.length();i++) model.event(events.getJSONObject(i));
        assert model.turn==null && model.rows.size()==1;
        var edit=model.rows.values().iterator().next();
        assert edit.path().equals("View.js") && edit.body().equals("+ test");
        System.out.println("Steering, interrupt, approval isolation and diff replay passed");
    }

    private static void chat(Direct d) throws Exception {
        var start=d.agent("start","cwd",project.toString());
        String id=start.getJSONObject("thread").getString("id"),epoch=start.getString("epoch");
        long cursor=start.getLong("next");
        assert start.getBoolean("proxy");
        var transcript=new AgentTranscript(project.toString());
        assert d.agent("events","thread",id,"epoch","stale","after",0).getBoolean("reset");
        String png="iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=";
        d.agent("send","thread",id,"text","Hello from Jeg","image",png);
        boolean complete=false,streamed=false;
        for(int n=0;n<100 && !complete;n++) {
            var batch=d.agent("events","thread",id,"epoch",epoch,"after",cursor);
            var events=batch.getJSONArray("events");
            for(int j=0;j<events.length();j++) {
                var event=events.getJSONObject(j);
                transcript.event(event);
                streamed|=event.getString("method").equals("item/agentMessage/delta");
                complete|=event.getString("method").equals("turn/completed");
            }
            cursor=batch.getLong("next");
            Thread.sleep(100);
        }
        assert complete && streamed && transcript.turn==null : transcript.rows;
        assert transcript.rows.values().stream().anyMatch(e->e.body().equals("Local test response"));
        assert d.agent("list").getJSONArray("data").getJSONObject(0).getString("id").equals(id);
        d.agent("resume","thread",id);
        var history=new AgentTranscript(project.toString());
        history.history(d.agent("history","thread",id).getJSONArray("data"));
        assert history.rows.equals(transcript.rows) : history.rows;
        expect("operation",()->d.agent("decide","thread",id,"ticket","expired","accept",true));
        expect("operation",()->d.agent("terminal","provider","unknown","cwd",project.toString()));
        var attached=d.agent("attach","thread",id);
        Thread.sleep(800);
        assert d.agent("attach","thread",id).getString("address").equals(attached.getString("address"));
        run("ja","kill",attached.getString("address"));
        System.out.println("Codex proxy, streaming, replay, history and PTY attachment passed");
    }

    public static void main(String[] args) throws Exception {
        bin=Path.of(args[0]).toAbsolutePath();
        home=Path.of(System.getenv("JEG_CORE_HOME"));
        project=Files.createDirectory(home.getParent().resolve("files"));
        Path sibling=Files.writeString(project.getParent().resolve("sibling.txt"),"original");
        String path=sibling.toString();
        try {
            local=start("jegd","serve"); awaitSocket(local,"core.sock");
            String id=run("ja","run","--cwd",project.toString(),"--","/bin/sh","-c",
                    "stty -echo; echo ready; while read -r input; do echo got-$input; stty size; done");
            listen(0);
            String pairing=ticket();
            Direct.Ticket ticket=new Direct.Ticket(pairing);
            String wrong=pairing.replace(ticket.target.fingerprint,"A".repeat(43));
            expect("identity",()->Direct.pair(new Direct.Ticket(wrong),"wrong"));
            Direct.Grant grant=Direct.pair(ticket,"GrapheneOS test");
            expect("pair",()->Direct.pair(ticket,"replay"));
            assert run("jegd","devices").contains(grant.device);
            assert !Files.readString(home.resolve("mobile-devices.json")).contains(grant.forEncryption().getString("token"));
            System.out.println("QR decode, pinned TLS, one-time pairing and device listing passed");

            try(Direct d=new Direct(new Direct.Grant(grant.forEncryption()))) {
                if("1".equals(System.getenv("JEG_TEST_CODEX"))) chat(d); else approvals(d);
                Path screens=Files.createDirectories(project.resolve(".config/jeg/mods/mobile"));
                Path screen=Files.writeString(screens.resolve("tasks.js"),"tasks");
                var snapshot=d.mobileMods("");
                assert snapshot.getJSONObject("screens").getString("tasks").equals("tasks");
                String screenRevision=snapshot.getString("revision");
                assert !d.mobileMods(screenRevision).has("screens");
                Files.writeString(screen,"updated");
                assert d.mobileMods(screenRevision).getJSONObject("screens").getString("tasks").equals("updated");
                Path main=Files.createDirectories(screens.resolve("tasks")).resolve("main.js");
                Files.writeString(main,"package");
                assert d.mobileMods("").getJSONObject("screens").getString("tasks").equals("updated");
                Files.delete(screen);
                assert d.mobileMods("").getJSONObject("screens").getString("tasks").equals("package");
                Path view=Files.writeString(main.resolveSibling("View.js"),"preview");
                ModProject mods=new ModProject(d.mobileMods(""));
                String entry=view.toString();
                assert mods.names.get(entry).equals("tasks");
                assert mods.sources.get(entry).equals("preview");
                d.save(entry,d.open(entry).revision,"phone edit");
                assert d.mobileMods("").getJSONObject("screens").getString("tasks").equals("phone edit");
                Path permissions=screens.getParent().getParent().resolve("mobile-mod-permissions.json");
                Path python=Files.writeString(main.resolveSibling("echo.py"),"import sys; print(sys.stdin.read().strip())");
                Path bash=Files.writeString(main.resolveSibling("check.sh"),"echo ready; echo detail >&2; exit 7");
                expect("operation",()->d.runScript("tasks","phone edit","echo.py","null"));
                var approved=new org.json.JSONObject().put("tasks",new org.json.JSONObject()
                    .put("view",Direct.contentHash("phone edit")).put("scripts",new org.json.JSONObject()
                        .put("echo.py",Direct.contentHash(Files.readString(python)))
                        .put("check.sh",Direct.contentHash(Files.readString(bash)))));
                Files.writeString(permissions,approved.toString());
                assert d.runScript("tasks","phone edit","echo.py","[42]").getString("stdout").trim().equals("[42]");
                var check=d.runScript("tasks","phone edit","check.sh","null");
                assert check.getInt("code")==7 && !check.getBoolean("ok");
                assert check.getString("stderr").trim().equals("detail");
                expect("operation",()->d.runScript("tasks","different","echo.py","null"));
                expect("operation",()->d.runScript("tasks","phone edit","../echo.py","null"));
                Files.writeString(python,"print(42)");
                expect("operation",()->d.runScript("tasks","phone edit","echo.py","null"));
                Files.delete(permissions);
                expect("operation",()->d.runScript("tasks","phone edit","check.sh","null"));
                System.out.println("Bash, Python, JSON input, approval binding and revocation passed");
                Files.delete(view);
                assert new ModProject(d.mobileMods("")).names.containsKey(main.toString());
                Files.delete(main);
                assert d.mobileMods(screenRevision).getJSONObject("screens").length()==0;
                System.out.println("Mobile screen sync passed");
                String ets=System.getenv("JEG_TEST_EDMONTON");
                if(ets!=null) {
                    Path example=Path.of("examples","edmonton");
                    Path dir=Files.createDirectory(screens.resolve("edmonton"));
                    Files.copy(example.resolve("View.js"),dir.resolve("View.js"));
                    Files.copy(example.resolve("feed.py"),dir.resolve("feed.py"));
                    String source=d.mobileMods("").getJSONObject("screens").getString("edmonton");
                    var grantEntry=new org.json.JSONObject().put("view",Direct.contentHash(source))
                        .put("scripts",new org.json.JSONObject().put("feed.py",
                            Direct.contentHash(Files.readString(dir.resolve("feed.py")))));
                    Files.writeString(permissions,new org.json.JSONObject().put("edmonton",grantEntry).toString());
                    var response=d.runScript("edmonton",source,"feed.py","null");
                    assert response.getBoolean("ok") : response;
                    var data=new org.json.JSONObject(response.getString("stdout"));
                    assert data.getLong("time")>0;
                    Files.writeString(Path.of(ets),response.put("script","feed.py").toString(),StandardOpenOption.CREATE_NEW);
                    System.out.println("Live ETS positions over paired TLS: "+data.getJSONArray("buses").length());
                }
                String version=d.open(path).revision;
                expect("operation",()->d.language(path,"stale",0,"hover"));
                expect("operation",()->d.language(path,version,99999,"complete"));
                expect("operation",()->d.language(path,version,0,"unknown"));
                System.out.println("Language request validation passed");
                // Optional desktop integration fixture, opened in the same local profile as the CLI.
                String fixture=System.getenv("JEG_TEST_LANGUAGE_FILE");
                if(fixture!=null) {
                    var doc=d.open(fixture);
                    int symbol=doc.text.indexOf("example");
                    int completion=doc.text.lastIndexOf("example.")+"example.".length();
                    assert symbol>=0 && completion>7;
                    var info=d.language(fixture,doc.revision,symbol,"hover");
                    var suggestions=d.language(fixture,doc.revision,completion,"complete");
                    var issues=d.language(fixture,doc.revision,0,"diagnostics");
                    System.out.println("Desktop hover: "+info.toString().substring(0,Math.min(160,info.toString().length())));
                    System.out.println("Desktop completions: "+suggestions.getJSONArray("items").length());
                    System.out.println("Desktop diagnostics: "+issues.getJSONArray("items").length());
                    assert info.getString("info").contains("example");
                    var items=suggestions.getJSONArray("items");
                    boolean found=false;
                    for(int i=0;i<items.length();i++) {
                        var item=items.getJSONObject(i);
                        String edited=doc.text.substring(0,item.getInt("start"))+item.getString("text")
                                +doc.text.substring(item.getInt("end"));
                        if(edited.contains("example.count")) found=true;
                    }
                    assert found;
                    assert issues.getJSONArray("items").length()>0;
                }
                assert d.sessions().getJSONObject(0).getString("address").equals(id);
                assert d.locations().contains(project.toString());
                assert d.locations().contains("/");
                assert d.places().recent().isEmpty();
                Path recent=home.resolve("mobile-recent.json");
                Path extra=Files.createDirectory(project.getParent().resolve("other workspace"));
                Files.writeString(recent,new org.json.JSONArray(List.of(extra.toString(),project.toString())).toString());
                assert d.places().recent().equals(List.of(extra.toString(),project.toString()));
                assert d.places().shortcuts().contains("/");
                Files.writeString(recent,"[]");
                assert d.places().recent().isEmpty();
                System.out.println("Live workspace ordering and location fallbacks passed");
                assert d.list(project.resolve("..").toString()).contains("sibling.txt");
                Path extensions=project.resolve(".local/share/zed/extensions/installed");
                Path themes=Files.createDirectories(extensions.resolve("skies/themes"));
                Files.writeString(extensions.resolve("index.json"),"{}");
                Files.writeString(themes.resolve("README.md"),"ignored");
                String family="{\"themes\":[{\"name\":\"Night\",\"appearance\":\"dark\",\"style\":{}}]}";
                Files.writeString(themes.resolve("Night Sky.json"),family);
                assert java.util.Arrays.equals(d.themeEntries(extensions.toString(),true),new String[]{"skies"});
                String[] choices=d.themeEntries(themes.toString(),false);
                assert java.util.Arrays.equals(choices,new String[]{"Night Sky.json"});
                assert d.open(themes.resolve(choices[0]).toString()).text.equals(family);
                Path jeg=Files.createDirectories(project.resolve(".local/share/jeg/extensions/installed/ayu/themes"));
                Files.writeString(jeg.resolve("ayu.json"),family.replace("Night","Classic").replace(
                        "\"style\":{}", "\"style\":{\"text.accent\":\"0f4b6e\"}"));
                Path custom=Files.createDirectories(project.resolve(".config/jeg/themes"));
                Files.writeString(custom.resolve("duplicate.json"),family);
                Files.writeString(custom.resolve("broken.json"),"{");
                ThemeFiles phone=new ThemeFiles(home.getParent().resolve("phone"));
                String result=new RemoteThemes(d,phone).importFrom(project.toString());
                assert result.contains("2 installed, 1 already available, 1 files skipped"):result;
                phone.reload();
                assert new ThemeFiles.State(phone).choices.containsKey("Classic");
                assert new ThemeFiles.State(phone).current(true).name.equals(ThemeFiles.DARK);
                assert new RemoteThemes(d,phone).importFrom(project.toString()).contains("0 installed");
                System.out.println("One-tap Jeg and Zed theme import, duplicates and repeat import passed");
                byte[] png=java.util.Base64.getDecoder().decode(
                        "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=");
                Path image=Path.of(d.uploadImage(png,"png"));
                try {
                    assert image.toString().matches("/tmp/jeg-image-[a-zA-Z0-9_-]+[.]png");
                    assert java.util.Arrays.equals(png,Files.readAllBytes(image));
                    assert Files.getPosixFilePermissions(image).equals(
                            java.nio.file.attribute.PosixFilePermissions.fromString("rw-------"));
                } finally { Files.delete(image); }
                byte[] large=Arrays.copyOf(png,2*1024*1024);
                Arrays.fill(large,png.length,large.length,(byte)0x83);
                Path full=Path.of(d.uploadImage(large,"png"));
                try {
                    assert Arrays.equals(large,Files.readAllBytes(full));
                    assert d.locations().contains("/");
                } finally { Files.delete(full); }
                System.out.println("Private image upload and 2 MiB transfer passed");
                Remote.Document original=d.open(path);
                assert original.text.equals("original");
                String revision=d.save(path,original.revision,"phone edit ✓");
                assert Files.readString(sibling).equals("phone edit ✓");
                Files.writeString(sibling,"desktop change");
                expect("conflict",()->d.save(path,revision,"stale phone edit"));
                assert Files.readString(sibling).equals("desktop change");
                System.out.println("Parent navigation, editing and conflict detection passed");
                newShell(d,project);
                for(int i=0;i<35;i++) {
                    try(Direct next=new Direct(grant)) {assert next.locations().contains("/");}
                }
                System.out.println("New shell, truecolor, live directory changes and repeated logins passed");

                CountDownLatch attached=new CountDownLatch(1), gotSize=new CountDownLatch(1),
                        pasted=new CountDownLatch(1), retry=new CountDownLatch(1), resumed=new CountDownLatch(1), revoked=new CountDownLatch(1);
                AtomicReference<Exception> error=new AtomicReference<>();
                StringBuilder output=new StringBuilder();
                Direct.Listener reader=new Direct.Listener() {
                    public void frame(byte[] data,int history,String cwd,boolean reset,boolean first,boolean lost,boolean ended,Direct.Position position) {
                        if(reset) output.setLength(0);
                        output.append(new String(data,StandardCharsets.UTF_8));
                        if(output.indexOf("ready")!=-1) attached.countDown();
                        if(output.indexOf("got-live")!=-1 && output.indexOf("34 91")!=-1) gotSize.countDown();
                        if(output.indexOf("got-offline")!=-1) resumed.countDown();
                        if(output.indexOf("got-/tmp/jeg-image-")!=-1) pasted.countDown();
                    }
                    public void retry(int seconds,IOException e) {retry.countDown();}
                    public void failed(Exception e) {error.set(e);revoked.countDown();}
                };
                try(Direct.Subscription sub=d.new Subscription(id,reader)) {
                    sub.start();
                    assert attached.await(5,TimeUnit.SECONDS) : error.get();
                    d.resize(id,34,91);
                    d.send(id,"live\r");
                    assert gotSize.await(5,TimeUnit.SECONDS) : error.get();
                    stop(network);
                    assert retry.await(6,TimeUnit.SECONDS) : error.get();
                    run("ja","send",id,"offline\r");
                    listen(ticket.target.port);
                    assert resumed.await(12,TimeUnit.SECONDS) : error.get();
                    // On return from the picker, watch has reconnected but the old
                    // command socket still points at the previous listener.
                    Path picked=Path.of(d.uploadImage(png,"png"));
                    try {
                        assert Arrays.equals(png,Files.readAllBytes(picked));
                        d.send(id,picked.toString()+"\r");
                        assert pasted.await(5,TimeUnit.SECONDS) : error.get();
                        String receipt="got-"+picked;
                        assert output.indexOf(receipt)>=0 && output.indexOf(receipt)==output.lastIndexOf(receipt);
                        System.out.println("Image upload and path paste immediately after terminal resume passed");
                    } finally { Files.deleteIfExists(picked); }
                    assert d.sessions().length()==1;
                    run("jegd","revoke",grant.device);
                    assert revoked.await(6,TimeUnit.SECONDS) : "revocation missed subscription";
                    assert error.get() instanceof Direct.Failure f && f.code.equals("revoked") : error.get();
                    expect("revoked",d::sessions);
                }
                stop(network);
                listen(ticket.target.port);
                expect("revoked",d::sessions);
                assert !run("jegd","devices").contains(grant.device);
                System.out.println("Terminal push, resize, listener restart, reconnect and durable revocation passed");
            }
        } finally {
            stop(network);
            stop(local);
        }
    }
}
