package dev.jeg.mobile;

import android.graphics.Canvas;
import android.graphics.Typeface;
import android.graphics.Paint;
import android.text.*;
import android.text.style.ForegroundColorSpan;
import android.view.*;
import android.widget.*;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.*;
import java.util.*;
import java.util.regex.*;
import org.json.*;

final class SourceEditor {
    private final Workbench host;
    private final Direct direct;
    private final Remote remote;
    private final Path file;
    private final Runnable close;
    private final ProjectTree tree;
    private final LinearLayout tools, tabs;
    private final FrameLayout canvas;
    private final HorizontalScrollView tabScroll;
    private final EditText search;
    private final LinkedHashMap<String,Tab> documents=new LinkedHashMap<>();
    private Tab active;
    private Code code;
    private String name, remotePath;
    private boolean busy, locked;
    private ImageButton runMod, lock, shift, saveButton, undo, redo;
    private int opening;

    private final class Tab {
        final String path;
        final Code editor;
        final TextView label;
        String original,revision;
        boolean dirty;

        Tab(String path,Remote.Document doc) {
            this.path=path;
            original=doc.text;
            revision=doc.revision;
            editor=new Code(host);
            editor.restyle(host.appearance.active);
            editor.setText(original,TextView.BufferType.EDITABLE);
            editor.setSelection(0);
            label=new TextView(host);
            label.setSingleLine();
            label.setGravity(Gravity.CENTER_VERTICAL);
            label.setTextSize(14);
            label.setMaxWidth(dp(240));
            label.setEllipsize(TextUtils.TruncateAt.MIDDLE);
            label.setPadding(dp(12),0,dp(14),0);
            label.setCompoundDrawablePadding(dp(7));
            label.setCompoundDrawablesRelativeWithIntrinsicBounds(ProjectTree.icon(path),0,0,0);
            label.setOnClickListener(v->activate(this));
            label.setOnLongClickListener(v->{closeTab(this);return true;});
            editor.addTextChangedListener(new TextWatcher(){
                public void beforeTextChanged(CharSequence s,int start,int count,int after) {}
                public void onTextChanged(CharSequence s,int start,int before,int count) {}
                public void afterTextChanged(Editable s) { update(); }
            });
            update();
        }

        void update() {
            dirty=!original.contentEquals(editor.getText());
            ModProject project=host.mods.project(remote);
            String title=new java.io.File(path).getName();
            if(project!=null && project.names.containsKey(path)) title=path.substring(project.root.length()+1);
            label.setText((dirty?"●  ":"")+title);
            label.setContentDescription(title+(dirty?", unsaved":""));
            if(active==this) buttons();
        }

        void tint() {
            var p=host.appearance.active;
            int type=ProjectTree.icon(path);
            int color=p.get(active==this?"accent":type==R.drawable.editor ||
                    type==R.drawable.python_file?"syntax.string":"foreground");
            label.setTextColor(color);
            label.setCompoundDrawableTintList(android.content.res.ColorStateList.valueOf(color));
            label.setSelected(active==this);
            android.graphics.drawable.GradientDrawable bg=new android.graphics.drawable.GradientDrawable();
            bg.setColor(p.get(active==this?"accent":"chrome"));
            android.graphics.drawable.LayerDrawable layers=new android.graphics.drawable.LayerDrawable(
                    new android.graphics.drawable.Drawable[]{bg,new android.graphics.drawable.ColorDrawable(p.get("chrome"))});
            layers.setLayerInset(1,0,0,0,dp(2));
            label.setBackground(layers);
        }
    }

    SourceEditor(Workbench host,String name,String text,Path file,Runnable close) {
        this(host,null,null,close,name,new Remote.Document(text,null),file);
    }
    SourceEditor(Workbench host,Remote remote,String root,Runnable close) {
        this(host,remote,root,close,null,null,null);
    }
    SourceEditor(Workbench host,Remote remote,String root,Runnable close,String path,Remote.Document doc) {
        this(host,remote,root,close,path,doc,null);
    }

