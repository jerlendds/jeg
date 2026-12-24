package dev.jeg.mobile;

import android.widget.*;
import java.io.File;
import java.util.*;

/** Project shortcuts and terminal working directories are starting points. */
final class Browser {
    private final Workbench host;
    private final Remote connection;
    private final String terminalDirectory;
    private final Deque<String> history=new ArrayDeque<>();

    Browser(Workbench host,Remote connection,String terminalDirectory) {
        this.host=host; this.connection=connection; this.terminalDirectory=terminalDirectory;
    }

    void start() {
        if (terminalDirectory!=null) visit(terminalDirectory);
        else if (connection instanceof Direct direct) {
            host.open(Workbench.Screen.FILES,"Locations",host::terminal);
            host.message("Loading locations…");
            host.async("Cannot list locations",()->{
                List<String> places=direct.locations();
                return ()->{host.message("");host.choices(places,i->visit(places.get(i)));};
            });
        } else visit("/");
    }

    private void visit(String path) {
        if(!path.equals(history.peek())) history.push(path);
        show();
    }

    private void places() {
        if(!(connection instanceof Direct direct)) {visit("/");return;}
        host.async("Cannot list locations",()->{
            LinkedHashSet<String> values=new LinkedHashSet<>();
            if(terminalDirectory!=null) values.add(terminalDirectory);
            values.addAll(direct.locations());
            String[] paths=values.toArray(new String[0]);
            return ()->host.dialog().setTitle("Locations")
                    .setItems(paths,(dialog,i)->visit(paths[i])).setNegativeButton("Cancel",null).show();
        });
    }

    private void show() {
        String dir=history.element();
        LinearLayout body=host.open(Workbench.Screen.FILES,"Files",()->{
            history.pop();
            if(history.isEmpty()) host.terminal(); else show();
        });
        host.commands.add("Files: Show places","locations project home",this::places);
        host.commands.navigate("Files: Refresh folder","reload directory",this::show);
        if(connection instanceof Direct direct) {
            Runnable shell=()->host.openShell(direct,dir);
            host.headerButton("+ Terminal",shell);
            host.commands.navigate("Terminal: New shell here","create open terminal folder",shell);
        }
        LinearLayout bar=host.row();
        String parent=new File(dir).getParent();
        if(parent!=null) host.commands.navigate("Files: Parent folder","directory up",()->visit(parent));
        Button up=host.button("↑",()->{if(parent!=null)visit(parent);});
        up.setEnabled(parent!=null);up.setContentDescription("Parent folder");
        bar.addView(up);
        EditText location=host.field("Absolute path",dir);
        host.commands.add("Files: Go to folder","absolute path directory",()->{
            host.showKeyboard(location);
            location.selectAll();
        });
        host.fill(bar,location);
        Runnable go=()->{
            String path=location.getText().toString();
            if(!path.startsWith("/")) {location.setError("Enter an absolute directory path");return;}
            visit(new File(path).toPath().normalize().toString());
        };
        location.setOnEditorActionListener((v,a,e)->{go.run();return true;});
        bar.addView(host.button("Go",go));
        bar.addView(host.button("Places",this::places));
        body.addView(bar);
        host.message("Loading files…");
        host.async("Cannot list "+dir,()->{
            List<String> entries=connection.list(dir);
            return ()->{
                host.message(entries.isEmpty()?"Empty directory":"");
                host.choices(entries,i->{
                    String name=entries.get(i);
                    String path=new File(dir,name).getPath();
                    if(name.endsWith("/")) visit(path);
                    else {
                        host.message("Opening "+name+"…");
                        host.async("Cannot open "+name,()->{
                            Remote.Document doc=connection.open(path);
                            return ()->new SourceEditor(host,name,path,doc,connection,this::show);
                        });
                    }
                });
            };
        });
    }
}
