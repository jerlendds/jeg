package dev.jeg.mobile;

import java.util.ArrayList;

public class ChatFileTest {
    public static void main(String[] args) {
        var links=new ArrayList<ChatFile.Match>();
        String body="See [diff](src/a.rs#L12-L19), /tmp/file.txt:5:2 and README.md. "
                +"file:///tmp/a+b%20c.java ../lib/app.ts:9";
        ChatFile.scan(body,links::add);
        assert links.size()==5:links;
        assert links.get(0).file().equals(new ChatFile("src/a.rs",12));
        assert links.get(1).file().equals(new ChatFile("/tmp/file.txt",5));
        assert links.get(2).file().path().equals("README.md");
        assert links.get(3).file().resolve(null).equals("/tmp/a+b c.java");
        assert links.get(4).file().resolve("/work/app").equals("/work/lib/app.ts");
        assert links.get(4).file().resolve(null)==null;
        for(var link:links) assert !body.substring(link.start(),link.end()).endsWith(".");
        links.clear();
        ChatFile.scan("https://host/file.rs [web](https://host/a.py) [bad](foo%00.txt) "
                +"[section](#intro) and/or /tmp/ 1.2.3",links::add);
        assert links.isEmpty():links;
    }
}
