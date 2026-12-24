package dev.jeg.mobile;

import java.nio.charset.StandardCharsets;
import java.util.List;
import java.util.function.Consumer;

/** Reads only the selected theme using the current desktop connection. */
final class RemoteThemes {
    private final Workbench host;
    private final Remote connection;

    RemoteThemes(Workbench host,Remote connection) {
        this.host=host;
        this.connection=connection;
    }

    private void choose(String title,String[] choices,Consumer<String> selected) {
        if(host.daemon!=connection) return;
        if(choices.length==0) { host.toast("No matching entries in "+title); return; }
        host.dialog().setTitle(title).setItems(choices,(dialog,i)->{
            if(host.daemon==connection) selected.accept(choices[i]);
        }).setNegativeButton("Cancel",null).show();
    }

    void start() {
        host.async("Cannot find desktop home",()->{
            if(connection instanceof Jegd ssh) {
                String home=ssh.homeDirectory();
                return ()->source(home);
            }
            List<String> paths=((Direct)connection).locations();
            return ()->choose("Select your home folder on "+host.hostName,paths.toArray(new String[0]),this::source);
        });
    }

    private void source(String home) {
        String custom=".config/zed/themes";
        String extensions=".local/share/zed/extensions/installed";
        choose("Zed themes in "+home,new String[]{custom,extensions},folder->
                list(new java.io.File(home,folder).getPath(),folder.equals(extensions)));
    }

    private void list(String directory,boolean extensions) {
        host.async("Cannot list "+directory,()->{
            String[] names=connection.themeEntries(directory,extensions);
            return ()->choose(directory,names,name->{
                String path=directory+"/"+name;
                if(extensions) list(path+"/themes",false);
                else host.async("Cannot import "+name,()->{
                    byte[] bytes=connection.open(path).text.getBytes(StandardCharsets.UTF_8);
                    return ()->{
                        if(host.daemon==connection) host.appearance.importEditor(name,bytes);
                    };
                });
            });
        });
    }
}
