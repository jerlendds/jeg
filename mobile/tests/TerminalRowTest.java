package dev.jeg.mobile;

import org.json.JSONObject;

public class TerminalRowTest {
    public static void main(String[] args) throws Exception {
        JSONObject row=new JSONObject().put("address","shell-1").put("cwd","/home/me/jeg/")
                .put("process","/usr/bin/codex");
        TerminalRow shell=TerminalRow.from(row);
        assert shell.title().equals("Codex") && !shell.working();
        assert shell.folder().equals("jeg") && shell.cwd().equals("/home/me/jeg/");

        JSONObject report=new JSONObject().put("status","Working");
        row.put("agent",new JSONObject().put("report",report)).put("process","node");
        for(String title:new String[]{"Claude Code","Codex","OpenCode"}) {
            report.put("program",title.toLowerCase(java.util.Locale.ROOT));
            shell=TerminalRow.from(row);
            assert shell.working() && shell.title().equals(title);
        }
        report.put("program","agent");
        row.put("process","claude");
        assert TerminalRow.from(row).title().equals("Claude Code");
        report.put("program","codex");
        row.put("process","bash").put("cwd","/");
        for(String status:new String[]{"Idle","Done","Blocked",""}) {
            report.put("status",status);
            shell=TerminalRow.from(row);
            assert !shell.working() && shell.title().equals("bash") && shell.folder().equals("/");
        }
        row.put("process","");
        assert TerminalRow.from(row).title().equals("shell-1");
        assert TerminalRow.local(0,"Device").title().equals("Android shell");
    }
}
