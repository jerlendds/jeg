package dev.jeg.mobile;

import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;
import java.io.*;
import java.nio.charset.StandardCharsets;
import java.nio.file.*;
import java.util.*;

/** App-private copies of portable themes. Only the Rust provider parses colors. */
final class ThemeFiles {
    static { System.loadLibrary("jeg_mobile"); }
    private static native String resolve(String stem, byte[] data);
    static final String LIGHT="Jeg Light", DARK="Jeg Dark";
    static final int LIMIT=1024*1024;
    final Path directory, settings;
    private final Map<String,Palette> palettes=new LinkedHashMap<>();
    private final List<String> errors=new ArrayList<>();
    private final Map<String,List<Palette>> cache=new HashMap<>();
    private final List<Palette> builtins;
    private String mode="dark", light=LIGHT, dark=DARK;

    /** A snapshot of the worker's catalog, safe to read from the UI thread. */
    static final class State {
        final String mode,light,dark,warning;
        final Map<String,Palette> choices;

        State(ThemeFiles files) {
            mode=files.mode; light=files.light; dark=files.dark;
            warning=files.errors.isEmpty() ? "" : files.errors.get(0);
            choices=Collections.unmodifiableMap(new LinkedHashMap<>(files.palettes));
        }

        Palette current(boolean night) {
            boolean useDark=mode.equals("dark") || (mode.equals("system") && night);
            Palette selected=choices.get(useDark ? dark : light);
            if(selected!=null && selected.dark()==useDark) return selected;
            return choices.get(useDark ? DARK : LIGHT);
        }
    }

    static final class Palette {
        final String name, appearance, json;
        final Path source;
        final Map<String,Integer> colors=new HashMap<>();
        final int cursor, terminalBackground, terminalForeground, editorForeground, gutter, lineNumber, error;

        Palette(JSONObject row,Path path) throws JSONException {
            name=row.getString("name");
            appearance=row.getString("appearance");
            source=path;
            json=row.toString();
            JSONObject roles=row.getJSONObject("colors");
            for(Iterator<String> it=roles.keys();it.hasNext();) {
                String key=it.next();
                colors.put(key,argb(roles.getString(key)));
            }
            JSONObject syntax=row.getJSONObject("syntax");
            for(Iterator<String> it=syntax.keys();it.hasNext();) {
                String key=it.next();
                colors.put("syntax."+key,argb(syntax.getString(key)));
            }
            cursor=argb(row.getString("cursor"));
            terminalBackground=argb(row.getString("terminal_background"));
            terminalForeground=argb(row.getString("terminal_foreground"));
            editorForeground=argb(row.getString("editor_foreground"));
            gutter=argb(row.getString("gutter"));
            lineNumber=argb(row.getString("line_number"));
            error=argb(row.getString("error"));
        }

        // Jeg uses RRGGBBAA, Android uses AARRGGBB.
        static int argb(String s) {
            int bits=(int)Long.parseLong(s.substring(1),16);
            return s.length()==9 ? Integer.rotateRight(bits,8) : 0xff000000 | bits;
        }
        int get(String key) { return colors.get(key); }
        boolean dark() { return "dark".equals(appearance); }
    }

    ThemeFiles(Path root) {
        directory=root.resolve("themes");
        settings=root.resolve("appearance.json");
        try { builtins=parse(null,new byte[0]); }
        catch(IOException failure) { throw new IllegalStateException("Missing bundled themes",failure); }
        for(Palette p:builtins) palettes.put(p.name,p);
    }

    static List<Palette> parse(Path source,byte[] bytes) throws IOException {
        String name=source==null ? "" : source.getFileName().toString();
        if(source!=null && (!name.endsWith(".json") || name.length()<=5 || bytes.length>LIMIT))
            throw new IOException("Choose a named .json theme up to 1 MiB.");
        try {
            String stem=source==null ? "" : name.substring(0,name.length()-5);
            JSONObject output=new JSONObject(resolve(stem,bytes));
            if(output.has("error")) throw new IOException(output.getString("error"));
            JSONArray members=output.getJSONArray("themes");
            List<Palette> result=new ArrayList<>();
            Set<String> names=new HashSet<>();
            for(int i=0;i<members.length();i++) {
                Palette palette=new Palette(members.getJSONObject(i),source);
                if(!names.add(palette.name)) throw new IOException("Duplicate theme "+palette.name);
                result.add(palette);
            }
            return result;
        } catch(JSONException e) { throw new IOException("Invalid theme response",e); }
    }

    static byte[] read(InputStream in) throws IOException {
        if(in==null) throw new IOException("No data returned by file picker");
        ByteArrayOutputStream bytes=new ByteArrayOutputStream();
        byte[] buffer=new byte[8192];
        int n;
        while((n=in.read(buffer))!=-1) {
            if(bytes.size()+n>LIMIT) throw new IOException("Theme file exceeds 1 MiB.");
            bytes.write(buffer,0,n);
        }
        return bytes.toByteArray();
    }

    private static byte[] read(Path file) throws IOException {
        if(!Files.isRegularFile(file,LinkOption.NOFOLLOW_LINKS))
            throw new IOException("Expected a regular file");
        try(InputStream in=Files.newInputStream(file)) { return read(in); }
    }

