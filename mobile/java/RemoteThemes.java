package dev.jeg.mobile;

import java.nio.charset.StandardCharsets;
import java.util.*;

/** Scan the existing desktop bookmarks only when the user taps Import. */
final class RemoteThemes {
    private final Remote connection;
    private final ThemeFiles files;
    private int installed,unchanged,skipped;
    private final Set<String> seen=new HashSet<>();

    RemoteThemes(Remote connection,ThemeFiles files) {
        this.connection=connection;
        this.files=files;
    }

    static List<String> homes(Remote connection) throws Exception {
        if(connection instanceof Jegd ssh) return Collections.singletonList(ssh.homeDirectory());
        List<String> paths=((Direct)connection).locations();
        List<String> homes=new ArrayList<>();
        for(String path:paths)
            if(path.matches("/home/[^/]+|/root")) homes.add(path);
        return homes.isEmpty()?paths:homes;
    }

    String importFrom(String home) throws Exception {
        files.reload();
        for(String app:new String[]{"jeg","zed"}) {
            scan(home+"/.config/"+app+"/themes");
            String extensions=home+"/.local/share/"+app+"/extensions/installed";
            for(String folder:entries(extensions,true)) scan(extensions+"/"+folder+"/themes");
        }
        return "Desktop themes · "+installed+" installed, "+unchanged+" already available, "+skipped+" files skipped";
    }

    private String[] entries(String path,boolean folders) throws Exception {
        try { return connection.themeEntries(path,folders); }
        catch(Direct.Failure e) {
            if(!"operation".equals(e.code)) throw e;
            if(!e.getMessage().contains("No such file")) skipped++;
        } catch(com.jcraft.jsch.SftpException e) {
            if(e.id!=com.jcraft.jsch.ChannelSftp.SSH_FX_NO_SUCH_FILE) skipped++;
        }
        return new String[0];
    }

    private void scan(String directory) throws Exception {
        for(String name:entries(directory,false)) {
            try {
                byte[] data=connection.open(directory+"/"+name).text.getBytes(StandardCharsets.UTF_8);
                int count=files.installDesktop(name,data,seen);
                if(count>0) installed+=count;
                else unchanged-=count;
            } catch(Direct.Failure e) {
                if(!"operation".equals(e.code)) throw e;
                skipped++;
            } catch(java.io.IOException|com.jcraft.jsch.SftpException e) { skipped++; }
        }
    }
}