    private SourceEditor(Workbench host,Remote remote,String root,Runnable close,
                         String path,Remote.Document doc,Path file) {
        this.host=host;
        this.remote=remote;
        this.file=file;
        this.close=close;
        direct=remote instanceof Direct d?d:null;
        locked=file==null && direct==null;
        LinearLayout body=host.open(file!=null?Workbench.Screen.VIEW:Workbench.Screen.DOCUMENT,"",this::back);
        host.commands.beforeLeave=this::leave;
        host.commands.add("Editor: Close file","back tab",()->closeTab(active));
        host.currentEditor=this;
        tree=file!=null?null:new ProjectTree(host,body,remote,root,this::open);
        toolbar();
        tabScroll=new HorizontalScrollView(host);
        tabScroll.setHorizontalScrollBarEnabled(false);
        tabs=host.row();
        tabScroll.addView(tabs);
        body.addView(tabScroll,-1,dp(42));
        body.addView(host.divider(),-1,dp(1));
        tools=host.row();
        tools.setVisibility(View.GONE);
        search=host.field("Find or :line","");
        search.setOnEditorActionListener((v,a,e)->{ find();return true; });
        host.fill(tools,search);
        tools.addView(host.icon(R.drawable.chevron,"Next match",this::find));
        tools.getChildAt(1).setRotation(180);
        tools.addView(host.icon(R.drawable.close_small,"Close search",this::hideSearch));
        body.addView(tools);
        canvas=new FrameLayout(host);
        host.fill(body,canvas);
        body.addView(host.divider(),-1,dp(1));
        shortcuts(body);
        commands();
        host.style(p->{
            tabScroll.setBackgroundColor(p.get("chrome"));
            for(Tab tab:documents.values()) {
                tab.tint();
                tab.editor.restyle(p);
            }
        });
        if(doc!=null) add(path,doc);
        else {
            empty();
            tree.show();
        }
    }

    private int dp(int n) { return host.dp(n); }
    private ImageButton tool(int image,String title,Runnable action) {
        ImageButton button=host.icon(image,title,action);
        button.setPadding(dp(9),dp(9),dp(9),dp(9));
        button.setScaleType(ImageView.ScaleType.CENTER_INSIDE);
        host.header.addView(button,new LinearLayout.LayoutParams(0,dp(50),1));
        return button;
    }

    private void toolbar() {
        if(tree!=null) tool(R.drawable.menu_lines,"Project files",tree::show);
        else tool(R.drawable.back,"Back",this::back);
        host.header.addView(new Space(host),new LinearLayout.LayoutParams(0,1,1.1f));
        if(file!=null || direct!=null) {
            undo=tool(R.drawable.undo_edit,"Undo",()->edit(android.R.id.undo));
            redo=tool(R.drawable.redo_edit,"Redo",()->edit(android.R.id.redo));
            saveButton=tool(R.drawable.save_file,"Save",this::saveActive);
        }
        if(file!=null) tool(R.drawable.run_view,"Run",()->save(true));
        if(remote!=null) runMod=tool(R.drawable.run_view,"Run mobile mod",()->{
            if(active!=null) host.mods.preview(remote,modName(),code.getText().toString());
        });
        if(direct!=null) tool(R.drawable.language_tools,"LSP",this::languageMenu);
        if(tree!=null) tool(R.drawable.add_file,"Open another file",tree::show);
        if(file==null && direct==null) tool(R.drawable.search,"Find",this::showSearch);
        lock=tool(locked?R.drawable.locked:R.drawable.unlocked,"Read only",this::toggleLock);
        tool(R.drawable.more,"Editor options",this::options);
    }

    private String modName() {
        ModProject project=host.mods.project(remote);
        return active==null || project==null?null:project.names.get(active.path);
    }