    // Run on a serial worker. Keep the last successful version of each file
    // through partial saves. A deleted file is removed from the catalog.
    void reload() {
        errors.clear();
        List<Path> paths=new ArrayList<>();
        try {
            Files.createDirectories(directory);
            try(DirectoryStream<Path> files=Files.newDirectoryStream(directory,"*.json")) {
                for(Path path:files) if(!path.getFileName().toString().startsWith(".")) paths.add(path);
            }
        } catch(IOException e) { errors.add("Cannot read themes. "+e.getMessage()); return; }
        Collections.sort(paths);
        palettes.clear();
        for(Palette p:builtins) palettes.put(p.name,p);
        Set<String> seen=new HashSet<>();
        for(Path path:paths) {
            String file=path.getFileName().toString();
            seen.add(file);
            try {
                List<Palette> valid=parse(path,read(path));
                for(Palette p:valid) if(palettes.containsKey(p.name))
                    throw new IOException("Theme name already in use. "+p.name);
                cache.put(file,valid);
            } catch(IOException e) { errors.add(file+" — "+e.getMessage()); }
            for(Palette p:cache.getOrDefault(file,Collections.emptyList())) palettes.putIfAbsent(p.name,p);
        }
        cache.keySet().retainAll(seen);
        if(!Files.exists(settings,LinkOption.NOFOLLOW_LINKS)) {
            mode="dark"; light=LIGHT; dark=DARK;
            return;
        }
        try {
            Object selected=new JSONObject(new String(read(settings),StandardCharsets.UTF_8)).get("theme");
            if(selected instanceof String fixed) {
                Palette p=palettes.get(fixed);
                if(p==null) throw new IOException("Unknown theme "+fixed);
                mode=p.appearance;
                if(p.dark()) dark=p.name; else light=p.name;
            } else if(selected instanceof JSONObject pair) {
                String next=pair.optString("mode","system");
                checkMode(next);
                String nextLight=pair.getString("light"), nextDark=pair.getString("dark");
                checkTheme(nextLight,false);
                checkTheme(nextDark,true);
                mode=next; light=nextLight; dark=nextDark;
            } else throw new IOException("Expected a theme name or a light/dark pair");
        } catch(IOException|JSONException e) { errors.add("appearance.json — "+e.getMessage()); }
    }

    private static void checkMode(String mode) throws IOException {
        if(!"light".equals(mode) && !"dark".equals(mode) && !"system".equals(mode))
            throw new IOException("Mode must be system, light or dark");
    }

    private void checkTheme(String name,boolean night) throws IOException {
        Palette p=palettes.get(name);
        if(p==null) throw new IOException("Unknown theme "+name);
        if(p.dark()!=night) throw new IOException(name+" is a "+p.appearance+" theme");
    }

    void select(String nextMode,Palette selected) throws IOException {
        checkMode(nextMode);
        if(selected!=null) checkTheme(selected.name,selected.dark());
        String nextLight=selected!=null && !selected.dark() ? selected.name : light;
        String nextDark=selected!=null && selected.dark() ? selected.name : dark;
        if(!palettes.containsKey(nextLight) || palettes.get(nextLight).dark()) nextLight=LIGHT;
        if(!palettes.containsKey(nextDark) || !palettes.get(nextDark).dark()) nextDark=DARK;
        try {
            JSONObject choice=new JSONObject().put("mode",nextMode).put("light",nextLight).put("dark",nextDark);
            byte[] bytes=(new JSONObject().put("theme",choice).toString(2)+"\n").getBytes(StandardCharsets.UTF_8);
            write(settings,bytes);
            mode=nextMode; light=nextLight; dark=nextDark;
        } catch(JSONException e) { throw new IOException("Cannot save appearance",e); }
    }

    Path target(String name) throws IOException {
        if(name==null || name.startsWith(".") || name.contains("/") || name.contains("\\") ||
                name.length()>160 || name.trim().length()<=5 || !name.endsWith(".json") ||
                name.chars().anyMatch(Character::isISOControl))
            throw new IOException("Choose a file named like Tide.json.");
        return directory.resolve(name);
    }

    List<Palette> validate(Path path,byte[] bytes) throws IOException {
        List<Palette> themes=parse(path,bytes);
        for(Palette p:themes) {
            Palette previous=palettes.get(p.name);
            if(previous!=null && !path.equals(previous.source))
                throw new IOException("Theme name already in use. "+p.name);
        }
        return themes;
    }

    // Preserve compact palette names (derived from the filename) and never
    // replace a phone file. A family can use a different filename on collision.
    int installDesktop(String name,byte[] data,Set<String> seen) throws IOException {
        Path path=target(name);
        List<Palette> family=parse(path,data);
        if(family.stream().allMatch(p->palettes.containsKey(p.name) || seen.contains(p.name)))
            return -family.size();
        for(Palette p:family) if(palettes.containsKey(p.name) || seen.contains(p.name))
            throw new IOException("Partial theme name conflict");
        if(Files.exists(path,LinkOption.NOFOLLOW_LINKS)) {
            path=target("desktop-"+UUID.nameUUIDFromBytes(data)+".json");
            if(!parse(path,data).get(0).name.equals(family.get(0).name) ||
                    Files.exists(path,LinkOption.NOFOLLOW_LINKS)) throw new IOException("File already exists");
        }
        write(path,data);
        for(Palette p:family) seen.add(p.name);
        return family.size();
    }

    static void write(Path file,byte[] bytes) throws IOException {
        Path tmp=Files.createTempFile(file.getParent(),".jeg-", ".tmp");
        try {
            try(FileOutputStream out=new FileOutputStream(tmp.toFile())) {
                out.write(bytes);
                out.getFD().sync();
            }
            Files.move(tmp,file,StandardCopyOption.ATOMIC_MOVE,StandardCopyOption.REPLACE_EXISTING);
        } finally { Files.deleteIfExists(tmp); }
    }
}
