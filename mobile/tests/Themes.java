package dev.jeg.mobile;

import java.io.*;
import java.nio.charset.StandardCharsets;
import java.nio.file.*;
import org.json.JSONObject;
import dev.jeg.mobile.ThemeFiles.Palette;
import dev.jeg.mobile.ThemeFiles.State;

/** Test the real Rust/JNI resolver, catalog, and persistence without an Android runtime. */
public final class Themes {
    private interface Attempt { void run() throws IOException; }

    private static void rejects(Attempt attempt,String message) {
        try { attempt.run(); throw new AssertionError("Expected "+message); }
        catch(IOException failure) { assert failure.getMessage().contains(message) : failure; }
    }

    private static byte[] bytes(String value) { return value.getBytes(StandardCharsets.UTF_8); }

    private static State read(ThemeFiles files) {
        files.reload();
        return new State(files);
    }

    public static void main(String[] args) throws Exception {
        Path home=Path.of(args[0]);
        ThemeFiles files=new ThemeFiles(home);
        State start=read(files);
        assert start.warning.isEmpty() && start.choices.size()==2;
        assert start.current(true).name.equals(ThemeFiles.DARK);
        assert start.current(false).name.equals(ThemeFiles.DARK);
        assert new JSONObject(start.current(false).json).getJSONObject("colors").length()==39;
        assert start.current(true).get("accent")==0xff8baeff;
        assert start.current(true).terminalBackground==0xff1b1c27;
        for(String bad:new String[]{null,"../escape.json","/tmp/a.json",".hidden.json","a\\b.json","a\nb.json","a.js"})
            rejects(()->files.target(bad),"Choose a file");
        rejects(()->ThemeFiles.read(new ByteArrayInputStream(new byte[ThemeFiles.LIMIT+1])),"1 MiB");

        byte[] compact=bytes("""
                { // A user palette, with a trailing comma
                  "background":"#010203", "foreground":"#f1f2f3", "selection":"#abcdef",
                  "ansi":["#000000","#110000","#220000","#330000","#440000","#550000","#660000","#770000",
                          "#880000","#990000","#aa0000","#bb0000","#cc0000","#dd0000","#ee0000","#ff0000"],
                  "colors":{"input":"#FFEEDD80","terminal.background":"#190529","ansi15":"#ffee00"},
                }
                """);
        Path path=files.target("Night tide.json");
        Palette theme=files.validate(path,compact).get(0);
        assert theme.name.equals("Night tide") && theme.dark();
        assert theme.get("input")==0x80ffeedd;
        assert theme.get("ansi15")==0xffffee00 && theme.get("ansi4")==0xff440000;
        assert theme.terminalBackground==0xff190529 && theme.get("background")==0xff010203;
        assert theme.json.contains("#ffeedd80");
        rejects(()->files.validate(files.target("Jeg Dark.json"),compact),"already in use");
        rejects(()->files.validate(path,bytes("{}")),"background");
        ThemeFiles.write(path,compact);
        read(files);
        files.select("system",theme);
        State chosen=read(new ThemeFiles(home));
        assert chosen.current(true).name.equals(theme.name);
        assert chosen.current(false).name.equals(ThemeFiles.LIGHT);
        assert start.choices.size()==2; // current windows retain the original immutable snapshot
        files.select("dark",null);
        assert read(files).current(false).name.equals(theme.name);
        rejects(()->files.select("broken",theme),"Mode");
        ThemeFiles.write(path,bytes("{"));
        State incomplete=read(files);
        assert incomplete.warning.contains("Night tide.json") && incomplete.current(false).json.equals(theme.json);
        ThemeFiles.write(path,compact);
        assert read(files).warning.isEmpty();

        Path family=files.target("Skies.json");
        byte[] zed=bytes("""
            { "name": "Skies", "author": "Test", "themes": [
                {"name":"Sky","appearance":"light","style":{"text":"#090909","editor.background":"#FFFAFA"}},
                {"name":"Dusk","appearance":"dark","style":{"players":[{"cursor":"#a0bfca"}],
                     "terminal.ansi.red":"#EE2222","syntax":{"comment":{"color":"#ed3313"}}}}
            ]}
            """);
        assert files.validate(family,zed).size()==2;
        ThemeFiles.write(family,zed);
        State catalog=read(files);
        assert catalog.warning.isEmpty() && catalog.choices.size()==5;
        Palette dusk=catalog.choices.get("Dusk");
        assert dusk.cursor==0xffa0bfca && dusk.get("ansi1")==0xffee2222;
        assert dusk.get("syntax.comment")==0xffed3313;
        rejects(()->files.validate(files.target("Other.json"),zed),"already in use");
        files.select("system",catalog.choices.get("Sky"));
        files.select("system",dusk);
        State pair=read(new ThemeFiles(home));
        assert pair.current(true).name.equals("Dusk") && pair.current(false).name.equals("Sky");
        ThemeFiles.write(files.settings,bytes("{\"theme\":\"Sky\"}"));
        assert read(files).current(true).name.equals("Sky");
        ThemeFiles.write(files.settings,bytes("{\"theme\":{\"light\":\"Dusk\",\"dark\":\"Sky\"}}"));
        assert !read(files).warning.isEmpty() && new State(files).current(true).name.equals("Sky");
        Files.delete(family);
        assert read(files).current(true).name.equals(ThemeFiles.LIGHT);
        Files.delete(path);
        Files.delete(files.settings);
        assert read(files).choices.size()==2 && new State(files).current(true).name.equals(ThemeFiles.DARK);
        System.out.println("PASS  JNI palettes, alpha, families, mode pairs, restart, invalid edits and removal");
    }
}