    void modsChanged() {
        if(tree==null) return;
        tree.rebuild();
        buttons();
        ModProject project=host.mods.project(remote);
        if(project==null || remote==null || busy) return;
        for(Tab tab:documents.values()) {
            String source=project.sources.get(tab.path);
            if(source==null || source.equals(tab.original)) continue;
            if(tab.dirty) {
                host.toast("PC changes detected. Your edits were kept.");
                continue;
            }
            // Reopen to get the save revision alongside the latest source.
            String original=tab.original;
            host.async("Cannot refresh "+tab.path,()->{
                Remote.Document disk=remote.open(tab.path);
                return ()->{
                    if(busy || tab.dirty || documents.get(tab.path)!=tab ||
                            !original.equals(tab.original) || host.mods.project(remote)!=project) return;
                    int cursor=Math.max(0,tab.editor.getSelectionStart());
                    tab.original=disk.text;
                    tab.revision=disk.revision;
                    tab.editor.setText(disk.text);
                    tab.editor.setSelection(Math.min(cursor,disk.text.length()));
                };
            });
        }
    }

    private void buttons() {
        if(runMod!=null) runMod.setVisibility(modName()==null?View.GONE:View.VISIBLE);
        if(saveButton==null) return;
        saveButton.setEnabled(active!=null && !busy && !locked);
        saveButton.setAlpha(active!=null && active.dirty && !locked?1f:.65f);
        for(ImageButton button:new ImageButton[]{undo,redo}) {
            button.setEnabled(active!=null && !locked);
            button.setAlpha(button.isEnabled()?1f:.38f);
        }
    }

    private void options() {
        LinkedHashMap<String,Runnable> options=new LinkedHashMap<>();
        if(active!=null) {
            options.put("Find or go to line",this::showSearch);
            options.put("Close file",()->closeTab(active));
            if(remote!=null && name.endsWith(".json")) options.put("Apply theme",this::applyTheme);
        }
        options.put("Command palette",host::showCommands);
        options.put("Appearance",host.appearance::show);
        options.put("Leave editor",()->leave(close));
        String[] titles=options.keySet().toArray(new String[0]);
        host.dialog().setItems(titles,(d,i)->options.get(titles[i]).run()).show();
    }

    private void commands() {
        host.commands.add("Editor: Find in file","go to line search text",this::showSearch);
        host.commands.add("Editor: Find next","search match",this::find);
        host.commands.add("Editor: Select all","highlight text",()->{
            if(code!=null) { code.requestFocus(); code.selectAll(); }
        });
        if(file!=null) host.commands.add("Editor: Run view.js","save preview quickjs gpui",()->save(true));
        if(tree!=null) {
            host.commands.add("Editor: Project files","drawer explorer open",tree::show);
            host.commands.add("Editor: Apply theme","json colors",this::applyTheme);
        }
        if(file!=null || direct!=null) {
            host.commands.add("Editor: Save file","write changes",this::saveActive);
            host.commands.add("Editor: Undo","revert",()->edit(android.R.id.undo));
            host.commands.add("Editor: Redo","restore",()->edit(android.R.id.redo));
        }
        if(direct!=null) {
            host.commands.add("Editor: Completions","lsp suggest",()->language("complete"));
            host.commands.add("Editor: Symbol info","lsp hover docs",()->language("hover"));
            host.commands.add("Editor: Diagnostics","lsp errors warnings",()->language("diagnostics"));
        }
    }

    private void applyTheme() {
        if(code==null || !name.endsWith(".json")) { host.toast("Open a JSON theme first"); return; }
        host.appearance.importEditor(name,code.getText().toString().getBytes(StandardCharsets.UTF_8));
    }

    private void languageMenu() {
        if(code==null) { tree.show();return; }
        host.dialog().setTitle("Desktop Jeg").setItems(new String[]{"Completions","Symbol info","Diagnostics"},
                (d,i)->language(new String[]{"complete","hover","diagnostics"}[i])).show();
    }

