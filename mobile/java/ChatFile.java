package dev.jeg.mobile;

import java.net.URLDecoder;
import java.nio.file.Paths;
import java.util.regex.Pattern;
import java.util.function.Consumer;

record ChatFile(String path,int line) {
    private static final Pattern LINK=Pattern.compile(
            "\\[[^\\]\\n]{1,512}\\]\\(([^)\\n]{1,4096})\\)|\\b[a-zA-Z][\\w+.-]*://\\S+|"
            +"(?<![\\w./:])(?:/|\\.\\.?/|[\\w@.-]+/)[\\w@+./#:-]+|"
            +"(?<![\\w./:@])[\\w.-]+\\.\\w+(?:[:#][\\w:-]+)?");
    private static final Pattern LOCATION=Pattern.compile("(?::|#L)(\\d{1,7})(?::\\d+|C\\d+|-L?\\d+)?$");
    record Match(int start,int end,ChatFile file) {}

    static void scan(String text,Consumer<Match> accept) {
        var matcher=LINK.matcher(text);
        while(matcher.find()) {
            boolean markdown=matcher.group(1)!=null;
            String path=markdown?matcher.group(1):matcher.group();
            int end=matcher.end();
            if(!markdown) {
                while(!path.isEmpty() && ".,:;!?)]`".indexOf(path.charAt(path.length()-1))>=0)
                    path=path.substring(0,path.length()-1);
                end=matcher.start()+path.length();
            }
            if(path.startsWith("file:///")) path=path.substring(7);
            else if(path.contains("://") || path.startsWith("//") || path.startsWith("#")
                    || path.startsWith("~") || path.matches("^[a-zA-Z][\\w+.-]*:[^0-9].*")) continue;
            var location=LOCATION.matcher(path);
            int line=0;
            if(location.find()) {
                line=Integer.parseInt(location.group(1));
                path=path.substring(0,location.start());
            }
            if(path.contains("%")) {
                try { path=URLDecoder.decode(path.replace("+","%2B"),"UTF-8"); }
                catch(java.io.UnsupportedEncodingException | IllegalArgumentException invalid) { continue; }
            }
            if(path.isEmpty() || path.endsWith("/") || path.indexOf(0)>=0 || path.contains("#")) continue;
            if(!markdown && !path.contains("/")) {
                boolean quoted=matcher.start()>0 && text.charAt(matcher.start()-1)=='`';
                if(!quoted && FileKind.of(path)==FileKind.OTHER) continue;
            } else if(!markdown && !path.startsWith("/") && !path.startsWith(".") && !path.contains(".")) continue;
            accept.accept(new Match(matcher.start(),end,new ChatFile(path,line)));
        }
    }

    String resolve(String cwd) {
        if(path.startsWith("/")) return path;
        if(cwd==null || !cwd.startsWith("/")) return null;
        return Paths.get(cwd).resolve(path).normalize().toString();
    }
}
