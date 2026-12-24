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
import java.util.regex.*;

final class SourceEditor {
    private final Workbench host;
    private final Code code;
    private String original, revision;
    private final String name, remotePath;
    private final Direct direct;
    private boolean busy;
    private final Path file;
    private final Runnable close;
    private final EditText search;

    SourceEditor(Workbench host, String name, String text, Path file, Runnable close) {
        this(host,name,text,file,null,null,null,close);
    }

    SourceEditor(Workbench host,String name,String remotePath,Remote.Document doc,Remote connection,Runnable close) {
        this(host,name,doc.text,null,remotePath,doc.revision,
                connection instanceof Direct d ? d : null,close);
    }

    private SourceEditor(Workbench host,String name,String text,Path file,String remotePath,
                         String revision,Direct direct,Runnable close) {
        this.host=host; this.name=name; this.file=file; this.close=close; original=text;
        this.remotePath=remotePath; this.revision=revision; this.direct=direct;
        boolean editable=file!=null || direct!=null;
        LinearLayout body = host.open(file!=null?Workbench.Screen.VIEW:Workbench.Screen.DOCUMENT,
                name + (editable ? "" : "  ·  read only"), ()->leave(close));
        host.commands.beforeLeave=this::leave;
        host.commands.navigate("Editor: Close file","back",close);
        host.appearanceButton();
        code = new Code(host);
        if(remotePath!=null && name.endsWith(".json")) {
            Runnable apply=()->host.appearance.importEditor(name,
                    code.getText().toString().getBytes(StandardCharsets.UTF_8));
            host.headerButton("Apply theme",apply);
            host.commands.add("Editor: Apply theme","json colors",apply);
        }
        code.setText(text, TextView.BufferType.EDITABLE);
        if (!editable) {
            code.setKeyListener(null);
            code.setTextIsSelectable(true);
        }
        LinearLayout tools = host.row();
        search = host.field("Find or :line", "");
        Runnable focusSearch=()->{
            host.showKeyboard(search);
            search.selectAll();
        };
        host.commands.add("Editor: Find in file","go to line search text",focusSearch);
        host.commands.add("Editor: Find next","search match",()->{
            if(search.length()==0) focusSearch.run(); else find();
        });
        host.commands.add("Editor: Select all","highlight text",()->{ code.requestFocus(); code.selectAll(); });
        search.setOnEditorActionListener((v,a,e) -> { find(); return true; });
        host.fill(tools,search);
        tools.addView(host.button("Next", this::find));
        if (file != null) {
            host.commands.add("Editor: Run view.js","save preview quickjs gpui",()->save(true));
            tools.addView(host.button("Save", () -> save(false)));
            tools.addView(host.primary("Run", () -> save(true)));
        }
        if (direct!=null) tools.addView(host.primary("Save",this::saveRemote));
        body.addView(tools);
        if (editable) {
            host.commands.add("Editor: Save file","write changes",file!=null?()->save(false):this::saveRemote);
            host.commands.add("Editor: Undo","revert",()->code.onTextContextMenuItem(android.R.id.undo));
            host.commands.add("Editor: Redo","restore",()->code.onTextContextMenuItem(android.R.id.redo));
            HorizontalScrollView shortcuts = new HorizontalScrollView(host);
            LinearLayout keys = host.row();
            keys.addView(host.button("Undo", () -> code.onTextContextMenuItem(android.R.id.undo)));
            keys.addView(host.button("Redo", () -> code.onTextContextMenuItem(android.R.id.redo)));
            for (String key : new String[]{"  ", "{","}","(",")","[","]","=>",";", "=", "`", "'", "\""}) {
                keys.addView(host.button(key.equals("  ") ? "Tab" : key, () -> {
                    code.requestFocus();
                    int a=code.getSelectionStart(), b=code.getSelectionEnd();
                    code.getText().replace(Math.min(a,b),Math.max(a,b),key);
                }));
            }
            shortcuts.addView(keys); body.addView(shortcuts);
        }
        host.fill(body,code);
        code.requestFocus();
        code.post(code::highlight);
    }