    private void toggleLock() {
        if(file==null && direct==null) { host.toast(remote==null?"Cached files are read only":"SSH files are read only");return; }
        locked=!locked;
        lock.setImageResource(locked?R.drawable.locked:R.drawable.unlocked);
        lock.setSelected(locked);
        lock.setContentDescription(locked?"Enable editing":"Read only");
        if(code!=null) code.lock(locked);
        buttons();
    }
    private void edit(int action) {
        if(code!=null && !locked) code.onTextContextMenuItem(action);
    }
    private void saveActive() {
        if(code==null || locked) return;
        if(file!=null) save(false); else saveRemote();
    }

    private void shortcuts(LinearLayout body) {
        HorizontalScrollView strip=new HorizontalScrollView(host);
        strip.setHorizontalScrollBarEnabled(false);
        LinearLayout keys=host.row();
        host.style(p->strip.setBackgroundColor(p.get("chrome")));
        shortcut(keys,R.drawable.commands,"Command palette",host::showCommands);
        shortcut(keys,R.drawable.tab_key,"Tab",()->insert("  "));
        shift=shortcut(keys,R.drawable.shift_key,"Extend selection",()->{
            shift.setSelected(!shift.isSelected());
            tintShift(host.appearance.active);
        });
        host.style(this::tintShift);
        String[] arrows={"Left","Up","Right","Down"};
        for(int i=0;i<4;i++) {
            int dir=i;
            ImageButton button=shortcut(keys,R.drawable.chevron,arrows[i]+" arrow",()->move(dir));
            button.setRotation(i*90-90);
        }
        for(String key:new String[]{"(",")","\"","{","}","[","]",";",":","=","/","'","`","=>","_","<",">"}) {
            TextView button=host.label(key,"foreground");
            button.setGravity(Gravity.CENTER);
            button.setPadding(0,0,0,0);
            button.setTypeface(Typeface.MONOSPACE);
            button.setOnClickListener(v->insert(key));
            keys.addView(button,dp(36),dp(44));
        }
        strip.addView(keys);
        body.addView(strip,-1,dp(44));
    }

    private ImageButton shortcut(LinearLayout keys,int image,String label,Runnable action) {
        ImageButton button=host.icon(image,label,action);
        button.setPadding(dp(10),dp(10),dp(10),dp(10));
        button.setScaleType(ImageView.ScaleType.FIT_CENTER);
        keys.addView(button,dp(38),dp(44));
        return button;
    }
    private void tintShift(ThemeFiles.Palette p) {
        shift.setColorFilter(p.get(shift.isSelected()?"accent":"foreground"));
        host.touch(shift,p.get(shift.isSelected()?"selected":"chrome"),p.get("accent"));
    }
    private void move(int direction) {
        if(code==null || code.getLayout()==null) return;
        code.requestFocus();
        Editable text=code.getText();
        Layout layout=code.getLayout();
        if(shift.isSelected()) {
            switch(direction) {
                case 0 -> Selection.extendLeft(text,layout);
                case 1 -> Selection.extendUp(text,layout);
                case 2 -> Selection.extendRight(text,layout);
                case 3 -> Selection.extendDown(text,layout);
            }
        } else {
            switch(direction) {
                case 0 -> Selection.moveLeft(text,layout);
                case 1 -> Selection.moveUp(text,layout);
                case 2 -> Selection.moveRight(text,layout);
                case 3 -> Selection.moveDown(text,layout);
            }
        }
        code.bringPointIntoView(code.getSelectionEnd());
    }
    private void insert(String value) {
        if(code==null || locked) return;
        code.requestFocus();
        int a=code.getSelectionStart(), b=code.getSelectionEnd();
        if(a>=0 && b>=0) code.getText().replace(Math.min(a,b),Math.max(a,b),value);
    }

