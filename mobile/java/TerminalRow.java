package dev.jeg.mobile;

import java.io.*;
import java.nio.file.Files;
import java.util.Locale;
import org.json.*;

record TerminalRow(String address,String cwd,String title,boolean working) {
    static TerminalRow from(JSONObject row) throws JSONException {
        JSONObject agent=row.optJSONObject("agent");
        JSONObject report=agent==null?null:agent.optJSONObject("report");
        boolean working=report!=null && "Working".equalsIgnoreCase(report.optString("status"));
        String program=report==null?"":report.optString("program").trim();
        String process=new File(row.optString("process").trim()).getName();
        // Reports persist in terminal history even after returning to the shell.
        String name=working && !program.isEmpty() && !program.equalsIgnoreCase("agent")?program:process;
        String address=row.getString("address");
        String title=switch(name.toLowerCase(Locale.ROOT)) {
            case "claude","claude-code","claude code" -> "Claude Code";
            case "codex" -> "Codex";
            case "opencode" -> "OpenCode";
            case "" -> working?"Agent":address;
            default -> name;
        };
        return new TerminalRow(address,row.getString("cwd"),title,working);
    }

    static TerminalRow local(int pid,String fallback) {
        if(pid>0) {
            try {
                // The foreground process group is field 8, after the parenthesized comm.
                String stat=line(new File("/proc/"+pid+"/stat"));
                int fg=Integer.parseInt(stat.substring(stat.lastIndexOf(')')+2).split(" ")[5]);
                File proc=new File("/proc/"+(fg>0?fg:pid));
                String cwd=Files.readSymbolicLink(new File(proc,"cwd").toPath()).toString();
                return new TerminalRow(null,cwd,line(new File(proc,"comm")),false);
            } catch(IOException | RuntimeException ignored) {
                // Android may restrict procfs, or the foreground process just exited.
            }
        }
        return new TerminalRow(null,fallback,"Android shell",false);
    }

    private static String line(File file) throws IOException {
        try(BufferedReader input=new BufferedReader(new FileReader(file))) {
            String value=input.readLine();
            if(value==null) throw new EOFException();
            return value;
        }
    }

    String folder() {
        String name=new File(cwd).getName();
        return name.isEmpty()?cwd:name;
    }
}