    private void find() {
        String query = search.getText().toString(), source = code.getText().toString();
        if (query.isEmpty()) return;
        int start, end;
        if (query.matches(":[0-9]{1,7}")) {
            int line = Integer.parseInt(query.substring(1))-1;
            if (line < 0 || line >= code.getLineCount()) { host.toast("No such line"); return; }
            start = code.getLayout().getLineStart(line);
            end = code.getLayout().getLineEnd(line);
        } else {
            start = source.indexOf(query, Math.max(0,code.getSelectionEnd()));
            if (start == -1) start = source.indexOf(query);
            if (start == -1) { host.toast("No match"); return; }
            end = start + query.length();
        }
        code.requestFocus(); code.setSelection(start,end); code.bringPointIntoView(start);
    }

    private void leave(Runnable next) {
        if (busy) { host.toast("Waiting for the host to finish saving"); return; }
        if (original.contentEquals(code.getText())) next.run();
        else host.dialog().setTitle("Discard changes to "+name+"?")
                .setNegativeButton("Keep editing",null)
                .setPositiveButton("Discard",(d,w)->next.run()).show();
    }

    private void saveRemote() {
        if (busy) return;
        String text = code.getText().toString();
        if (original.equals(text)) { host.toast("No unsaved changes"); return; }
        if (text.getBytes(StandardCharsets.UTF_8).length>524288) {
            host.toast("File exceeds 512 KiB"); return;
        }
        busy=true;
        host.message("Saving "+name+"…");
        host.async("Cannot save "+name,()->{
            try {
                String updated=direct.save(remotePath,revision,text);
                return ()->{
                    busy=false;
                    revision=updated;
                    original=text;
                    host.message("");
                    host.toast("Saved "+name);
                };
            } catch(Exception e) {
                return ()->{
                    busy=false;
                    host.problem("Cannot save "+name,e);
                    if(e instanceof Direct.Failure failure && failure.code.equals("conflict"))
                        reviewChanges();
                };
            }
        });
    }

    private void reviewChanges() {
        host.async("Cannot read the current host file",()->{
            Remote.Document disk=direct.open(remotePath);
            return ()->{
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
                                revision=disk.revision; original=disk.text;
                                code.setText(original);
                                host.message("");
                            }).show())
                    .setPositiveButton("Use my version",(d,w)->host.dialog()
                            .setTitle("Replace the host version you just reviewed?")
                            .setNegativeButton("Cancel",null)
                            .setPositiveButton("Save my edits",(a,b)->{
                                revision=disk.revision; original=disk.text;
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
            if (!run) host.toast("Saved view.js");
            close.run();
            if (run) host.preview();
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
        Code(Workbench host) {
            super(host);
            setTextSize(14);
            setGravity(Gravity.TOP|Gravity.START);
            setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_FLAG_MULTI_LINE |
                    InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS);
            setTypeface(Typeface.MONOSPACE); setHorizontallyScrolling(true);
            setVerticalScrollBarEnabled(true); setHorizontalScrollBarEnabled(true);
            setPadding(host.dp(54),host.dp(10),host.dp(12),host.dp(20));
            host.style(p->{
                palette=p;
                setBackgroundColor(p.get("background")); setTextColor(p.editorForeground);
                Appearance.styleInput(this,p); gutter.setColor(p.lineNumber);
                highlight(); invalidate();
            });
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

        void highlight() {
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
            gutter.setColor(palette.gutter);
            c.drawRect(0,getScrollY(),getPaddingLeft(),getScrollY()+getHeight(),gutter);
            gutter.setColor(palette.lineNumber);
            super.onDraw(c);
            Layout layout = getLayout();
            if (layout == null) return;
            int first = layout.getLineForVertical(getScrollY());
            int last = layout.getLineForVertical(getScrollY()+getHeight());
            for (int i=first; i<=last; i++)
                c.drawText(Integer.toString(i+1),getPaddingLeft()-getTextSize(),
                        getTotalPaddingTop()+layout.getLineBaseline(i),gutter);
        }
    }
}