    private void open(String path) {
        int request=++opening;
        if(documents.containsKey(path)) { activate(documents.get(path)); return; }
        if(documents.size()>=8) { host.toast("Close a tab before opening another file.");return; }
        if(remote==null) {
            String source=host.mods.project(null).sources.get(path);
            if(source!=null) add(path,new Remote.Document(source,null));
            return;
        }
        host.message("Opening "+new java.io.File(path).getName()+"…");
        host.async("Cannot open "+path,()->{
            Remote.Document doc=remote.open(path);
            return ()->{
                if(request!=opening) return;
                host.message("");
                if(documents.containsKey(path)) activate(documents.get(path));
                else add(path,doc);
            };
        });
    }

    private void add(String path,Remote.Document doc) {
        if(busy) { host.toast("Wait for the save to finish.");return; }
        Tab tab=new Tab(path,doc);
        documents.put(path,tab);
        tabs.addView(tab.label,-2,-1);
        activate(tab);
    }

    private void activate(Tab tab) {
        if(busy) { host.toast("Wait for the save to finish.");return; }
        ++opening;
        host.message("");
        active=tab;
        code=tab.editor;
        remotePath=tab.path;
        name=new java.io.File(remotePath).getName();
        if(tree!=null) tree.select(remotePath);
        for(Tab item:documents.values()) item.tint();
        tabScroll.setVisibility(View.VISIBLE);
        tab.label.post(()->tab.label.requestRectangleOnScreen(
                new android.graphics.Rect(0,0,tab.label.getWidth(),tab.label.getHeight()),true));
        canvas.removeAllViews();
        canvas.addView(code,-1,-1);
        code.lock(locked);
        code.requestFocus();
        shift.setSelected(false);
        tintShift(host.appearance.active);
        buttons();
    }

    private void empty() {
        active=null;
        code=null;
        tree.select(null);
        tabScroll.setVisibility(View.GONE);
        tools.setVisibility(View.GONE);
        canvas.removeAllViews();
        TextView open=host.label("Open a file","accent");
        open.setGravity(Gravity.CENTER);
        open.setOnClickListener(v->tree.show());
        canvas.addView(open,-1,-1);
        buttons();
    }

    private void closeTab(Tab tab) {
        if(tab==null || busy) return;
        if(file!=null) { leave(close); return; }
        Runnable remove=()->{
            documents.remove(tab.path);
            tabs.removeView(tab.label);
            if(documents.isEmpty()) { empty();tree.show(); }
            else if(active==tab) activate(documents.values().iterator().next());
        };
        if(tab.dirty) discard("Discard changes to "+new java.io.File(tab.path).getName()+"?",remove);
        else remove.run();
    }

    private void back() {
        if(tree!=null && tree.close()) return;
        if(tools.isShown()) { hideSearch();return; }
        leave(close);
    }
    private void leave(Runnable next) {
        if(busy) { host.toast("Waiting for the host to finish saving"); return; }
        List<String> dirty=new ArrayList<>();
        for(Tab tab:documents.values()) if(tab.dirty) dirty.add(new java.io.File(tab.path).getName());
        if(dirty.isEmpty()) next.run();
        else discard("Discard changes to "+String.join(", ",dirty)+"?",next);
    }
    private void discard(String question,Runnable next) {
        host.dialog().setTitle(question).setNegativeButton("Keep editing",null)
                .setPositiveButton("Discard",(d,w)->next.run()).show();
    }
    private void showSearch() {
        if(code==null) return;
        tools.setVisibility(View.VISIBLE);
        host.showKeyboard(search);
        search.selectAll();
    }
    private void hideSearch() {
        tools.setVisibility(View.GONE);
        if(code!=null) code.requestFocus();
    }

    void showLine(int line) {
        Code editor=code;
        editor.post(()->{
            if(code==editor) selectLine(line);
        });
    }

    private void selectLine(int number) {
        int line=number-1;
        if(line<0 || line>=code.getLineCount()) { host.toast("No such line"); return; }
        Layout layout=code.getLayout();
        code.requestFocus();
        code.setSelection(layout.getLineStart(line),layout.getLineEnd(line));
        code.bringPointIntoView(layout.getLineStart(line));
    }

