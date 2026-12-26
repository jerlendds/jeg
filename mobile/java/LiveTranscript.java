package dev.jeg.mobile;

import java.util.ArrayList;
import java.util.List;

/** Rebuild from the decoded screen because TUIs repaint previous lines. */
final class LiveTranscript {
    static List<AgentTranscript.Entry> parse(String screen) {
        List<AgentTranscript.Entry> rows=new ArrayList<>();
        String[] lines=screen.split("\n");
        int end=lines.length;
        // Codex leaves a suggested prompt above its model and shortcut footer.
        if(end>0 && lines[end-1].contains("? for shortcuts")) {
            for(int i=end-1;i>=Math.max(0,end-10);i--) {
                if(lines[i].trim().startsWith("›")) { end=i; break; }
            }
        }
        String role="Terminal";
        StringBuilder body=new StringBuilder();
        boolean blank=false;
        for(int i=0;i<end;i++) {
            String line=lines[i].trim();
            if(line.isEmpty()) { blank=true; continue; }
            boolean user=line.startsWith("› ") || line.startsWith("❯ ");
            boolean reply=lines[i].startsWith("• ") || lines[i].startsWith("⏺ ");
            if(user || reply) {
                add(rows,role,body);
                role=user?"You":"Agent";
                line=line.substring(2).trim();
            }
            if(body.length()>0) body.append(blank?"\n\n":"\n");
            body.append(user || reply?line:lines[i]);
            blank=false;
        }
        add(rows,role,body);
        return rows;
    }

    private static void add(List<AgentTranscript.Entry> rows,String role,StringBuilder body) {
        if(body.length()>0) rows.add(new AgentTranscript.Entry(role,body.toString(),null));
        body.setLength(0);
    }
}