    private void find() {
        if(code==null || search.length()==0) { showSearch(); return; }
        String query=search.getText().toString();
        if(query.matches(":[0-9]{1,7}")) {
            selectLine(Integer.parseInt(query.substring(1)));
            return;
        }
        int start=code.getText().toString().indexOf(query,Math.max(0,code.getSelectionEnd()));
        if(start==-1) { host.toast("No match"); return; }
        code.requestFocus(); code.setSelection(start,start+query.length()); code.bringPointIntoView(start);
    }

    private boolean querying;

    private void language(String feature) {
        if(active==null) return;
        Tab target=active;
        String path=target.path;
        if(querying || busy) { host.toast("A request is already in progress"); return; }
        if(!active.original.contentEquals(code.getText())) {
            host.toast("Save changes before querying desktop Jeg.");
            return;
        }
        int cursor=Math.max(0,code.getSelectionStart());
        String text=active.original, version=active.revision;
        int page=host.page;
        querying=true;
        host.message("Querying desktop Jeg…");
        Thread request=new Thread(()->{
            try {
                int offset=text.substring(0,cursor).replace("\r\n","\n").getBytes(StandardCharsets.UTF_8).length;
                JSONObject reply=direct.language(path,version,offset,feature);
                host.ui.post(()->{
                    if(host.page!=page) return;
                    querying=false;
                    if(target!=active) return;
                    host.message("");
                    if(!version.equals(active.revision) || !text.contentEquals(code.getText())) {
                        host.toast("File changed. Request language help again.");
                        return;
                    }
                    showLanguage(feature,reply,text);
                });
            } catch(Exception error) {
                host.ui.post(()->{
                    if(host.page!=page) return;
                    querying=false;
                    if(target!=active) return;
                    host.problem("Desktop language service",error);
                });
            }
        },"Jeg language query");
        request.start();
    }

    private void showLanguage(String feature,JSONObject reply,String text) {
        if(feature.equals("hover")) {
            String info=reply.optString("info");
            if(info.isEmpty()) host.toast("No symbol information here");
            else host.dialog().setTitle("Symbol info").setMessage(info).setPositiveButton("Close",null).show();
            return;
        }
        boolean diagnostics=feature.equals("diagnostics");
        JSONArray items=reply.optJSONArray("items");
        if(items==null || items.length()==0) {
            host.toast(diagnostics?"No reported diagnostics":"No completions here");
            return;
        }
        String[] labels=new String[items.length()];
        for(int i=0;i<labels.length;i++) labels[i]=items.optJSONObject(i).optString("label");
        host.dialog().setTitle(diagnostics?"Diagnostics":"Completions").setItems(labels,(dialog,index)->{
            if(!text.contentEquals(code.getText())) return;
            JSONObject item=items.optJSONObject(index);
            int start=sourceIndex(text,item.optInt(diagnostics?"offset":"start",-1));
            int end=diagnostics?start:sourceIndex(text,item.optInt("end",-1));
            if(start<0 || end<start) { host.toast("Invalid language server range"); return; }
            code.requestFocus();
            if(diagnostics) code.setSelection(start);
            else {
                if(locked) { host.toast("Enable editing to insert a completion.");return; }
                String insert=item.optString("text");
                code.getText().replace(start,end,insert);
                code.setSelection(start+insert.length());
            }
        }).setNegativeButton("Cancel",null).show();
    }

    // Desktop buffers normalize CRLF. Android selections count both code units.
    private static int sourceIndex(String text,int normalized) {
        int i=0;
        if(normalized<0) return -1;
        while(normalized-->0) {
            if(i==text.length()) return -1;
            i+=text.startsWith("\r\n",i)?2:1;
        }
        return i;
    }

    private void saveRemote() {
        if (busy) return;
        String text = code.getText().toString();
        if (active.original.equals(text)) { host.toast("No unsaved changes"); return; }
        if(modName()!=null && text.getBytes(StandardCharsets.UTF_8).length>65536) {
            host.toast("Mobile screens must fit in 64 KiB.");
            return;
        }
        if (text.getBytes(StandardCharsets.UTF_8).length>524288) {
            host.toast("File exceeds 512 KiB"); return;
        }
        busy=true;
        buttons();
        host.message("Saving "+name+"…");
        host.async("Cannot save "+name,()->{
            try {
                String updated=direct.save(remotePath,active.revision,text);
                return ()->{
                    busy=false;
                    active.revision=updated;
                    active.original=text;
                    active.update();
                    host.message("");
                    if(modName()!=null) host.mods.start(remote);
                    host.toast("Saved "+name);
                };
            } catch(Exception e) {
                return ()->{
                    busy=false;
                    buttons();
                    host.problem("Cannot save "+name,e);
                    if(e instanceof Direct.Failure failure && failure.code.equals("conflict"))
                        reviewChanges();
                };
            }
        });
    }

    private void reviewChanges() {
        Tab target=active;
        host.async("Cannot read the current host file",()->{
            Remote.Document disk=direct.open(target.path);
            return ()->{
                if(active!=target) return;
                TextView contents=host.label(disk.text,"foreground");
                contents.setTypeface(Typeface.MONOSPACE);
                contents.setTextIsSelectable(true);
                ScrollView view=new ScrollView(host);
                view.addView(contents);
                host.dialog()
                    .setTitle(name+" on the host")
                    .setView(view)
                    .setNegativeButton("Keep editing",null)
                    .setNeutralButton("Reload",(d,w)->host.dialog()
                            .setTitle("Discard your edits and load the host version?")
                            .setNegativeButton("Cancel",null)
                            .setPositiveButton("Reload",(a,b)->{
                                active.revision=disk.revision; active.original=disk.text;
                                code.setText(active.original);
                                host.message("");
                            }).show())
                    .setPositiveButton("Use my version",(d,w)->host.dialog()
                            .setTitle("Replace the host version you just reviewed?")
                            .setNegativeButton("Cancel",null)
                            .setPositiveButton("Save my edits",(a,b)->{
                                active.revision=disk.revision; active.original=disk.text;
                                saveRemote();
                            }).show())
                    .show();
            };
        });
    }

    static void writeLocal(Path file,byte[] data) throws IOException {
        ThemeFiles.write(file,data);
    }

    private void save(boolean run) {
        byte[] data = code.getText().toString().getBytes(StandardCharsets.UTF_8);
        if (data.length>65536) { host.toast("View exceeds 64 KiB"); return; }
        if (run && data.length==0) { host.toast("Add a default view export before running."); return; }
        try {
            writeLocal(file,data);
            active.original=new String(data,StandardCharsets.UTF_8);
            active.update();
            if(run) host.preview(); else host.toast("Saved view.js");
        } catch (Exception e) { host.toast("Could not save view.js. " + Problems.describe(e)); }
    }

    private static final class Code extends EditText {
        private static final Pattern TOKENS = Pattern.compile(
                "(//[^\\n]*|#[^\\n]*)|(\"[^\"\\n]*\"|'[^'\\n]*'|`[^`\\n]*`)|"+
                "\\b(import|export|from|default|class|extends|fn|function|return|const|let|var|"+
                "pub|use|mod|struct|impl|if|else|for|in|while|switch|case|async|await|def|new|this|self|true|false|null)\\b|\\b[0-9]+\\b");
        private final Paint gutter = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final Runnable repaint = this::highlight;
        private ThemeFiles.Palette palette;
        private final android.text.method.KeyListener editable;
        private int inset;
        Code(Workbench host) {
            super(host);
            setTextSize(14);
            setGravity(Gravity.TOP|Gravity.START);
            setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_FLAG_MULTI_LINE |
                    InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS);
            setTypeface(Typeface.MONOSPACE); setHorizontallyScrolling(true);
            setVerticalScrollBarEnabled(true); setHorizontalScrollBarEnabled(true);
            editable=getKeyListener();
            inset=host.dp(5);
            setIncludeFontPadding(false);
            setLineSpacing(0,1.12f);
            setPadding(host.dp(26),inset,inset,inset);
            gutter.setTextSize(getTextSize()*0.8f);
            gutter.setTypeface(Typeface.MONOSPACE); gutter.setTextAlign(Paint.Align.RIGHT);
            addTextChangedListener(new TextWatcher() {
                public void beforeTextChanged(CharSequence s,int start,int count,int after) {}
                public void onTextChanged(CharSequence s,int start,int before,int count) {}
                public void afterTextChanged(Editable s) {
                    removeCallbacks(repaint); postDelayed(repaint,200);
                }
            });
        }

        void lock(boolean locked) {
            if(locked==(getKeyListener()==null)) return;
            int start=getSelectionStart(),end=getSelectionEnd();
            setTextIsSelectable(locked);
            setKeyListener(locked?null:editable);
            setHorizontallyScrolling(true);
            setTypeface(Typeface.MONOSPACE);
            if(start>=0 && end>=0) setSelection(start,end);
        }

        void restyle(ThemeFiles.Palette p) {
            palette=p;
            setBackgroundColor(p.get("background"));
            setTextColor(p.editorForeground);
            Appearance.styleInput(this,p);
            highlight();
            invalidate();
        }

        void highlight() {
            if(palette==null) return;
            int digits=Math.max(2,Integer.toString(getLineCount()).length());
            int width=Math.round(gutter.measureText("0")*digits)+3*inset;
            if(getPaddingLeft()!=width) setPadding(width,inset,inset,inset);
            Editable s = getText();
            for (ForegroundColorSpan span : s.getSpans(0,s.length(),ForegroundColorSpan.class))
                s.removeSpan(span);
            Matcher m = TOKENS.matcher(s.toString());
            int budget = 10000;
            while (budget-- > 0 && m.find()) {
                int color=palette.get(m.start(1)>=0 ? "syntax.comment" : m.start(2)>=0 ? "syntax.string" :
                        m.start(3)>=0 ? "syntax.keyword" : "syntax.number");
                s.setSpan(new ForegroundColorSpan(color),m.start(),m.end(),Spanned.SPAN_EXCLUSIVE_EXCLUSIVE);
            }
        }

        @Override protected void onDraw(Canvas c) {
            Layout layout=getLayout();
            if(layout==null || palette==null) { super.onDraw(c);return; }
            int sx=getScrollX(), sy=getScrollY(), top=getTotalPaddingTop();
            int active=getSelectionEnd()<0?-1:layout.getLineForOffset(getSelectionEnd());
            if(active>=0) {
                gutter.setColor(palette.get("selected"));
                gutter.setAlpha(100);
                c.drawRect(sx,top+layout.getLineTop(active),sx+getWidth(),top+layout.getLineBottom(active),gutter);
            }
            int save=c.save();
            c.clipRect(sx+getPaddingLeft()-inset,sy,sx+getWidth(),sy+getHeight());
            super.onDraw(c);
            c.restoreToCount(save);
            int edge=sx+getPaddingLeft()-inset;
            gutter.setColor(palette.gutter);
            c.drawRect(sx,sy,edge,sy+getHeight(),gutter);
            gutter.setColor(palette.get("border"));
            c.drawRect(edge-1,sy,edge,sy+getHeight(),gutter);
            int first=layout.getLineForVertical(sy-top);
            int last=layout.getLineForVertical(sy+getHeight()-top);
            for(int i=first;i<=last;i++) {
                gutter.setColor(i==active?palette.editorForeground:palette.lineNumber);
                c.drawText(Integer.toString(i+1),edge-inset,top+layout.getLineBaseline(i),gutter);
            }
        }
    }
}
